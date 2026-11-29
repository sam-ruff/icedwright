//! What a failure report says in its first lines, and why a trace did not open.

use std::path::Path;

use crate::error::InsightError;

/// What a failure report says in its first lines: the headline, what was expected and
/// received, and the node closest to what the locator wanted.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FailureSummary {
    /// The report's first line.
    pub headline: String,
    /// What the assertion wanted, such as `visible`.
    pub expected: Option<String>,
    /// What it found, such as `not attached`.
    pub received: Option<String>,
    /// The closest node's path, such as `window "Todo" / list / listitem "Buy milk"`.
    pub closest: Option<String>,
}

impl FailureSummary {
    /// Reads a failure report as the harness writes it.
    #[must_use]
    pub fn parse(report: &str) -> Self {
        let field = |name: &str| {
            report.lines().find_map(|line| {
                line.trim()
                    .strip_prefix(name)
                    .map(|rest| rest.trim().to_owned())
                    .filter(|rest| !rest.is_empty())
            })
        };
        let closest = report
            .lines()
            .skip_while(|line| line.trim() != "Closest:")
            .nth(1)
            .and_then(|line| line.trim().strip_prefix("- "))
            .map(|line| match line.split_once("   ") {
                Some((path, _)) => path.trim().to_owned(),
                None => line.trim().to_owned(),
            });
        Self {
            headline: report.lines().next().unwrap_or_default().to_owned(),
            expected: field("Expected:"),
            received: field("Received:"),
            closest,
        }
    }

    /// The closest node as its last path segment, such as `listitem "Buy milk"`.
    #[must_use]
    pub fn closest_node(&self) -> Option<&str> {
        let path = self.closest.as_deref()?;
        Some(path.rsplit(" / ").next().unwrap_or(path))
    }

    /// The reason in one line, such as `Expected visible, received not attached; closest:
    /// listitem "Buy milk"`, when the report says more than its headline.
    #[must_use]
    pub fn reason(&self) -> Option<String> {
        let outcome = match (&self.expected, &self.received) {
            (Some(e), Some(r)) => Some(format!("Expected {e}, received {r}")),
            (Some(e), None) => Some(format!("Expected {e}")),
            (None, Some(r)) => Some(format!("Received {r}")),
            (None, None) => None,
        };
        match (outcome, self.closest_node()) {
            (Some(outcome), Some(node)) => Some(format!("{outcome}; closest: {node}")),
            (Some(outcome), None) => Some(outcome),
            (None, Some(node)) => Some(format!("Closest: {node}")),
            (None, None) => None,
        }
    }
}

/// Why the trace at `path` did not open: a file that could not be read says so, and one that
/// is not a trace says that, with the reader's own words beneath.
#[must_use]
pub fn open_error(path: &Path, error: &InsightError) -> String {
    match error {
        InsightError::Io { reason, .. } => {
            format!("Could not read {}\n{reason}", path.display())
        }
        InsightError::Trace(reason) => format!(
            "{} is not a trace this studio can read\n{reason}",
            path.display()
        ),
        other => format!("Could not open {}\n{other}", path.display()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(crate) const REPORT: &str = "expect(get_by_role(role::ListItem).name(\"Buy milks\")).to_be_visible() failed\n\
        after 5.000 s of virtual time, 4 attempts\n\n  Expected: visible\n  Received: not attached\n\n\
        \x20 Resolved to nothing:\n    Closest:\n      - window \"Todo\" / scrollview / #todo-list / \
        listitem \"Buy milk\"   similarity 0.94\n\n  Call log:\n";

    #[test]
    fn a_failure_report_gives_its_reason_in_one_line() {
        let summary = FailureSummary::parse(REPORT);
        assert_eq!(summary.expected.as_deref(), Some("visible"));
        assert_eq!(summary.received.as_deref(), Some("not attached"));
        assert_eq!(
            summary.closest.as_deref(),
            Some("window \"Todo\" / scrollview / #todo-list / listitem \"Buy milk\"")
        );
        assert_eq!(
            summary.reason().as_deref(),
            Some("Expected visible, received not attached; closest: listitem \"Buy milk\"")
        );
        let bare = FailureSummary::parse("the app panicked: boom");
        assert_eq!(bare.headline, "the app panicked: boom");
        assert_eq!(bare.reason(), None);
    }

    #[test]
    fn a_file_that_is_not_a_trace_says_so_and_why() {
        let path = Path::new("x.iwtrace");
        assert_eq!(
            open_error(path, &InsightError::Trace("bad zip".to_owned())),
            "x.iwtrace is not a trace this studio can read\nbad zip"
        );
        let missing = InsightError::Io {
            path: "x.iwtrace".to_owned(),
            reason: "No such file or directory".to_owned(),
        };
        assert_eq!(
            open_error(path, &missing),
            "Could not read x.iwtrace\nNo such file or directory"
        );
    }
}
