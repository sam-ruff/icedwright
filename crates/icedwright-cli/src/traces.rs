//! `cargo icedwright trace show`, `step`, `locate` and `query`: what studio's trace viewer
//! shows, as text for a person or JSON for an agent. Each command builds one report from
//! `icedwright_insight`'s model, then prints it either way, so the two never disagree.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use icedwright_insight::InsightError;
use icedwright_insight::failure::FailureSummary;
use icedwright_insight::locate::{Picked, pick, query_nodes};
use icedwright_insight::step::{
    Marker, Moment, Source, StepInfo, diff_summary, duration, origin_label, size_label,
    task_change_label,
};
use icedwright_insight::trace::TraceInfo;
use icedwright_locator::SuggestRule;
use icedwright_trace::{StepKind, TraceReader};
use icedwright_types::{Point, Rect, VirtualDuration};
use serde::Serialize;

use crate::cli::{At, FrameChoice};
use crate::draw;
use crate::error::CliError;
use crate::system::Fs;

/// The schema of `trace show --json`.
pub const SHOW_SCHEMA: &str = "icedwright/trace-show/1";
/// The schema of `trace step --json`.
pub const STEP_SCHEMA: &str = "icedwright/trace-step/1";
/// The schema of `trace step --tree --json`.
pub const TREE_SCHEMA: &str = "icedwright/trace-tree/1";
/// The schema of `trace step --frame --json`.
pub const FRAME_SCHEMA: &str = "icedwright/trace-frame/1";
/// The schema of `trace locate --json`.
pub const LOCATE_SCHEMA: &str = "icedwright/trace-locate/1";
/// The schema of `trace query --json`.
pub const QUERY_SCHEMA: &str = "icedwright/trace-query/1";

/// A trace read from disk, with the reader kept for its frames and tree text.
#[derive(Debug)]
pub struct Opened {
    /// Where it was read from.
    pub path: PathBuf,
    /// The archive.
    pub reader: TraceReader,
    /// What it says.
    pub info: TraceInfo,
}

impl Opened {
    /// Reads the trace at `path`.
    pub fn read(fs: &dyn Fs, path: &Path) -> Result<Self, CliError> {
        if !fs.is_file(path) {
            return Err(CliError::NotFound(path.to_path_buf()));
        }
        let not_a_trace = |reason: String| CliError::NotATrace {
            path: path.to_path_buf(),
            reason,
        };
        let reader =
            TraceReader::from_bytes(fs.read(path)?).map_err(|e| not_a_trace(e.to_string()))?;
        let info = TraceInfo::from_reader(&reader).map_err(|e| not_a_trace(e.to_string()))?;
        Ok(Self {
            path: path.to_path_buf(),
            reader,
            info,
        })
    }

    /// Step `number`, counted from 1.
    pub fn step(&self, number: usize) -> Result<&StepInfo, CliError> {
        number
            .checked_sub(1)
            .and_then(|index| self.info.steps.get(index))
            .ok_or(CliError::NoSuchStep {
                step: number,
                count: self.info.steps.len(),
            })
    }

    fn file(&self) -> String {
        self.path.display().to_string()
    }
}

fn ms(value: VirtualDuration) -> u64 {
    u64::try_from(value.as_millis()).unwrap_or(u64::MAX)
}

/// A rectangle in logical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Bounds {
    /// Left edge.
    pub x: f32,
    /// Top edge.
    pub y: f32,
    /// Width.
    pub width: f32,
    /// Height.
    pub height: f32,
}

impl From<Rect> for Bounds {
    fn from(rect: Rect) -> Self {
        Self {
            x: rect.x,
            y: rect.y,
            width: rect.width,
            height: rect.height,
        }
    }
}

impl std::fmt::Display for Bounds {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{},{} {}x{}", self.x, self.y, self.width, self.height)
    }
}

/// A point in logical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct XY {
    /// Across.
    pub x: f32,
    /// Down.
    pub y: f32,
}

impl From<Point> for XY {
    fn from(point: Point) -> Self {
        Self {
            x: point.x,
            y: point.y,
        }
    }
}

/// What a failure report says, with the step it happened in.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[must_use]
pub struct FailureReport {
    /// The failing step, counted from 1, or `None` when only the test's own message failed.
    pub step: Option<usize>,
    /// The report's first line.
    pub headline: String,
    /// What the assertion wanted.
    pub expected: Option<String>,
    /// What it found.
    pub received: Option<String>,
    /// The path of the node closest to what the locator wanted.
    pub closest: Option<String>,
    /// All of it in one line.
    pub reason: Option<String>,
}

impl FailureReport {
    fn new(step: Option<usize>, summary: FailureSummary) -> Self {
        Self {
            step,
            reason: summary.reason(),
            headline: summary.headline,
            expected: summary.expected,
            received: summary.received,
            closest: summary.closest,
        }
    }

    fn write_text(&self, out: &mut String) {
        let _ = writeln!(out, "failure     {}", self.headline);
        let fields = [
            ("expected", &self.expected),
            ("received", &self.received),
            ("closest", &self.closest),
            ("reason", &self.reason),
        ];
        for (name, value) in fields {
            if let Some(value) = value {
                let _ = writeln!(out, "{name:<11} {value}");
            }
        }
    }
}

/// One row of the step list.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StepRow {
    /// Counted from 1.
    pub number: usize,
    /// `action`, `expect`, `advance`, `task`, `window` or `other`.
    pub category: &'static str,
    /// What it did, such as `click` or `expect to_be_visible`.
    pub verb: String,
    /// What it did it to, such as a selector.
    pub target: String,
    /// The whole call in one line.
    pub label: String,
    /// When it began, in virtual milliseconds from boot.
    pub start_ms: u64,
    /// How long it took in virtual milliseconds.
    pub duration_ms: u64,
    /// `passed`, `failed` or `panicked`.
    pub outcome: &'static str,
    /// Where the test made the call, as `file:line:column`.
    pub location: String,
}

impl StepRow {
    fn new(number: usize, step: &StepInfo) -> Self {
        let (verb, target) = step.title();
        let location = step.location();
        Self {
            number,
            category: step.category.name(),
            verb,
            target,
            label: step.label.clone(),
            start_ms: ms(step.step.virtual_start),
            duration_ms: ms(step.duration()),
            outcome: step.outcome(),
            location: format!("{}:{}:{}", location.file, location.line, location.column),
        }
    }
}

/// `trace show`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[must_use]
pub struct ShowReport {
    /// [`SHOW_SCHEMA`].
    pub schema: &'static str,
    /// The trace file.
    pub file: String,
    /// The test's name.
    pub test: String,
    /// The crate the test belongs to.
    #[serde(rename = "crate")]
    pub crate_name: String,
    /// The icedwright version that wrote the trace.
    pub written_by: String,
    /// `passed` or `failed`.
    pub outcome: &'static str,
    /// How many steps it has.
    pub step_count: usize,
    /// When the last step ended, in virtual milliseconds from boot.
    pub duration_ms: u64,
    /// Frames dropped to fit the size cap.
    pub frames_dropped: u32,
    /// What went wrong, when anything did.
    pub failure: Option<FailureReport>,
    /// Every step.
    pub steps: Vec<StepRow>,
}

impl ShowReport {
    /// The report for `trace`.
    pub fn new(trace: &Opened) -> Self {
        let info = &trace.info;
        let failing = info.first_failure().map(|index| index + 1);
        let failure = info
            .failure()
            .map(|summary| FailureReport::new(failing, summary));
        Self {
            schema: SHOW_SCHEMA,
            file: trace.file(),
            test: info.meta.test.clone(),
            crate_name: info.meta.crate_name.clone(),
            written_by: info.written_by.clone(),
            outcome: if failure.is_some() {
                "failed"
            } else {
                "passed"
            },
            step_count: info.steps.len(),
            duration_ms: ms(info.duration()),
            frames_dropped: info.frames_dropped,
            failure,
            steps: info
                .steps
                .iter()
                .enumerate()
                .map(|(index, step)| StepRow::new(index + 1, step))
                .collect(),
        }
    }

    /// The report for a person.
    #[must_use]
    pub fn text(&self) -> String {
        let mut out = String::new();
        let _ = writeln!(out, "trace       {}", self.file);
        let _ = writeln!(out, "test        {}", self.test);
        let outcome = match self.failure.as_ref().and_then(|f| f.step) {
            Some(step) => format!("failed at step {step}"),
            None => self.outcome.to_owned(),
        };
        let _ = writeln!(out, "outcome     {outcome}");
        let _ = writeln!(out, "steps       {}", self.step_count);
        let _ = writeln!(
            out,
            "duration    {} of virtual time",
            duration(VirtualDuration::from_millis(self.duration_ms))
        );
        let _ = writeln!(out, "written by  icedwright {}", self.written_by);
        if self.frames_dropped > 0 {
            let _ = writeln!(
                out,
                "frames      {} dropped to fit the size cap",
                self.frames_dropped
            );
        }
        if let Some(failure) = &self.failure {
            out.push('\n');
            failure.write_text(&mut out);
        }
        out.push('\n');
        let verb = self.steps.iter().map(|s| s.verb.len()).max().unwrap_or(0);
        let target = self.steps.iter().map(|s| s.target.len()).max().unwrap_or(0);
        for row in &self.steps {
            let start = duration(VirtualDuration::from_millis(row.start_ms));
            let took = duration(VirtualDuration::from_millis(row.duration_ms));
            let _ = writeln!(
                out,
                "{:>4}  {:<verb$}  {:<target$}  at {start:<8}  took {took:<8}  {:<8}  {}",
                row.number, row.verb, row.target, row.outcome, row.location
            );
        }
        out
    }
}

/// Where the test made a call.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Location {
    /// The file, as `file!()` prints it.
    pub file: String,
    /// One-based.
    pub line: u32,
    /// One-based.
    pub column: u32,
}

/// How a step's input is marked.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[must_use]
pub enum MarkerReport {
    /// A mouse or touch press.
    Pointer {
        /// Across.
        x: f32,
        /// Down.
        y: f32,
    },
    /// A chord pressed on the focused node.
    Keys {
        /// The chord, such as `Enter`.
        chord: String,
        /// The focused node.
        on: Option<Bounds>,
    },
    /// Text typed into a node; empty for a clear.
    Typed {
        /// The text.
        text: String,
        /// The node typed into.
        on: Option<Bounds>,
    },
}

impl MarkerReport {
    fn new(marker: Marker) -> Self {
        match marker {
            Marker::Pointer(point) => MarkerReport::Pointer {
                x: point.x,
                y: point.y,
            },
            Marker::Keys { on, chord } => MarkerReport::Keys {
                chord,
                on: on.map(Bounds::from),
            },
            Marker::Typed { on, text } => MarkerReport::Typed {
                text,
                on: on.map(Bounds::from),
            },
        }
    }

    fn text(&self) -> String {
        match self {
            MarkerReport::Pointer { x, y } => format!("pointer at {x},{y}"),
            MarkerReport::Keys { chord, .. } => format!("key {chord}"),
            MarkerReport::Typed { text, .. } if text.is_empty() => "cleared".to_owned(),
            MarkerReport::Typed { text, .. } => format!("typed {text:?}"),
        }
    }
}

/// A step's failure in full.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StepFailure {
    /// The whole report the harness wrote.
    pub report: String,
    /// Its first line.
    pub headline: String,
    /// What the assertion wanted.
    pub expected: Option<String>,
    /// What it found.
    pub received: Option<String>,
    /// The path of the node closest to what the locator wanted.
    pub closest: Option<String>,
    /// All of it in one line.
    pub reason: Option<String>,
}

/// A line of the call log.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LogEntry {
    /// When, in virtual milliseconds from boot.
    pub at_ms: u64,
    /// What the harness did.
    pub text: String,
}

/// One evaluation of an `expect`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AttemptEntry {
    /// When, in virtual milliseconds from boot.
    pub at_ms: u64,
    /// How many nodes matched.
    pub matched: u32,
    /// The nearest-match text.
    pub detail: String,
}

/// A change in a task's life.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TaskEntry {
    /// When, in virtual milliseconds from boot.
    pub at_ms: u64,
    /// The task's ordinal in the trace, such as `task 0`.
    pub task: String,
    /// Its name, for a named task.
    pub name: Option<String>,
    /// What happened, such as `spawned by message 0`.
    pub change: String,
}

/// A message the app produced.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MessageEntry {
    /// When, in virtual milliseconds from boot.
    pub at_ms: u64,
    /// What produced it, such as `input event 0` or `task 0`.
    pub origin: String,
    /// The variant name, when the message type derives `Messages`.
    pub variant: Option<String>,
    /// Its `Debug` text, cut to 4 KiB.
    pub debug: String,
    /// The length of the `Debug` text before it was cut.
    pub full_len: Option<u64>,
}

/// A changed node.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ChangedNode {
    /// Its path.
    pub path: String,
    /// The fields that differ.
    pub fields: Vec<String>,
}

/// What changed in the tree between before and after a step.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[must_use]
pub struct DiffReport {
    /// Paths only after.
    pub added: Vec<String>,
    /// Paths in both whose nodes differ.
    pub changed: Vec<ChangedNode>,
    /// Paths only before.
    pub removed: Vec<String>,
}

impl DiffReport {
    fn new(step: &StepInfo) -> Self {
        Self {
            added: step.diff.added.iter().map(ToString::to_string).collect(),
            changed: step
                .diff
                .changed
                .iter()
                .map(|change| ChangedNode {
                    path: change.path.to_string(),
                    fields: change.fields.iter().map(ToString::to_string).collect(),
                })
                .collect(),
            removed: step.diff.removed.iter().map(ToString::to_string).collect(),
        }
    }
}

/// A line of the test's source.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SourceLine {
    /// One-based.
    pub number: u32,
    /// The line as written.
    pub text: String,
}

/// The test's source around a call.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[must_use]
pub struct SourceReport {
    /// The file.
    pub file: String,
    /// The call's line.
    pub line: u32,
    /// The lines either side of it.
    pub lines: Vec<SourceLine>,
}

/// Which frames a step kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct FramesKept {
    /// The frame before it.
    pub before: bool,
    /// The frame once it settled.
    pub after: bool,
}

/// A file the test attached.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AttachmentEntry {
    /// Its name.
    pub name: String,
    /// Its size in bytes.
    pub bytes: usize,
}

/// `trace step`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[must_use]
pub struct StepReport {
    /// [`STEP_SCHEMA`].
    pub schema: &'static str,
    /// The trace file.
    pub file: String,
    /// The step, counted from 1.
    pub step: usize,
    /// How many steps the trace has.
    pub step_count: usize,
    /// The whole call in one line.
    pub label: String,
    /// `action`, `expect`, `advance`, `task`, `window` or `other`.
    pub category: &'static str,
    /// What it did.
    pub verb: String,
    /// What it did it to.
    pub target: String,
    /// The selector it used.
    pub locator: Option<String>,
    /// The node an action's locator resolved to, printed.
    pub resolved: Option<String>,
    /// The point an action recorded.
    pub point: Option<XY>,
    /// What a keyboard action entered.
    pub input: Option<String>,
    /// Where the test made the call.
    pub location: Location,
    /// When it began, in virtual milliseconds from boot.
    pub start_ms: u64,
    /// When it ended.
    pub end_ms: u64,
    /// How long it took.
    pub duration_ms: u64,
    /// `passed`, `failed` or `panicked`.
    pub outcome: &'static str,
    /// Its failure, when it failed.
    pub failure: Option<StepFailure>,
    /// The bounds of the node it acted on or tested.
    pub target_bounds: Option<Bounds>,
    /// The bounds of the node a failed locator came closest to.
    pub closest_bounds: Option<Bounds>,
    /// How its input is marked.
    pub marker: Option<MarkerReport>,
    /// The call log.
    pub log: Vec<LogEntry>,
    /// Each evaluation of an `expect`.
    pub attempts: Vec<AttemptEntry>,
    /// Task activity during the step.
    pub tasks: Vec<TaskEntry>,
    /// Messages during the step.
    pub messages: Vec<MessageEntry>,
    /// A unified diff of the state's `Debug` text, when the test traced state.
    pub state_diff: Option<String>,
    /// What changed in the tree.
    pub tree_diff: DiffReport,
    /// The source around the call, when the trace carries the file.
    pub source: Option<SourceReport>,
    /// Which frames it kept.
    pub frames: FramesKept,
    /// Every file the test attached to the trace.
    pub attachments: Vec<AttachmentEntry>,
}

impl StepReport {
    /// The report for step `number` of `trace`.
    pub fn new(trace: &Opened, number: usize) -> Result<Self, CliError> {
        let step = trace.step(number)?;
        let (verb, target) = step.title();
        let (resolved, point, input) = match &step.step.kind {
            StepKind::Action {
                resolved,
                point,
                input,
                ..
            } => (resolved.clone(), point.map(XY::from), input.clone()),
            _ => (None, None, None),
        };
        let failure = step.failure().map(|report| {
            let summary = FailureSummary::parse(report);
            StepFailure {
                report: report.to_owned(),
                reason: summary.reason(),
                headline: summary.headline,
                expected: summary.expected,
                received: summary.received,
                closest: summary.closest,
            }
        });
        let frames = trace.info.frames();
        let kept = frames.get(number - 1).map_or(
            FramesKept {
                before: false,
                after: false,
            },
            |(b, a)| FramesKept {
                before: b.is_some(),
                after: a.is_some(),
            },
        );
        let s = &step.step;
        Ok(Self {
            schema: STEP_SCHEMA,
            file: trace.file(),
            step: number,
            step_count: trace.info.steps.len(),
            label: step.label.clone(),
            category: step.category.name(),
            verb,
            target,
            locator: step.locator().map(str::to_owned),
            resolved,
            point,
            input,
            location: Location {
                file: s.location.file.clone(),
                line: s.location.line,
                column: s.location.column,
            },
            start_ms: ms(s.virtual_start),
            end_ms: ms(s.virtual_end),
            duration_ms: ms(step.duration()),
            outcome: step.outcome(),
            failure,
            target_bounds: step.target.map(Bounds::from),
            closest_bounds: step.closest().map(Bounds::from),
            marker: step.marker().map(MarkerReport::new),
            log: s
                .log
                .iter()
                .map(|line| LogEntry {
                    at_ms: ms(line.at),
                    text: line.text.clone(),
                })
                .collect(),
            attempts: s
                .attempts
                .iter()
                .map(|a| AttemptEntry {
                    at_ms: ms(a.at),
                    matched: a.matched,
                    detail: a.detail.clone(),
                })
                .collect(),
            tasks: s
                .tasks
                .iter()
                .map(|t| TaskEntry {
                    at_ms: ms(t.at),
                    task: t.id.to_string(),
                    name: t.name.clone(),
                    change: task_change_label(&t.change),
                })
                .collect(),
            messages: s
                .messages
                .iter()
                .map(|m| MessageEntry {
                    at_ms: ms(m.at),
                    origin: origin_label(&m.origin),
                    variant: m.variant.as_deref().map(str::to_owned),
                    debug: m.debug.clone(),
                    full_len: m.full_len,
                })
                .collect(),
            state_diff: s.state_diff.clone(),
            tree_diff: DiffReport::new(step),
            source: step
                .source
                .as_ref()
                .map(|source| source_report(step, source)),
            frames: kept,
            attachments: trace
                .info
                .attachments
                .iter()
                .map(|(name, bytes)| AttachmentEntry {
                    name: name.clone(),
                    bytes: bytes.len(),
                })
                .collect(),
        })
    }

    /// The report for a person.
    #[must_use]
    pub fn text(&self) -> String {
        let mut out = String::new();
        let _ = writeln!(
            out,
            "step {} of {}  {}",
            self.step, self.step_count, self.label
        );
        let mut field = |name: &str, value: Option<String>| {
            if let Some(value) = value {
                let _ = writeln!(out, "{name:<11} {value}");
            }
        };
        field("kind", Some(self.category.to_owned()));
        field("verb", Some(self.verb.clone()));
        field("locator", self.locator.clone());
        field("resolved", self.resolved.clone());
        field("point", self.point.map(|p| format!("{},{}", p.x, p.y)));
        field("input", self.input.as_ref().map(|i| format!("{i:?}")));
        field("target", self.target_bounds.map(|b| b.to_string()));
        field("marker", self.marker.as_ref().map(MarkerReport::text));
        field(
            "at",
            Some(format!(
                "{}:{}:{}",
                self.location.file, self.location.line, self.location.column
            )),
        );
        field(
            "time",
            Some(format!(
                "{} to {}, took {}",
                duration(VirtualDuration::from_millis(self.start_ms)),
                duration(VirtualDuration::from_millis(self.end_ms)),
                duration(VirtualDuration::from_millis(self.duration_ms))
            )),
        );
        field("outcome", Some(self.outcome.to_owned()));
        field(
            "frames",
            Some(match (self.frames.before, self.frames.after) {
                (true, true) => "before and after kept".to_owned(),
                (true, false) => "before kept, after not kept".to_owned(),
                (false, true) => "after kept, before not kept".to_owned(),
                (false, false) => "none kept".to_owned(),
            }),
        );
        field(
            "tree",
            Some(format!(
                "{} added, {} changed, {} removed",
                self.tree_diff.added.len(),
                self.tree_diff.changed.len(),
                self.tree_diff.removed.len()
            )),
        );
        if let Some(failure) = &self.failure {
            out.push_str("\nfailure\n");
            for line in failure.report.lines() {
                let _ = writeln!(out, "  {line}");
            }
            if let Some(reason) = &failure.reason {
                let _ = writeln!(out, "reason      {reason}");
            }
            if let Some(bounds) = self.closest_bounds {
                let _ = writeln!(out, "closest at  {bounds}");
            }
        }
        section(
            &mut out,
            "log",
            self.log.iter().map(|l| at(l.at_ms, &l.text)),
        );
        if !self.attempts.is_empty() {
            section(
                &mut out,
                "attempts",
                self.attempts
                    .iter()
                    .map(|a| at(a.at_ms, &format!("{} matched  {}", a.matched, a.detail))),
            );
        }
        section(
            &mut out,
            "tasks",
            self.tasks.iter().map(|t| {
                let name = t
                    .name
                    .as_deref()
                    .map(|n| format!(" {n}"))
                    .unwrap_or_default();
                at(t.at_ms, &format!("{}{name}  {}", t.task, t.change))
            }),
        );
        section(
            &mut out,
            "messages",
            self.messages
                .iter()
                .map(|m| at(m.at_ms, &format!("{}  {}", m.origin, m.debug))),
        );
        if let Some(diff) = &self.state_diff {
            section(&mut out, "state", diff.lines().map(str::to_owned));
        }
        match &self.source {
            Some(source) => section(
                &mut out,
                &format!("source {}", source.file),
                source.lines.iter().map(|l| {
                    let mark = if l.number == source.line { ">" } else { " " };
                    format!("{mark} {:>4}  {}", l.number, l.text)
                }),
            ),
            None => {
                let _ = writeln!(out, "\nsource      not in the trace");
            }
        }
        if !self.attachments.is_empty() {
            section(
                &mut out,
                "attachments",
                self.attachments
                    .iter()
                    .map(|a| format!("{}  {}", a.name, size_label(a.bytes))),
            );
        }
        out
    }
}

fn at(at_ms: u64, text: &str) -> String {
    format!(
        "{:>8}  {text}",
        duration(VirtualDuration::from_millis(at_ms))
    )
}

fn section(out: &mut String, name: &str, lines: impl Iterator<Item = String>) {
    let lines: Vec<String> = lines.collect();
    if lines.is_empty() {
        let _ = writeln!(out, "\n{name:<11} none");
        return;
    }
    let _ = writeln!(out, "\n{name}");
    for line in lines {
        let _ = writeln!(out, "  {line}");
    }
}

fn source_report(step: &StepInfo, source: &Source) -> SourceReport {
    SourceReport {
        file: step.location().file.clone(),
        line: source.line,
        lines: source
            .around(Source::CONTEXT, Source::CONTEXT)
            .into_iter()
            .map(|(number, text)| SourceLine {
                number,
                text: text.to_owned(),
            })
            .collect(),
    }
}

fn moment(before: bool) -> Moment {
    if before {
        Moment::Before
    } else {
        Moment::After
    }
}

fn moment_name(moment: Moment) -> &'static str {
    match moment {
        Moment::Before => "before",
        Moment::After => "after",
    }
}

/// `trace step --tree`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[must_use]
pub struct TreeReport {
    /// [`TREE_SCHEMA`].
    pub schema: &'static str,
    /// The trace file.
    pub file: String,
    /// The step, counted from 1.
    pub step: usize,
    /// `before` or `after`.
    pub moment: &'static str,
    /// What changed from before the step to after it.
    pub diff: DiffReport,
    /// The tree as the trace stores it: YAML with bounds and ids.
    pub yaml: String,
}

impl TreeReport {
    /// The tree of step `number` at the moment `before` picks.
    pub fn new(trace: &Opened, number: usize, before: bool) -> Result<Self, CliError> {
        let step = trace.step(number)?;
        let moment = moment(before);
        let blob = match moment {
            Moment::Before => &step.step.tree_before,
            Moment::After => &step.step.tree_after,
        };
        let yaml = trace.reader.tree(blob).map_err(InsightError::from)?;
        Ok(Self {
            schema: TREE_SCHEMA,
            file: trace.file(),
            step: number,
            moment: moment_name(moment),
            diff: DiffReport::new(step),
            yaml,
        })
    }

    /// The tree as YAML, after a comment line saying which it is and what changed.
    #[must_use]
    pub fn text(&self, step: &StepInfo) -> String {
        format!(
            "# step {}, {} it: {}\n{}",
            self.step,
            self.moment,
            diff_summary(&step.diff),
            self.yaml
        )
    }
}

/// `trace step --frame`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[must_use]
pub struct FrameReport {
    /// [`FRAME_SCHEMA`].
    pub schema: &'static str,
    /// The trace file.
    pub file: String,
    /// The step, counted from 1.
    pub step: usize,
    /// `before`, `action` or `after`.
    pub frame: &'static str,
    /// Where the PNG went.
    pub path: String,
    /// Width in physical pixels.
    pub width: u32,
    /// Height in physical pixels.
    pub height: u32,
    /// Physical pixels per logical pixel.
    pub scale: f32,
    /// For `action`, the outline drawn: the target, or the node a failed locator came
    /// closest to.
    pub outline: Option<Bounds>,
    /// For `action`, the point marked.
    pub point: Option<XY>,
}

impl FrameReport {
    /// The path, for a person or a tool to open.
    #[must_use]
    pub fn text(&self) -> String {
        format!("{}\n", self.path)
    }
}

/// Writes frame `choice` of step `number` to `out` as a PNG.
pub fn write_frame(
    fs: &dyn Fs,
    trace: &Opened,
    number: usize,
    choice: FrameChoice,
    out: &Path,
) -> Result<FrameReport, CliError> {
    let step = trace.step(number)?;
    let frames = trace.info.frames();
    let (before, after) = frames.get(number - 1).copied().unwrap_or((None, None));
    let blob = match choice {
        FrameChoice::Before => before,
        FrameChoice::After => after,
        FrameChoice::Action => before.or(after),
    };
    let Some(blob) = blob else {
        return Err(CliError::NoFrame {
            step: number,
            frame: if choice == FrameChoice::After {
                "after"
            } else {
                "before"
            },
        });
    };
    let png = trace.reader.frame(&blob).map_err(InsightError::from)?;
    let scale = trace.info.meta.scale_factor.get();
    let mut rgba = icedwright_insight::frame::decode_png(png.as_bytes())?;
    let (outline, point) = match choice {
        FrameChoice::Action => (
            step.acted_on().or_else(|| step.closest()),
            step.action_point(),
        ),
        FrameChoice::Before | FrameChoice::After => (None, None),
    };
    let bytes = match choice {
        FrameChoice::Action => {
            draw::mark(&mut rgba, scale, outline, point);
            draw::encode(rgba.clone(), scale)?
        }
        FrameChoice::Before | FrameChoice::After => png.into_bytes(),
    };
    fs.write_bytes(out, &bytes)?;
    Ok(FrameReport {
        schema: FRAME_SCHEMA,
        file: trace.file(),
        step: number,
        frame: choice.name(),
        path: out.display().to_string(),
        width: rgba.width,
        height: rgba.height,
        scale,
        outline: outline.map(Bounds::from),
        point: point.map(XY::from),
    })
}

/// One locator for the picked node.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[must_use]
pub struct CandidateReport {
    /// The locator as Rust, such as `get_by_role(role::Button).name("Add")`.
    pub rust: String,
    /// The locator as a selector, such as `role=button[name="Add"]`.
    pub selector: String,
    /// The rule that made it: `test-id`, `role-name`, `label`, `placeholder`, `tooltip`,
    /// `text`, `scoped` or `structural`.
    pub rule: &'static str,
    /// How many nodes it matches in the tree.
    pub matches: usize,
    /// Why it may break, for a structural locator.
    pub warning: Option<String>,
}

fn rule_name(rule: SuggestRule) -> &'static str {
    match rule {
        SuggestRule::TestId => "test-id",
        SuggestRule::RoleName => "role-name",
        SuggestRule::Label => "label",
        SuggestRule::Placeholder => "placeholder",
        SuggestRule::Tooltip => "tooltip",
        SuggestRule::Text => "text",
        SuggestRule::Scoped => "scoped",
        SuggestRule::Structural => "structural",
        _ => "other",
    }
}

/// A node, by its path and bounds.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[must_use]
pub struct NodeReport {
    /// Its stable path.
    pub path: String,
    /// Its bounds in logical pixels.
    pub bounds: Bounds,
}

/// `trace locate`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[must_use]
pub struct LocateReport {
    /// [`LOCATE_SCHEMA`].
    pub schema: &'static str,
    /// The trace file.
    pub file: String,
    /// The step, counted from 1.
    pub step: usize,
    /// The tree looked in: `before` or `after`.
    pub moment: &'static str,
    /// The point asked about.
    pub at: XY,
    /// The node under it that a locator can name, or `None` when there is none.
    pub node: Option<NodeReport>,
    /// The recommended locator as Rust.
    pub recommended: Option<String>,
    /// Every locator that finds the node, recommended first.
    pub candidates: Vec<CandidateReport>,
}

impl LocateReport {
    /// What studio's picker shows for `at` in step `number`.
    pub fn new(trace: &Opened, number: usize, at: At, before: bool) -> Result<Self, CliError> {
        let step = trace.step(number)?;
        let moment = moment(before);
        let picked = pick(step.tree(moment), Point::new(at.x, at.y));
        let recommended = picked.as_ref().and_then(Picked::recommended);
        let (node, candidates) = match picked {
            None => (None, Vec::new()),
            Some(picked) => (
                Some(NodeReport {
                    path: picked.path,
                    bounds: picked.bounds.into(),
                }),
                picked
                    .candidates
                    .into_iter()
                    .map(|c| CandidateReport {
                        rust: c.suggestion.locator.to_rust_string(""),
                        selector: c.suggestion.locator.to_string(),
                        rule: rule_name(c.suggestion.rule),
                        matches: c.matches,
                        warning: c.suggestion.warning,
                    })
                    .collect(),
            ),
        };
        Ok(Self {
            schema: LOCATE_SCHEMA,
            file: trace.file(),
            step: number,
            moment: moment_name(moment),
            at: XY { x: at.x, y: at.y },
            node,
            recommended,
            candidates,
        })
    }

    /// The report for a person.
    #[must_use]
    pub fn text(&self) -> String {
        let mut out = String::new();
        let Some(node) = &self.node else {
            let _ = writeln!(
                out,
                "nothing a locator can name at {},{} in the tree {} step {}",
                self.at.x, self.at.y, self.moment, self.step
            );
            return out;
        };
        let _ = writeln!(out, "node         {}", node.path);
        let _ = writeln!(out, "bounds       {}", node.bounds);
        let Some((first, rest)) = self.candidates.split_first() else {
            out.push_str("no locator finds exactly this node\n");
            return out;
        };
        let _ = writeln!(
            out,
            "recommended  {}  {}",
            first.rust,
            matches(first.matches)
        );
        if let Some(warning) = &first.warning {
            let _ = writeln!(out, "             {warning}");
        }
        if !rest.is_empty() {
            out.push_str("alternatives\n");
            for candidate in rest {
                let _ = writeln!(out, "  {}  {}", candidate.rust, matches(candidate.matches));
            }
        }
        out
    }
}

fn matches(count: usize) -> String {
    if count == 1 {
        return "1 match".to_owned();
    }
    format!("{count} matches")
}

/// `trace query`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[must_use]
pub struct QueryReport {
    /// [`QUERY_SCHEMA`].
    pub schema: &'static str,
    /// The trace file.
    pub file: String,
    /// The step, counted from 1.
    pub step: usize,
    /// The tree looked in: `before` or `after`.
    pub moment: &'static str,
    /// The locator as typed.
    pub locator: String,
    /// How many nodes it matches.
    pub count: usize,
    /// Each match, in tree order.
    pub matches: Vec<NodeReport>,
    /// Why the locator does not parse, when it does not.
    pub error: Option<String>,
}

impl QueryReport {
    /// What `locator` matches in step `number`.
    pub fn new(
        trace: &Opened,
        number: usize,
        locator: &str,
        before: bool,
    ) -> Result<Self, CliError> {
        let step = trace.step(number)?;
        let moment = moment(before);
        let tree = step.tree(moment);
        let (matches, error) = match query_nodes(tree, locator) {
            Ok(ids) => (
                ids.iter()
                    .filter_map(|id| tree.get(*id))
                    .map(|node| NodeReport {
                        path: node.path.to_string(),
                        bounds: node.bounds.into(),
                    })
                    .collect(),
                None,
            ),
            Err(error) => (Vec::new(), Some(error)),
        };
        Ok(Self {
            schema: QUERY_SCHEMA,
            file: trace.file(),
            step: number,
            moment: moment_name(moment),
            locator: locator.to_owned(),
            count: matches.len(),
            matches,
            error,
        })
    }

    /// The report for a person.
    #[must_use]
    pub fn text(&self) -> String {
        let mut out = String::new();
        if let Some(error) = &self.error {
            let _ = writeln!(out, "{:?} does not parse: {error}", self.locator);
            return out;
        }
        let _ = writeln!(
            out,
            "{} for {} in the tree {} step {}",
            matches(self.count),
            self.locator,
            self.moment,
            self.step
        );
        for node in &self.matches {
            let _ = writeln!(out, "  {}  {}", node.path, node.bounds);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use icedwright_insight::fixture;
    use mockall::predicate::eq;

    use super::*;
    use crate::system::MockFs;

    fn opened() -> Result<Opened, CliError> {
        let bytes = fixture::trace_bytes()?;
        let mut fs = MockFs::new();
        fs.expect_is_file().returning(|_| true);
        fs.expect_read().return_once(move |_| Ok(bytes));
        Opened::read(&fs, Path::new("t.iwtrace"))
    }

    #[test]
    fn a_missing_file_or_one_that_is_not_a_trace_is_refused() {
        let mut fs = MockFs::new();
        fs.expect_is_file()
            .returning(|path| path == Path::new("junk.iwtrace"));
        fs.expect_read().returning(|_| Ok(b"not a zip".to_vec()));
        assert!(matches!(
            Opened::read(&fs, Path::new("gone.iwtrace")),
            Err(CliError::NotFound(_))
        ));
        let error = Opened::read(&fs, Path::new("junk.iwtrace")).err();
        assert!(
            matches!(&error, Some(CliError::NotATrace { path, .. }) if path == Path::new("junk.iwtrace")),
            "{error:?}"
        );
    }

    #[test]
    fn steps_are_counted_from_one() -> Result<(), CliError> {
        let trace = opened()?;
        assert_eq!(trace.step(1)?.label, "fill role=textbox[name=\"New todo\"]");
        for bad in [0, 4] {
            assert!(matches!(
                trace.step(bad),
                Err(CliError::NoSuchStep { step, count: 3 }) if step == bad
            ));
        }
        Ok(())
    }

    #[test]
    fn show_summarises_the_trace_and_its_failure() -> Result<(), CliError> {
        let report = ShowReport::new(&opened()?);
        assert_eq!(report.outcome, "failed");
        assert_eq!(report.step_count, 3);
        assert_eq!(report.duration_ms, 5000);
        assert_eq!(report.failure.as_ref().and_then(|f| f.step), Some(3));
        assert_eq!(report.steps[1].verb, "click");
        assert_eq!(report.steps[1].target, "role=button[name=\"Add\"]");
        assert_eq!(report.steps[2].outcome, "failed");
        // The trace records the version that wrote it, which moves with every release.
        insta::assert_snapshot!(
            report
                .text()
                .replace(env!("CARGO_PKG_VERSION"), "[version]")
        );
        Ok(())
    }

    #[test]
    fn show_json_has_a_schema_and_every_step() -> Result<(), CliError> {
        let json = serde_json::to_value(ShowReport::new(&opened()?))?;
        assert_eq!(json["schema"], SHOW_SCHEMA);
        assert_eq!(json["crate"], "fixture");
        assert_eq!(json["failure"]["headline"], "expect timed out");
        assert_eq!(json["steps"][0]["location"], "tests/ui.rs:1:5");
        assert_eq!(json["steps"].as_array().map(Vec::len), Some(3));
        Ok(())
    }

    #[test]
    fn a_step_says_its_call_log_tasks_messages_and_source() -> Result<(), CliError> {
        let trace = opened()?;
        let report = StepReport::new(&trace, 2)?;
        assert_eq!(
            report.target_bounds.map(|b| b.to_string()).as_deref(),
            Some("10,40 60x24")
        );
        assert_eq!(
            report.marker,
            Some(MarkerReport::Pointer { x: 40.0, y: 52.0 })
        );
        assert_eq!(report.tasks.len(), 2);
        assert_eq!(report.tasks[0].change, "spawned by message 0");
        assert_eq!(report.messages[1].origin, "task 0");
        assert_eq!(report.tree_diff.added.len(), 1);
        assert!(report.state_diff.is_some());
        assert_eq!(report.source.as_ref().map(|s| s.lines.len()), Some(3));
        insta::assert_snapshot!(report.text());
        let json = serde_json::to_value(&report)?;
        assert_eq!(json["schema"], STEP_SCHEMA);
        assert_eq!(json["marker"]["kind"], "pointer");
        Ok(())
    }

    #[test]
    fn a_failed_expect_shows_its_report_and_attempts() -> Result<(), CliError> {
        let report = StepReport::new(&opened()?, 3)?;
        assert_eq!(report.outcome, "failed");
        assert_eq!(
            report.failure.as_ref().map(|f| f.report.as_str()),
            Some("expect timed out")
        );
        assert_eq!(report.attempts.len(), 1);
        assert!(report.text().contains("attempts\n"));
        Ok(())
    }

    #[test]
    fn the_tree_is_the_yaml_the_trace_stores() -> Result<(), CliError> {
        let trace = opened()?;
        let after = TreeReport::new(&trace, 2, false)?;
        assert_eq!(after.yaml, fixture::ADDED);
        let before = TreeReport::new(&trace, 2, true)?;
        assert_eq!(before.yaml, fixture::BOOT);
        let step = trace.step(2)?;
        assert!(
            after
                .text(step)
                .starts_with("# step 2, after it: 1 added, 0 changed, 0 removed\n- textbox")
        );
        Ok(())
    }

    #[test]
    fn a_frame_is_written_as_a_png_and_its_path_printed() -> Result<(), CliError> {
        let trace = opened()?;
        let mut fs = MockFs::new();
        fs.expect_write_bytes()
            .withf(|path, bytes| {
                path == Path::new("out/after.png") && bytes.starts_with(b"\x89PNG")
            })
            .times(1)
            .returning(|_, _| Ok(()));
        let report = write_frame(
            &fs,
            &trace,
            2,
            FrameChoice::After,
            Path::new("out/after.png"),
        )?;
        assert_eq!((report.width, report.height), (220, 100));
        assert_eq!(report.text(), "out/after.png\n");
        assert_eq!(report.outline, None);
        Ok(())
    }

    #[test]
    fn the_action_frame_outlines_the_target_and_marks_the_point() -> Result<(), CliError> {
        let trace = opened()?;
        let written = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let mut fs = MockFs::new();
        let keep = std::sync::Arc::clone(&written);
        fs.expect_write_bytes()
            .with(eq(PathBuf::from("a.png")), mockall::predicate::always())
            .returning(move |_, bytes| {
                if let Ok(mut kept) = keep.lock() {
                    kept.extend_from_slice(bytes);
                }
                Ok(())
            });
        let report = write_frame(&fs, &trace, 2, FrameChoice::Action, Path::new("a.png"))?;
        assert_eq!(
            report.outline.map(|b| b.to_string()).as_deref(),
            Some("10,40 60x24")
        );
        assert_eq!(report.point, Some(XY { x: 40.0, y: 52.0 }));
        let bytes = written.lock().map(|b| b.clone()).unwrap_or_default();
        let rgba = icedwright_insight::frame::decode_png(&bytes)?;
        let pixel =
            |x: usize, y: usize| rgba.pixels[(y * 220 + x) * 4..(y * 220 + x) * 4 + 4].to_vec();
        assert_eq!(
            pixel(10, 40),
            draw::OUTLINE.to_vec(),
            "the outline's corner"
        );
        assert_eq!(pixel(150, 90), vec![230; 4], "untouched");
        Ok(())
    }

    #[test]
    fn a_step_without_the_frame_says_so() -> Result<(), CliError> {
        let bytes = fixture::trace_bytes()?;
        let mut fs = MockFs::new();
        fs.expect_is_file().returning(|_| true);
        fs.expect_read().return_once(move |_| Ok(bytes));
        let mut trace = Opened::read(&fs, Path::new("t.iwtrace"))?;
        trace.info.frames_dropped = 1;
        for step in &mut trace.info.steps {
            step.step.frame_after = None;
        }
        let error = write_frame(
            &MockFs::new(),
            &trace,
            3,
            FrameChoice::After,
            Path::new("x.png"),
        )
        .err();
        assert!(
            matches!(
                error,
                Some(CliError::NoFrame {
                    step: 3,
                    frame: "after"
                })
            ),
            "{error:?}"
        );
        Ok(())
    }

    #[test]
    fn locate_recommends_the_locator_studio_would() -> Result<(), CliError> {
        let trace = opened()?;
        let report = LocateReport::new(&trace, 2, At { x: 30.0, y: 50.0 }, false)?;
        assert_eq!(
            report.recommended.as_deref(),
            Some("get_by_role(role::Button).name(\"Add\")")
        );
        assert_eq!(report.candidates[0].rule, "role-name");
        assert_eq!(report.candidates[0].selector, "role=button[name=\"Add\"]");
        assert!(report.candidates.iter().all(|c| c.matches == 1));
        insta::assert_snapshot!(report.text());
        let nothing = LocateReport::new(&trace, 2, At { x: 500.0, y: 500.0 }, false)?;
        assert_eq!(nothing.node, None);
        assert!(
            nothing
                .text()
                .starts_with("nothing a locator can name at 500,500")
        );
        Ok(())
    }

    #[test]
    fn a_query_lists_its_matches_or_why_it_does_not_parse() -> Result<(), CliError> {
        let trace = opened()?;
        let report = QueryReport::new(&trace, 2, "role=checkbox", false)?;
        assert_eq!(report.count, 1);
        assert_eq!(report.matches[0].bounds.to_string(), "10,70 120x20");
        assert_eq!(QueryReport::new(&trace, 2, "role=checkbox", true)?.count, 0);
        let bad = QueryReport::new(&trace, 2, "role=nonsense", false)?;
        assert!(bad.error.is_some());
        assert!(bad.text().contains("does not parse"));
        let json = serde_json::to_value(&report)?;
        assert_eq!(json["schema"], QUERY_SCHEMA);
        assert_eq!(json["matches"][0]["bounds"]["width"], 120.0);
        Ok(())
    }
}
