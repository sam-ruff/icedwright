//! The crate's one error type.

use std::fmt::Write as _;

use icedwright_semantics::{Node, NodePath, States};
use icedwright_types::{Rect, Role};

use crate::diagnose::Diagnosis;
use crate::locator::Locator;
use crate::selector::ParseError;
use crate::suggest::Suggestion;

/// One node of an ambiguous match.
#[derive(Debug, Clone, PartialEq)]
pub struct MatchSummary {
    /// Its path.
    pub path: NodePath,
    /// Its role.
    pub role: Role,
    /// Its name.
    pub name: Option<String>,
    /// Its bounds.
    pub bounds: Rect,
    /// Its states.
    pub states: States,
}

impl MatchSummary {
    pub(crate) fn of(node: &Node) -> Self {
        Self {
            path: node.path.clone(),
            role: node.role,
            name: node.name.clone(),
            bounds: node.bounds,
            states: node.states.clone(),
        }
    }
}

fn ambiguous_message(
    locator: &Locator,
    matches: &[MatchSummary],
    whole_name: Option<&Locator>,
    suggestions: &[Suggestion],
) -> String {
    let mut out = format!(
        "{locator} matched {} nodes, but this needs exactly one.",
        matches.len()
    );
    for m in matches {
        let b = m.bounds;
        let _ = write!(
            out,
            "\n  - {}    at {},{} {}x{}",
            m.path,
            b.x.round(),
            b.y.round(),
            b.width.round(),
            b.height.round()
        );
    }
    if let Some(whole) = whole_name {
        let _ = write!(
            out,
            "\nThe name is a contains or case-insensitive match. To match the whole name:\n  {whole}"
        );
    }
    let scoped: Vec<&Suggestion> = suggestions
        .iter()
        .filter(|s| Some(&s.locator) != whole_name)
        .collect();
    if !scoped.is_empty() {
        out.push_str("\nOr scope it:");
        for suggestion in scoped {
            let _ = write!(out, "\n  {}", suggestion.locator);
        }
    }
    out
}

/// Why a locator could not be used. Folded into `icedwright::Error` with `From`.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// Nothing matched.
    #[error("{locator} matched nothing.\n{diagnosis}")]
    NotFound {
        /// The locator.
        locator: Locator,
        /// Why, and the nearest misses.
        diagnosis: Diagnosis,
    },
    /// More than one node matched where exactly one was needed.
    #[error("{}", ambiguous_message(locator, matches, whole_name.as_ref(), suggestions))]
    Ambiguous {
        /// The locator.
        locator: Locator,
        /// Every match.
        matches: Vec<MatchSummary>,
        /// The same locator with whole names, when a contains or case-insensitive name caused
        /// the ambiguity.
        whole_name: Option<Locator>,
        /// Locators for the first match.
        suggestions: Vec<Suggestion>,
    },
    /// An `as-role` step, or `try_into_role`, met a node of another role.
    #[error("{locator} expected role {expected} at {path}, found {found}")]
    RoleMismatch {
        /// The locator.
        locator: Locator,
        /// The role asked for.
        expected: Role,
        /// The role found.
        found: Role,
        /// The node, or an empty path when no node was involved.
        path: NodePath,
    },
    /// A regex did not compile.
    #[error("invalid regex {pattern:?}: {message}")]
    BadPattern {
        /// The pattern.
        pattern: String,
        /// The regex crate's message.
        message: String,
    },
    /// A selector string could not be read.
    #[error(transparent)]
    Parse(#[from] ParseError),
}
