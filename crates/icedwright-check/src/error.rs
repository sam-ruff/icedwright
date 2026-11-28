//! The crate's one error type, which each driver folds into its own with `From`.

use std::borrow::Cow;
use std::fmt::Write as _;
use std::time::Duration;

use icedwright_types::StateName;

use crate::actionability::NotActionable;
use crate::assertion::Evaluation;
use crate::clicks::ClickRefused;

/// One attempt of a retried assertion, for the call log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attempt {
    /// When it ran, since the assertion began.
    pub at: Duration,
    /// What it found.
    pub received: String,
    /// How many nodes the locator matched.
    pub matches: usize,
}

/// Everything a failure report needs beyond the headline.
#[derive(Debug, Clone, PartialEq)]
pub struct Failure {
    /// Attempts whose reading differed from the one before, and the last.
    pub log: Vec<Attempt>,
    /// How long the assertion waited, on the driver's clock.
    pub waited: Duration,
    /// Since when, from the start of the assertion, nothing in the app could run.
    pub idle_since: Option<Duration>,
    /// Declared external sources the wait was blocked on.
    pub external: Vec<String>,
    /// Whether the fixed real-time ceiling for external sources was reached.
    pub ceiling_reached: bool,
    /// Whether the assertion was negated with `not()`.
    pub negated: bool,
    /// Whether a `during` window was broken after it began to hold.
    pub broke_during: bool,
    /// Whether it still held when the driver's clock stopped short of the `during` window's
    /// end at the real-time ceiling.
    pub window_stalled: bool,
    /// The last evaluation.
    pub last: Evaluation,
}

fn failed_message(
    matcher: &str,
    expected: &str,
    received: &str,
    attempts: u32,
    failure: &Failure,
) -> String {
    let mut out = format!(
        "{matcher} failed after {attempts} attempts: expected {expected}, received {received}"
    );
    if failure.broke_during {
        out.push_str("; it held and then stopped holding inside the `during` window");
    }
    if failure.window_stalled {
        out.push_str("; it held, but the clock stood still before the `during` window could end");
    }
    if !failure.external.is_empty() {
        let _ = write!(
            out,
            "; it was waiting on the declared external sources {}",
            failure.external.join(", ")
        );
        if failure.ceiling_reached {
            out.push_str(" until the fixed real-time ceiling");
        }
    }
    out
}

/// Why a check or an assertion did not pass.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum CheckError {
    /// The assertion never held before its deadline.
    #[error("{}", failed_message(matcher, expected, received, *attempts, failure))]
    Failed {
        /// The matcher, such as `to_be_visible`.
        matcher: Cow<'static, str>,
        /// What was expected, with `not ` in front when negated.
        expected: String,
        /// What the last attempt found.
        received: String,
        /// How many attempts ran.
        attempts: u32,
        /// The attempt log and the last evaluation.
        failure: Box<Failure>,
    },
    /// The assertion reads a state no source reports.
    #[error("{state} of {node} is not known: {remedy}")]
    StateUnknown {
        /// The state.
        state: StateName,
        /// The node, as its path.
        node: String,
        /// The sources that could report it.
        remedy: &'static str,
    },
    /// The locator could not be used: a strictness failure, a wrong narrowing, an invalid
    /// pattern. Returned on the first attempt.
    #[error(transparent)]
    Resolve(#[from] icedwright_locator::Error),
    /// The node cannot take the action.
    #[error(transparent)]
    NotActionable(#[from] NotActionable),
    /// A press icedwright will not send.
    #[error(transparent)]
    ClickRefused(#[from] ClickRefused),
}

impl CheckError {
    /// Whether this is a refusal that describes the test rather than the app's state, which
    /// is returned at once and never retried.
    #[must_use]
    pub fn is_refusal(&self) -> bool {
        match self {
            CheckError::ClickRefused(_) => true,
            CheckError::Resolve(error) => {
                !matches!(error, icedwright_locator::Error::NotFound { .. })
            }
            CheckError::Failed { .. }
            | CheckError::StateUnknown { .. }
            | CheckError::NotActionable(_) => false,
        }
    }
}
