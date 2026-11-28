//! What an audit found, and its text as a table.

use core::fmt;

use crate::error::AuditError;
use icedwright_semantics::NodePath;

use crate::finding::{Finding, RuleRef};
use crate::rule::{Level, Needs, Rule};

/// A rule that did not run because its input was not recorded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Skipped {
    /// The rule.
    pub rule: RuleRef,
    /// What it needed.
    pub needs: Needs,
}

/// An allow that matched no finding, so it may be stale.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnusedAllow {
    /// The rule allowed.
    pub rule: Rule,
    /// The reason given.
    pub reason: &'static str,
    /// The scope it was limited to, as a selector.
    pub within: Option<String>,
}

/// A message the app produced while the pointer probe moved the pointer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HoverMessage {
    /// The node being hovered, or `None` when the pointer was being put back.
    pub hovered: Option<NodePath>,
    /// The message's `Debug` text.
    pub message: String,
}

/// Everything one audit found.
#[derive(Debug, Clone, PartialEq)]
#[must_use]
pub struct AuditReport {
    /// Findings left after allows, in rule order and then tree order.
    pub findings: Vec<Finding>,
    /// Findings an allow covered, with its reason.
    pub allowed: Vec<(Finding, &'static str)>,
    /// Allows that matched nothing.
    pub unused_allows: Vec<UnusedAllow>,
    /// Rules that did not run.
    pub skipped: Vec<Skipped>,
    /// Text and interactive nodes scrolled or clipped out of view, which the contrast and
    /// target size rules did not check.
    pub offscreen: usize,
    /// Nodes with no role, which the name, keyboard and target rules cannot see.
    pub roleless: usize,
    /// Messages the pointer probe's hovering caused, which the app really received.
    pub hover_messages: Vec<HoverMessage>,
}

impl AuditReport {
    /// Whether no error-level finding is left.
    #[must_use]
    pub fn passed(&self) -> bool {
        !self.findings.iter().any(|f| f.level == Level::Error)
    }

    /// Error-level findings left after allows.
    pub fn errors(&self) -> impl Iterator<Item = &Finding> {
        self.findings.iter().filter(|f| f.level == Level::Error)
    }

    /// The report when it passed, or [`AuditError::Failed`] holding it.
    pub fn into_result(self) -> Result<AuditReport, AuditError> {
        if self.passed() {
            return Ok(self);
        }
        Err(AuditError::Failed(Box::new(self)))
    }
}

fn count(n: usize, one: &str, many: &str) -> String {
    if n == 1 {
        return format!("1 {one}");
    }
    format!("{n} {many}")
}

fn write_table(f: &mut fmt::Formatter<'_>, rows: &[[String; 4]]) -> fmt::Result {
    let mut widths = [0_usize; 3];
    for row in rows {
        for (width, cell) in widths.iter_mut().zip(row) {
            *width = (*width).max(cell.chars().count());
        }
    }
    for [level, rule, node, message] in rows {
        let [w0, w1, w2] = widths;
        writeln!(f, "  {level:<w0$}  {rule:<w1$}  {node:<w2$}  {message}")?;
    }
    Ok(())
}

fn row(finding: &Finding, level: String) -> [String; 4] {
    let message = match &finding.measured {
        Some(measured) => format!("{} [{measured}]", finding.message),
        None => finding.message.clone(),
    };
    [
        level,
        finding.rule.to_string(),
        finding.node.to_string(),
        message,
    ]
}

/// A summary line, then one row per finding: level, rule, node and message with the
/// measurement.
impl fmt::Display for AuditReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let errors = self.errors().count();
        let warnings = self.findings.len() - errors;
        writeln!(
            f,
            "accessibility audit: {}, {}, {}",
            count(errors, "error", "errors"),
            count(warnings, "warning", "warnings"),
            count(self.allowed.len(), "allowed", "allowed")
        )?;
        if !self.findings.is_empty() {
            writeln!(f)?;
            let rows: Vec<[String; 4]> = self
                .findings
                .iter()
                .map(|finding| row(finding, finding.level.to_string()))
                .collect();
            write_table(f, &rows)?;
        }
        if !self.allowed.is_empty() {
            writeln!(f)?;
            writeln!(f, "allowed:")?;
            let rows: Vec<[String; 4]> = self
                .allowed
                .iter()
                .map(|(finding, reason)| {
                    let mut cells = row(finding, finding.level.to_string());
                    cells[3] = format!("{reason} ({})", finding.message);
                    cells
                })
                .collect();
            write_table(f, &rows)?;
        }
        if !self.unused_allows.is_empty() {
            writeln!(f)?;
            writeln!(f, "unused allows, which may be stale:")?;
            for allow in &self.unused_allows {
                match &allow.within {
                    Some(within) => {
                        writeln!(f, "  {} within {within}: {}", allow.rule, allow.reason)?;
                    }
                    None => writeln!(f, "  {}: {}", allow.rule, allow.reason)?,
                }
            }
        }
        if !self.skipped.is_empty() {
            writeln!(f)?;
            writeln!(f, "not run, for want of input:")?;
            for skipped in &self.skipped {
                writeln!(f, "  {}: needs {}", skipped.rule, skipped.needs)?;
            }
        }
        if self.offscreen > 0 || self.roleless > 0 {
            writeln!(f)?;
        }
        if self.offscreen > 0 {
            writeln!(
                f,
                "{} out of view were not checked for contrast or target size",
                count(self.offscreen, "node", "nodes")
            )?;
        }
        if self.roleless > 0 {
            writeln!(
                f,
                "{} no role, so the name, keyboard and target rules could not see {}",
                count(self.roleless, "node has", "nodes have"),
                if self.roleless == 1 { "it" } else { "them" }
            )?;
        }
        if !self.hover_messages.is_empty() {
            writeln!(f)?;
            writeln!(
                f,
                "the pointer probe caused {}, which the app received:",
                count(self.hover_messages.len(), "message", "messages")
            )?;
            for hover in &self.hover_messages {
                match &hover.hovered {
                    Some(node) => writeln!(f, "  hovering {node}: {}", hover.message)?,
                    None => writeln!(f, "  putting the pointer back: {}", hover.message)?,
                }
            }
        }
        Ok(())
    }
}
