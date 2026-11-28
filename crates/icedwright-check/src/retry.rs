//! The retry policy every assertion runs, generic over the thing it drives.
//!
//! Each attempt settles, evaluates on the fresh state, and either returns or waits until
//! something can change. The order makes a verdict the same on every machine: a driver whose
//! app is idle reaches the deadline in one wait, and the last evaluation then gives the same
//! answer a full wait would.

use std::borrow::Cow;
use std::fmt::Debug;
use std::ops::Sub;
use std::time::Duration;

use icedwright_semantics::SemanticTree;

use crate::assertion::{Blocked, Evaluation, STATE_REMEDY};
use crate::error::{Attempt, CheckError, Failure};

/// What an assertion drives: the harness on virtual time, or a running app on real time.
pub trait Driver {
    /// The driver's error, which takes this crate's with `From`.
    type Error: From<CheckError>;
    /// An instant on the clock assertions are measured in.
    type Instant: Copy + Ord + Debug + Sub<Output = Self::Duration>;
    /// A span on that clock.
    type Duration: Copy + Ord + Debug + Into<Duration>;
    /// A reading of the real clock, which bounds a wait on declared external sources.
    type RealInstant: Copy + Debug;

    /// Runs everything that can run without time passing and rebuilds the tree.
    fn settle(&mut self) -> Result<(), Self::Error>;
    /// The tree after the last settle.
    fn tree(&mut self) -> Result<&SemanticTree, Self::Error>;
    /// The current instant.
    fn now(&self) -> Self::Instant;
    /// The instant `after` from now.
    fn deadline(&self, after: Self::Duration) -> Self::Instant;
    /// The real clock now, read once when an assertion begins to wait.
    fn real_now(&self) -> Self::RealInstant;
    /// Waits until something can change or `deadline` passes, and lists in
    /// [`Waited::external`] the declared external sources still live.
    fn wait(
        &mut self,
        deadline: Self::Instant,
        began: Self::RealInstant,
    ) -> Result<Waited<Self::Instant>, Self::Error>;
    /// Called at the deadline while declared external sources are live: waits on them
    /// without moving its clock until one delivers or ends, for at most the fixed real-time
    /// ceiling counted from `began`, and then reports `ceiling_reached`. A driver with no
    /// external sources reports none.
    fn wait_external(
        &mut self,
        began: Self::RealInstant,
    ) -> Result<Waited<Self::Instant>, Self::Error> {
        let _ = began;
        Ok(Waited {
            at: self.now(),
            idle_since: None,
            external: Vec::new(),
            ceiling_reached: false,
        })
    }
}

/// What a wait ended on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Waited<I> {
    /// When it returned.
    pub at: I,
    /// The instant after which no task, timer or frame ran, if the app went idle.
    pub idle_since: Option<I>,
    /// The declared external sources still live.
    pub external: Vec<String>,
    /// Whether the wait gave up on external sources at the real-time ceiling.
    pub ceiling_reached: bool,
}

/// How long to retry and what counts as success.
pub struct RetryPolicy<D: Driver> {
    /// How long to wait for the assertion to hold.
    pub timeout: D::Duration,
    /// How long it must then keep holding.
    pub during: Option<D::Duration>,
    /// Whether `not()` reversed what counts as success.
    pub negated: bool,
}

impl<D: Driver> Clone for RetryPolicy<D> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<D: Driver> Copy for RetryPolicy<D> {}

impl<D: Driver> Debug for RetryPolicy<D> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RetryPolicy")
            .field("timeout", &self.timeout)
            .field("during", &self.during)
            .field("negated", &self.negated)
            .finish()
    }
}

impl<D: Driver> RetryPolicy<D> {
    /// Retries for `timeout`, not negated, with no `during` window.
    #[must_use]
    pub fn new(timeout: D::Duration) -> Self {
        Self {
            timeout,
            during: None,
            negated: false,
        }
    }
}

/// The assertion held.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Passed<I> {
    /// When it held, or when its `during` window ended.
    pub at: I,
    /// How many attempts ran.
    pub attempts: u32,
}

/// Retries `evaluate` over the driver's tree. Errors from `evaluate` are refusals and are
/// returned on the first attempt.
pub fn retry<D: Driver>(
    driver: &mut D,
    matcher: &str,
    evaluate: &dyn Fn(&SemanticTree) -> Result<Evaluation, CheckError>,
    policy: &RetryPolicy<D>,
) -> Result<Passed<D::Instant>, D::Error> {
    retry_with(driver, matcher, policy, &mut |driver: &mut D| {
        let tree = driver.tree()?;
        evaluate(tree).map_err(D::Error::from)
    })
}

/// [`retry`] for expectations that read the driver itself rather than its tree, such as
/// the message log.
pub fn retry_with<D: Driver>(
    driver: &mut D,
    matcher: &str,
    policy: &RetryPolicy<D>,
    evaluate: &mut dyn FnMut(&mut D) -> Result<Evaluation, D::Error>,
) -> Result<Passed<D::Instant>, D::Error> {
    let start = driver.now();
    let began = driver.real_now();
    let deadline = driver.deadline(policy.timeout);
    let during = policy
        .during
        .filter(|window| !Into::<Duration>::into(*window).is_zero());
    let mut log = Log::default();
    let mut window_end: Option<D::Instant> = None;
    let mut waited: Option<Waited<D::Instant>> = None;
    let mut reached_deadline = false;

    loop {
        driver.settle()?;
        let evaluation = evaluate(driver)?;
        let now = driver.now();
        log.push((now - start).into(), &evaluation);
        let wanted = evaluation.wanted(policy.negated);

        match (wanted, window_end, during) {
            (true, None, None) => return Ok(log.passed(now)),
            (true, None, Some(window)) => window_end = Some(driver.deadline(window)),
            (true, Some(end), _) if now >= end => return Ok(log.passed(now)),
            (true, Some(_), _) => {}
            (false, Some(_), _) => {
                let ended = Ended {
                    log,
                    last: evaluation,
                    waited,
                    start,
                    now,
                    broke_during: true,
                    window_stalled: false,
                };
                return Err(fail(matcher, policy, ended));
            }
            (false, None, _) => {}
        }
        if let Some(end) = window_end
            && now >= end
        {
            return Ok(log.passed(now));
        }

        let ceiling = waited.as_ref().is_some_and(|w| w.ceiling_reached);
        let timed_out = window_end.is_none() && (reached_deadline || now >= deadline);
        if timed_out || ceiling {
            // At the deadline a live declared source can still bring the change, so it is
            // waited on until the ceiling. An open `during` window is never waited on this
            // way: it only needs the driver's clock to pass its end.
            let sources_live = waited.as_ref().is_some_and(|w| !w.external.is_empty());
            if timed_out && !ceiling && sources_live {
                waited = Some(driver.wait_external(began)?);
                continue;
            }
            let ended = Ended {
                log,
                last: evaluation,
                waited,
                start,
                now,
                broke_during: false,
                window_stalled: window_end.is_some() && wanted,
            };
            return Err(fail(matcher, policy, ended));
        }

        let target = window_end.unwrap_or(deadline);
        let result = driver.wait(target, began)?;
        if result.at >= deadline {
            reached_deadline = true;
        }
        waited = Some(result);
    }
}

#[derive(Default)]
struct Log {
    attempts: u32,
    entries: Vec<Attempt>,
}

impl Log {
    fn push(&mut self, at: Duration, evaluation: &Evaluation) {
        self.attempts += 1;
        let received = evaluation.outcome.received.clone();
        let matches = evaluation.matches;
        let same = self
            .entries
            .last()
            .is_some_and(|last| last.received == received && last.matches == matches);
        if !same {
            self.entries.push(Attempt {
                at,
                received,
                matches,
            });
        }
    }

    fn passed<I>(&self, at: I) -> Passed<I> {
        Passed {
            at,
            attempts: self.attempts,
        }
    }
}

/// The state of a run at the attempt that failed.
struct Ended<D: Driver> {
    log: Log,
    last: Evaluation,
    waited: Option<Waited<D::Instant>>,
    start: D::Instant,
    now: D::Instant,
    broke_during: bool,
    window_stalled: bool,
}

fn fail<D: Driver>(matcher: &str, policy: &RetryPolicy<D>, ended: Ended<D>) -> D::Error {
    let Ended {
        log,
        last,
        waited,
        start,
        now,
        broke_during,
        window_stalled,
    } = ended;
    if let Some(Blocked::Unknown { state, node }) = &last.blocked {
        return CheckError::StateUnknown {
            state: *state,
            node: node.to_string(),
            remedy: STATE_REMEDY,
        }
        .into();
    }
    let since = |instant: D::Instant| -> Duration { (instant - start).into() };
    let (idle_since, external, ceiling_reached) = match waited {
        Some(w) => (w.idle_since.map(since), w.external, w.ceiling_reached),
        None => (None, Vec::new(), false),
    };
    let mut entries = log.entries;
    if entries.last().is_none_or(|e| e.at != since(now)) {
        entries.push(Attempt {
            at: since(now),
            received: "timeout".to_owned(),
            matches: last.matches,
        });
    }
    let expected = if policy.negated {
        format!("not {}", last.outcome.expected)
    } else {
        last.outcome.expected.clone()
    };
    CheckError::Failed {
        matcher: Cow::Owned(matcher.to_owned()),
        expected,
        received: last.outcome.received.clone(),
        attempts: log.attempts,
        failure: Box::new(Failure {
            log: entries,
            waited: since(now),
            idle_since,
            external,
            ceiling_reached,
            negated: policy.negated,
            broke_during,
            window_stalled,
            last,
        }),
    }
    .into()
}
