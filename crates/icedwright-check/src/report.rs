//! What an action did, and the text of an assertion failure.

use std::fmt::{self, Write as _};
use std::path::PathBuf;
use std::time::Duration;

use iced_core::event::Status;
use icedwright_semantics::yaml::{self, YamlOptions};
use icedwright_semantics::{Layer, Node, NodeId, NodePath, SemanticTree};
use icedwright_types::{Logical, Point, StateValue};

use crate::error::{CheckError, Failure};
use crate::scroll::ScrollStep;

/// What an action did, for the trace and for tests that care.
#[derive(Debug, Clone, Default, PartialEq)]
#[must_use = "an action report says what the action did; ignore it with `let _ =`"]
pub struct ActionReport {
    /// The window point used.
    pub point: Option<Logical<Point>>,
    /// The point aimed at, when click separation moved the press.
    pub nudged_from: Option<Logical<Point>>,
    /// The scrolls performed to bring the node into view.
    pub scrolls: Vec<ScrollStep>,
    /// The status iced returned for each event, in order.
    pub statuses: Vec<Status>,
    /// The `Debug` text of each message the action produced.
    pub messages: Vec<String>,
    /// Whether the delayed-tooltip rule sent `CursorLeft` after the action.
    pub cursor_left: bool,
    /// Frames waited for the node to become actionable.
    pub frames_waited: u32,
    /// Anything worth a note, such as "nothing captured the click".
    pub warnings: Vec<String>,
}

/// The heading's subject for a widget expectation: `expect(get_by_role(role::Button))`.
#[must_use]
pub fn subject<R: icedwright_locator::RoleKind>(
    locator: &icedwright_locator::Locator<R>,
) -> String {
    format!("expect({})", locator.to_rust_string(""))
}

/// How long the report lets "Around it" run.
const AROUND_LINES: usize = 40;

/// Seconds with three decimals, as reports print every time.
#[must_use]
pub fn seconds(duration: Duration) -> String {
    format!("{:.3}", duration.as_secs_f64())
}

/// One line describing a node: `button "Restore" [disabled]  at 840,112 96x32  layer base`.
#[must_use]
pub fn describe_node(node: &Node) -> String {
    let mut out = node.role.to_string();
    if let Some(name) = &node.name {
        let _ = write!(out, " {name:?}");
    }
    for (state, value) in node.states.known() {
        match value {
            StateValue::Bool(true) if state != icedwright_types::StateName::Focusable => {
                let _ = write!(out, " [{state}]");
            }
            StateValue::Mixed => {
                let _ = write!(out, " [{state}=mixed]");
            }
            StateValue::Bool(_) => {}
        }
    }
    let b = node.bounds;
    let layer = match node.layer {
        Layer::Base => "base".to_owned(),
        Layer::Overlay(depth) => format!("overlay {depth}"),
    };
    let _ = write!(
        out,
        "  at {},{} {}x{}  layer {layer}",
        b.x.round(),
        b.y.round(),
        b.width.round(),
        b.height.round()
    );
    out
}

/// The semantic subtree around `path`, two levels up, with the node marked `<- here`.
#[must_use]
pub fn around(tree: &SemanticTree, path: &NodePath) -> Option<String> {
    let id = tree.find_path(path)?;
    let root = tree.ancestors(id).take(2).last().unwrap_or(id);
    let options = YamlOptions {
        max_lines: Some(AROUND_LINES),
        ..YamlOptions::default()
    };
    let line_of = |node: NodeId| {
        yaml::write(
            tree,
            node,
            &YamlOptions {
                depth: Some(0),
                ..YamlOptions::default()
            },
        )
        .lines()
        .next()
        .map(str::trim)
        .unwrap_or_default()
        .trim_end_matches(':')
        .to_owned()
    };
    let marker = line_of(id);
    // Siblings such as one "Delete" button per row print the same line, so the node is the
    // occurrence after as many matching lines as nodes before it in document order.
    let earlier = std::iter::once(root)
        .filter(|node| *node != id)
        .chain(tree.descendants(root))
        .take_while(|node| *node != id)
        .filter(|node| tree.get(*node).is_some_and(|n| !n.ignored) && line_of(*node) == marker)
        .count();
    let mut seen = 0;
    let mut out = String::new();
    for line in yaml::write(tree, root, &options).lines() {
        out.push_str(line);
        if !marker.is_empty() && line.trim().trim_end_matches(':') == marker {
            if seen == earlier {
                out.push_str("   <- here");
            }
            seen += 1;
        }
        out.push('\n');
    }
    Some(out)
}

/// A full assertion failure report. The driver supplies what only it knows.
#[derive(Debug)]
#[must_use = "a failure report does nothing until it is printed"]
pub struct FailureReport<'a> {
    /// The expectation as written, such as `expect(get_by_role(Button).name("Restore"))`.
    pub subject: String,
    /// The test line.
    pub location: Option<String>,
    /// The text given to `.message(..)`.
    pub context: Option<String>,
    /// Which clock the waits ran on, such as `virtual time`.
    pub clock: &'static str,
    /// The error.
    pub error: &'a CheckError,
    /// The last tree, for "Resolved to" and "Around it".
    pub tree: Option<&'a SemanticTree>,
    /// Tasks held at the end, which count as idle.
    pub held_tasks: Vec<String>,
    /// The failure screenshot.
    pub screenshot: Option<PathBuf>,
    /// The test's trace.
    pub trace: Option<PathBuf>,
}

impl FailureReport<'_> {
    fn heading(&self, f: &mut fmt::Formatter<'_>, matcher: &str, negated: bool) -> fmt::Result {
        let not = if negated { "not()." } else { "" };
        writeln!(f, "{}.{not}{matcher}() failed", self.subject)
    }

    fn footer(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(screenshot) = &self.screenshot {
            writeln!(f, "\n  Screenshot: {}", screenshot.display())?;
        }
        if let Some(trace) = &self.trace {
            if self.screenshot.is_none() {
                writeln!(f)?;
            }
            writeln!(f, "  Trace:      {}", trace.display())?;
            writeln!(
                f,
                "              cargo icedwright trace open {}",
                trace.display()
            )?;
        }
        Ok(())
    }

    fn failed(&self, f: &mut fmt::Formatter<'_>, details: Failed<'_>) -> fmt::Result {
        let failure = details.failure;
        self.heading(f, details.matcher, failure.negated)?;
        writeln!(
            f,
            "after {} s of {}, {} attempts",
            seconds(failure.waited),
            self.clock,
            details.attempts
        )?;
        if let Some(location) = &self.location {
            writeln!(f, "  at {location}")?;
        }
        if let Some(context) = &self.context {
            writeln!(f, "\n  {context}")?;
        }
        writeln!(f, "\n  Expected: {}", details.expected)?;
        writeln!(f, "  Received: {}", details.received)?;
        if let Some(detail) = &failure.last.outcome.detail {
            writeln!(f, "  {detail}")?;
        }
        self.resolution(f, failure)?;
        writeln!(f, "\n  Call log:")?;
        for attempt in &failure.log {
            writeln!(f, "    +{}s  {}", seconds(attempt.at), attempt.received)?;
        }
        if failure.broke_during {
            writeln!(
                f,
                "\n  It held, then stopped holding before the `during` window ended."
            )?;
        }
        if failure.window_stalled {
            writeln!(
                f,
                "\n  It held, but the clock stood still before the `during` window could end."
            )?;
        }
        if let Some(idle) = failure.idle_since
            && failure.external.is_empty()
        {
            writeln!(
                f,
                "\n  The app was idle from {} s: no task, timer or redraw could change this.",
                seconds(idle)
            )?;
        }
        if !self.held_tasks.is_empty() {
            writeln!(f, "  Held tasks: {}", self.held_tasks.join(", "))?;
        }
        if !failure.external.is_empty() {
            writeln!(
                f,
                "\n  It was waiting on the declared external sources {}{}.",
                failure.external.join(", "),
                if failure.ceiling_reached {
                    ", and stopped at the fixed real-time ceiling"
                } else {
                    ""
                }
            )?;
        }
        self.footer(f)
    }

    fn resolution(&self, f: &mut fmt::Formatter<'_>, failure: &Failure) -> fmt::Result {
        let last = &failure.last;
        let tree = self.tree;
        let node = last
            .resolved
            .as_ref()
            .and_then(|path| tree.and_then(|t| t.node_at(path)));
        if let Some(node) = node {
            writeln!(f, "\n  Resolved to:\n    {}", describe_node(node))?;
        } else if let Some(diagnosis) = &last.diagnosis {
            writeln!(f, "\n  Resolved to nothing:")?;
            for line in diagnosis.to_string().lines() {
                writeln!(f, "    {line}")?;
            }
        }
        let anchor = last.resolved.clone().or_else(|| {
            last.diagnosis
                .as_ref()
                .and_then(|d| d.nearest())
                .map(|near| near.path.clone())
        });
        let around = anchor.and_then(|path| tree.and_then(|t| around(t, &path)));
        if let Some(around) = around {
            writeln!(f, "\n  Around it:")?;
            for line in around.lines() {
                writeln!(f, "    {line}")?;
            }
        }
        Ok(())
    }
}

struct Failed<'a> {
    matcher: &'a str,
    expected: &'a str,
    received: &'a str,
    attempts: u32,
    failure: &'a Failure,
}

impl fmt::Display for FailureReport<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.error {
            CheckError::Failed {
                matcher,
                expected,
                received,
                attempts,
                failure,
            } => self.failed(
                f,
                Failed {
                    matcher,
                    expected,
                    received,
                    attempts: *attempts,
                    failure,
                },
            ),
            other => {
                writeln!(f, "{} failed", self.subject)?;
                if let Some(location) = &self.location {
                    writeln!(f, "  at {location}")?;
                }
                if let Some(context) = &self.context {
                    writeln!(f, "\n  {context}")?;
                }
                writeln!(f)?;
                for line in other.to_string().lines() {
                    writeln!(f, "  {line}")?;
                }
                self.footer(f)
            }
        }
    }
}
