//! The crate's error type.

use core::fmt;

use crate::report::AuditReport;
use crate::rule::Rule;

/// Why an audit could not run, or that it failed.
#[derive(thiserror::Error)]
#[non_exhaustive]
pub enum AuditError {
    /// A rule id read at run time names no rule.
    #[error("unknown audit rule `{id}`{}", closest.map(|c| format!("; did you mean `{c}`?")).unwrap_or_default())]
    UnknownRule {
        /// The id given.
        id: String,
        /// The nearest known id.
        closest: Option<&'static str>,
    },
    /// An allow was given an empty reason.
    #[error("allowing `{rule}` needs a reason, such as an issue to fix it in")]
    EmptyReason {
        /// The rule allowed.
        rule: Rule,
    },
    /// The scope given to `within` matched no node.
    #[error("the audit scope {scope} matches no node")]
    ScopeNotFound {
        /// The scope's selector.
        scope: String,
    },
    /// Error-level findings were left after allows.
    #[error("{0}")]
    Failed(Box<AuditReport>),
    /// The harness could not take a step the audit needed.
    #[error(transparent)]
    Harness(Box<icedwright::Error>),
}

/// The same as `Display`, so a failed `assert` prints the report as a table.
impl fmt::Debug for AuditError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}
