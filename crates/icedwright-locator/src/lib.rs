//! Locators: queries that find nodes in a semantic tree by role, accessible name, text, label,
//! placeholder, tooltip or test id, scoped and filtered, and strict about ambiguity.
//!
//! A [`Locator`] holds no node and no harness; it is evaluated afresh against each tree. Its
//! role type says what the node can do, so `Locator<role::CheckBox>` offers `.checked(..)` and
//! `Locator<role::Button>` does not. Every locator prints as a selector string through
//! `Display` and parses back through `FromStr`. The engine is pure: it reads a
//! [`SemanticTree`](icedwright_semantics::SemanticTree) and nothing else.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

mod diagnose;
mod engine;
mod error;
mod locator;
pub mod selector;
mod suggest;
mod text;

pub use diagnose::{Diagnosis, NearMiss, NearMissKind, diagnose};
pub use engine::{
    Resolution, StepTrace, TreeIndex, query, resolve, resolve_all, resolve_all_with, resolve_with,
};
pub use error::{Error, MatchSummary};
pub use icedwright_probe::{IntoTestId, TestId};
pub use icedwright_types::role::{self, AnyRole, RoleKind, RoleType, Untyped};
pub use icedwright_types::{Checked, Logical, Role, StateName, StateValue};
pub use locator::{
    Filter, IntoLocator, Locator, Scope, get_by_label, get_by_placeholder, get_by_role,
    get_by_role_dyn, get_by_test_id, get_by_text, get_by_tooltip, get_by_widget_id, has, has_not,
    has_not_text, has_text, of_type, page, visible,
};
pub use selector::ParseError;
pub use suggest::{SuggestRule, Suggestion, suggest};
pub use text::TextMatch;

/// What `sel!` expands to. Not a stable API.
#[doc(hidden)]
pub mod __private {
    pub use crate::selector::{
        AstAttribute, AstEngine, AstRelation, AstStep, AstText, AstTextKind, SelectorAst, parse,
    };
    pub use icedwright_types::role;
    pub use icedwright_types::{Role, StateName, StateValue};

    use crate::locator::Locator;
    use icedwright_types::role::RoleKind;

    /// The locator for an AST the macro has already parsed and checked, typed with the role
    /// it computed from [`SelectorAst::result_role`].
    pub fn build<R: RoleKind>(ast: &SelectorAst) -> Locator<R> {
        Locator::from_ast(ast).retype()
    }
}
