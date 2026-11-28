//! Accessibility audits: rules mapped to WCAG 2.2 success criteria, checked against the
//! semantic tree and the rendered frame.
//!
//! Every rule here is a pure function. Rules that need the app driven (the focus walk, a Tab
//! press, frames around focusing, the pointer probe) read what the harness recorded through
//! [`AuditInput`]; a rule whose input is missing is skipped and listed in the report.
//! [`Audit::run`] and [`Audit::assert`] record that input from an `icedwright::Harness`
//! through [`AuditDriver`] and evaluate it.
//!
//! ```
//! use icedwright_audit::{Audit, AuditInput, Rule};
//! use icedwright_semantics::TreeBuilder;
//! use icedwright_types::role;
//!
//! let tree = TreeBuilder::window("Editor")
//!     .child(role::Button, "", |b| b.bounds(0.0, 0.0, 32.0, 32.0))
//!     .build();
//! let report = Audit::wcag22_aa()
//!     .allow(Rule::UnlabelledControl, "icon buttons get names in issue 41")
//!     .evaluate(&AuditInput::new(&tree))?;
//! assert!(report.passed());
//! # Ok::<(), icedwright_audit::AuditError>(())
//! ```

#![forbid(unsafe_code)]
#![deny(missing_docs)]
#![warn(clippy::must_use_candidate, clippy::return_self_not_must_use)]

mod audit;
mod drive;
mod error;
mod finding;
mod input;
mod pixels;
mod report;
mod rule;
mod rules;
#[cfg(test)]
mod tests;

pub use audit::{Audit, CustomRule};
pub use drive::{AuditDriver, Recording, record};
pub use error::AuditError;
pub use finding::{Finding, Measurement, RuleRef};
pub use input::{AuditInput, FocusFrames, FocusWalk, HoverTarget, PointerReading, TabPress};
pub use pixels::{contrast_ratio, relative_luminance};
pub use report::{AuditReport, HoverMessage, Skipped, UnusedAllow};
pub use rule::{Level, Needs, Rule, RuleInfo};
pub use rules::{chain_nodes, hover_targets, next_focus, walk_length};
