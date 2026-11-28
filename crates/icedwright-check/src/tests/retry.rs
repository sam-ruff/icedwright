use std::ops::Sub;
use std::time::Duration;

use icedwright_locator::{AnyRole, Locator, Scope, get_by_role, role};
use icedwright_semantics::SemanticTree;
use icedwright_types::Role;

use super::{annotated, rect, tree};
use crate::assertion::{Assertion, Evaluation};
use crate::error::CheckError;
use crate::retry::{Driver, RetryPolicy, Waited, retry};

/// Milliseconds on a scripted clock.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Tick(u64);

impl Sub for Tick {
    type Output = Duration;

    fn sub(self, earlier: Tick) -> Duration {
        Duration::from_millis(self.0.saturating_sub(earlier.0))
    }
}

/// A driver whose tree changes at scripted instants, or, with an external source, one whose
/// every wait is a delivery that moves no virtual time and costs ten real seconds. With a
/// live source, waits move the clock as usual and report the source, and each wait on it
/// costs ten real seconds and brings `delivery`, if any.
struct Scripted {
    now: u64,
    changes: Vec<(u64, SemanticTree)>,
    current: SemanticTree,
    external: bool,
    live: bool,
    delivery: Option<SemanticTree>,
    real: u64,
    ceiling: u64,
    settles: u32,
    waits: u32,
    external_waits: u32,
}

impl Scripted {
    fn new(first: SemanticTree, changes: Vec<(u64, SemanticTree)>) -> Self {
        Self {
            now: 0,
            changes,
            current: first,
            external: false,
            live: false,
            delivery: None,
            real: 0,
            ceiling: 120_000,
            settles: 0,
            waits: 0,
            external_waits: 0,
        }
    }

    fn fed_from_outside(first: SemanticTree) -> Self {
        Self {
            external: true,
            ..Self::new(first, Vec::new())
        }
    }

    fn with_live_source(first: SemanticTree, delivery: Option<SemanticTree>) -> Self {
        Self {
            live: true,
            delivery,
            ..Self::new(first, Vec::new())
        }
    }

    fn sources(&self) -> Vec<String> {
        if self.live {
            vec!["feed".to_owned()]
        } else {
            Vec::new()
        }
    }
}

impl Driver for Scripted {
    type Error = CheckError;
    type Instant = Tick;
    type Duration = Duration;
    type RealInstant = u64;

    fn settle(&mut self) -> Result<(), CheckError> {
        self.settles += 1;
        let now = self.now;
        if let Some(index) = self.changes.iter().rposition(|(at, _)| *at <= now) {
            let (_, tree) = self.changes.remove(index);
            self.changes.retain(|(at, _)| *at > now);
            self.current = tree;
        }
        Ok(())
    }

    fn tree(&mut self) -> Result<&SemanticTree, CheckError> {
        Ok(&self.current)
    }

    fn now(&self) -> Tick {
        Tick(self.now)
    }

    fn deadline(&self, after: Duration) -> Tick {
        Tick(self.now + u64::try_from(after.as_millis()).unwrap_or(u64::MAX))
    }

    fn real_now(&self) -> u64 {
        self.real
    }

    fn wait(&mut self, deadline: Tick, began: u64) -> Result<Waited<Tick>, CheckError> {
        self.waits += 1;
        if self.external {
            self.real += 10_000;
            return Ok(Waited {
                at: Tick(self.now),
                idle_since: None,
                external: vec!["feed".to_owned()],
                ceiling_reached: self.real - began >= self.ceiling,
            });
        }
        let next = self
            .changes
            .iter()
            .map(|(at, _)| *at)
            .filter(|at| *at > self.now)
            .min();
        match next {
            Some(at) if at <= deadline.0 => {
                self.now = at;
                Ok(Waited {
                    at: Tick(at),
                    idle_since: None,
                    external: self.sources(),
                    ceiling_reached: false,
                })
            }
            _ => {
                let idle = self.now;
                self.now = deadline.0;
                Ok(Waited {
                    at: deadline,
                    idle_since: Some(Tick(idle)),
                    external: self.sources(),
                    ceiling_reached: false,
                })
            }
        }
    }

    fn wait_external(&mut self, began: u64) -> Result<Waited<Tick>, CheckError> {
        self.external_waits += 1;
        self.real += 10_000;
        if let Some(tree) = self.delivery.take() {
            self.current = tree;
        }
        Ok(Waited {
            at: Tick(self.now),
            idle_since: None,
            external: self.sources(),
            ceiling_reached: self.real - began >= self.ceiling,
        })
    }
}

fn saved() -> SemanticTree {
    tree(vec![annotated(
        Role::Status,
        "Saved",
        rect(0.0, 0.0, 100.0, 20.0),
    )])
}

fn saving() -> SemanticTree {
    tree(vec![annotated(
        Role::Status,
        "Saving",
        rect(0.0, 0.0, 100.0, 20.0),
    )])
}

fn status_saved() -> Locator<AnyRole> {
    get_by_role(role::Status).name("Saved").any_role()
}

fn policy(timeout_ms: u64) -> RetryPolicy<Scripted> {
    RetryPolicy::new(Duration::from_millis(timeout_ms))
}

fn visible(tree: &SemanticTree) -> Result<Evaluation, CheckError> {
    Assertion::Visible.evaluate(tree, &status_saved())
}

#[test]
fn passes_on_the_first_attempt_without_waiting() {
    let mut driver = Scripted::new(saved(), Vec::new());
    let passed = retry(&mut driver, "to_be_visible", &visible, &policy(5000)).unwrap();
    assert_eq!(passed.attempts, 1);
    assert_eq!(passed.at, Tick(0));
    assert_eq!(driver.waits, 0);
}

#[test]
fn passes_on_the_nth_wake_up() {
    let mut driver = Scripted::new(
        saving(),
        vec![(100, saving()), (200, saving()), (300, saved())],
    );
    let passed = retry(&mut driver, "to_be_visible", &visible, &policy(5000)).unwrap();
    assert_eq!(passed.at, Tick(300));
    assert_eq!(passed.attempts, 4);
}

#[test]
fn an_idle_app_reaches_the_deadline_in_one_jump() {
    let mut driver = Scripted::new(saving(), Vec::new());
    let error = retry(&mut driver, "to_be_visible", &visible, &policy(5000)).unwrap_err();
    let CheckError::Failed {
        attempts, failure, ..
    } = error
    else {
        panic!("expected Failed, got {error:?}");
    };
    assert_eq!(attempts, 2);
    assert_eq!(driver.waits, 1);
    assert_eq!(failure.idle_since, Some(Duration::ZERO));
    assert_eq!(failure.waited, Duration::from_secs(5));
    assert_eq!(
        failure.log.last().map(|a| a.received.as_str()),
        Some("timeout")
    );
}

#[test]
fn a_deadline_between_two_wake_ups_fails_at_the_deadline() {
    let mut driver = Scripted::new(saving(), vec![(100, saving()), (6000, saved())]);
    let error = retry(&mut driver, "to_be_visible", &visible, &policy(5000)).unwrap_err();
    let CheckError::Failed {
        attempts, failure, ..
    } = error
    else {
        panic!("expected Failed");
    };
    assert_eq!(attempts, 3);
    assert_eq!(failure.waited, Duration::from_secs(5));
}

#[test]
fn not_waits_for_the_reverse() {
    let mut driver = Scripted::new(saved(), vec![(200, saving())]);
    let negated = RetryPolicy {
        negated: true,
        ..policy(5000)
    };
    let passed = retry(&mut driver, "to_be_visible", &visible, &negated).unwrap();
    assert_eq!(passed.at, Tick(200));
}

#[test]
fn during_must_hold_for_the_whole_window() {
    let window = |ms| RetryPolicy {
        during: Some(Duration::from_millis(ms)),
        ..policy(5000)
    };
    let mut steady = Scripted::new(saved(), Vec::new());
    let passed = retry(&mut steady, "to_be_visible", &visible, &window(2000)).unwrap();
    assert_eq!(passed.at, Tick(2000));

    let mut broken = Scripted::new(saved(), vec![(1000, saving())]);
    let error = retry(&mut broken, "to_be_visible", &visible, &window(2000)).unwrap_err();
    let CheckError::Failed { failure, .. } = error else {
        panic!("expected Failed");
    };
    assert!(failure.broke_during);
    assert_eq!(failure.waited, Duration::from_secs(1));

    let mut zero = Scripted::new(saved(), Vec::new());
    assert_eq!(
        retry(&mut zero, "to_be_visible", &visible, &window(0))
            .unwrap()
            .at,
        Tick(0)
    );
}

#[test]
fn a_zero_timeout_evaluates_once() {
    let mut driver = Scripted::new(saving(), vec![(1, saved())]);
    let error = retry(&mut driver, "to_be_visible", &visible, &policy(0)).unwrap_err();
    assert!(matches!(error, CheckError::Failed { attempts: 1, .. }));
    assert_eq!(driver.waits, 0);
}

#[test]
fn a_refusal_is_returned_on_the_first_attempt() {
    let twins = tree(vec![
        annotated(Role::Status, "Saved", rect(0.0, 0.0, 100.0, 20.0)),
        annotated(Role::Status, "Saved", rect(0.0, 30.0, 100.0, 20.0)),
    ]);
    let mut driver = Scripted::new(twins, vec![(100, saved())]);
    let error = retry(&mut driver, "to_be_visible", &visible, &policy(5000)).unwrap_err();
    assert!(error.is_refusal());
    assert!(matches!(
        error,
        CheckError::Resolve(icedwright_locator::Error::Ambiguous { .. })
    ));
    assert_eq!(driver.settles, 1);
    assert_eq!(driver.waits, 0);
}

#[test]
fn an_unknown_state_fails_as_unknown() {
    let mut driver = Scripted::new(saved(), Vec::new());
    let enabled = |tree: &SemanticTree| Assertion::Enabled.evaluate(tree, &status_saved());
    let error = retry(&mut driver, "to_be_enabled", &enabled, &policy(5000)).unwrap_err();
    assert!(
        matches!(error, CheckError::StateUnknown { .. }),
        "{error:?}"
    );
}

#[test]
fn an_external_source_fails_at_the_ceiling_without_moving_virtual_time() {
    let mut driver = Scripted::fed_from_outside(saving());
    let error = retry(&mut driver, "to_be_visible", &visible, &policy(5000)).unwrap_err();
    let message = error.to_string();
    let CheckError::Failed {
        attempts, failure, ..
    } = error
    else {
        panic!("expected Failed");
    };
    assert_eq!(driver.now, 0);
    assert_eq!(driver.real, 120_000);
    assert_eq!(attempts, 13);
    assert!(failure.ceiling_reached);
    assert_eq!(failure.external, ["feed"]);
    assert!(
        message.contains("waiting on the declared external sources feed"),
        "{message}"
    );
}

#[test]
fn a_live_source_is_waited_on_only_once_the_deadline_is_reached() {
    let mut driver = Scripted::with_live_source(saving(), Some(saved()));
    let passed = retry(&mut driver, "to_be_visible", &visible, &policy(5000)).unwrap();
    assert_eq!(passed.at, Tick(5000));
    assert_eq!(driver.waits, 1);
    assert_eq!(driver.external_waits, 1);
}

#[test]
fn a_silent_live_source_fails_at_the_ceiling_after_the_deadline() {
    let mut driver = Scripted::with_live_source(saving(), None);
    let error = retry(&mut driver, "to_be_visible", &visible, &policy(5000)).unwrap_err();
    let CheckError::Failed { failure, .. } = error else {
        panic!("expected Failed");
    };
    assert_eq!(driver.now, 5000);
    assert_eq!(driver.real, 120_000);
    assert_eq!(driver.external_waits, 12);
    assert!(failure.ceiling_reached);
    assert_eq!(failure.external, ["feed"]);
}

#[test]
fn during_completes_on_the_clock_while_a_source_is_live() {
    let mut driver = Scripted::with_live_source(saved(), None);
    let policy = RetryPolicy {
        during: Some(Duration::from_millis(2000)),
        ..policy(5000)
    };
    let passed = retry(&mut driver, "to_be_visible", &visible, &policy).unwrap();
    assert_eq!(passed.at, Tick(2000));
    assert_eq!(driver.external_waits, 0);
}

#[test]
fn a_during_window_the_clock_cannot_carry_fails_as_stalled_not_broken() {
    let mut driver = Scripted::fed_from_outside(saved());
    let policy = RetryPolicy {
        during: Some(Duration::from_millis(2000)),
        ..policy(5000)
    };
    let error = retry(&mut driver, "to_be_visible", &visible, &policy).unwrap_err();
    let message = error.to_string();
    let CheckError::Failed {
        expected,
        received,
        failure,
        ..
    } = error
    else {
        panic!("expected Failed");
    };
    assert_eq!(expected, received);
    assert!(failure.window_stalled);
    assert!(!failure.broke_during);
    assert!(
        message.contains("the clock stood still before the `during` window could end"),
        "{message}"
    );
}
