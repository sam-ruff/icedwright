//! A trace as studio shows it: every tree parsed, every frame decoded and every step's target
//! resolved once, when the file is opened or a headed step arrives, so scrubbing only picks
//! what to draw.

use std::collections::BTreeMap;
use std::sync::Arc;

use icedwright_semantics::{SemanticTree, TreeDiff, diff, yaml};
use icedwright_trace::{
    BlobHash, BlobRef, Png, SourceLocation, Step, StepKind, TraceMeta, TraceOrigin, TraceReader,
    TraceTaskChange, Yaml,
};
use icedwright_types::{Point, Rect, VirtualDuration};

use crate::error::StudioError;
use crate::frame::FrameImage;

/// What kind of call a step was, for its icon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Category {
    /// An action on a widget or a point.
    Action,
    /// An `expect`.
    Expect,
    /// A clock advance.
    Advance,
    /// Control of a named task.
    Task,
    /// A window change.
    Window,
    /// Anything newer than this studio.
    Other,
}

impl Category {
    /// The category of `kind`.
    #[must_use]
    pub fn of(kind: &StepKind) -> Self {
        match kind {
            StepKind::Action { .. } => Category::Action,
            StepKind::Expect { .. } => Category::Expect,
            StepKind::Advance { .. } => Category::Advance,
            StepKind::Task { .. } => Category::Task,
            StepKind::Window { .. } => Category::Window,
            _ => Category::Other,
        }
    }
}

/// The source around a step's line, when the trace or the disk has the file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    /// Every line of the file.
    pub lines: Arc<[String]>,
    /// The step's line, one-based.
    pub line: u32,
}

impl Source {
    /// The step's line, trimmed.
    #[must_use]
    pub fn current(&self) -> Option<&str> {
        let index = usize::try_from(self.line).ok()?.checked_sub(1)?;
        self.lines.get(index).map(|line| line.trim())
    }

    /// The lines from `before` above the step's line to `after` below it, each with its
    /// one-based number.
    #[must_use]
    pub fn around(&self, before: u32, after: u32) -> Vec<(u32, &str)> {
        let first = self.line.saturating_sub(before).max(1);
        let last = self.line.saturating_add(after);
        (first..=last)
            .filter_map(|number| {
                let index = usize::try_from(number).ok()?.checked_sub(1)?;
                self.lines.get(index).map(|line| (number, line.as_str()))
            })
            .collect()
    }
}

/// One step, ready to show.
#[derive(Debug, Clone)]
pub struct StepModel {
    /// The step as stored.
    pub step: Step,
    /// What the step did, in one line.
    pub label: String,
    /// What kind of call it was.
    pub category: Category,
    /// The tree before the step.
    pub tree_before: Arc<SemanticTree>,
    /// The tree once the step settled.
    pub tree_after: Arc<SemanticTree>,
    /// What changed between the two.
    pub diff: TreeDiff,
    /// The frame before the step, unless it was not kept.
    pub frame_before: Option<FrameImage>,
    /// The frame after the step, unless it was not kept.
    pub frame_after: Option<FrameImage>,
    /// The node the step acted on or tested, in frame coordinates.
    pub target: Option<Rect>,
    /// The test's source around the call, when known.
    pub source: Option<Source>,
}

impl StepModel {
    /// A step with its trees and frames, resolving its target once.
    #[must_use]
    pub fn new(
        step: Step,
        trees: (Arc<SemanticTree>, Arc<SemanticTree>),
        frames: (Option<FrameImage>, Option<FrameImage>),
        source: Option<Source>,
    ) -> Self {
        let (tree_before, tree_after) = trees;
        let target = target(&step.kind, &tree_before, &tree_after);
        Self {
            label: step_label(&step.kind),
            category: Category::of(&step.kind),
            diff: diff(&tree_before, &tree_after),
            tree_before,
            tree_after,
            frame_before: frames.0,
            frame_after: frames.1,
            target,
            source,
            step,
        }
    }

    /// Whether the step failed or panicked.
    #[must_use]
    pub fn failed(&self) -> bool {
        self.step.outcome.is_failure()
    }

    /// What the step did, as a short verb, and what it did it to, for a list row.
    #[must_use]
    pub fn title(&self) -> (String, String) {
        match &self.step.kind {
            StepKind::Action {
                action,
                locator,
                point,
                ..
            } => {
                let detail = match (locator, point) {
                    (Some(locator), _) => locator.as_str().to_owned(),
                    (None, Some(point)) => format!("at {}, {}", point.x, point.y),
                    (None, None) => String::new(),
                };
                (action.clone(), detail)
            }
            StepKind::Expect {
                subject,
                assertion,
                negated,
            } => {
                let not = if *negated { "not " } else { "" };
                (
                    format!("expect {not}{assertion}"),
                    subject.as_str().to_owned(),
                )
            }
            StepKind::Advance { by } => ("advance".to_owned(), crate::export::duration(*by)),
            StepKind::Task { name, control } => (control.clone(), name.clone()),
            StepKind::Window { window, change } => (change.clone(), format!("window {window}")),
            _ => (self.label.clone(), String::new()),
        }
    }

    /// The failure message, if it failed.
    #[must_use]
    pub fn failure(&self) -> Option<&str> {
        match &self.step.outcome {
            icedwright_trace::StepOutcome::Failed { message }
            | icedwright_trace::StepOutcome::Panicked { message } => Some(message),
            _ => None,
        }
    }

    /// The node the failure report names as closest to what the step's locator wanted, when
    /// the locator found nothing, in the tree the step started from.
    #[must_use]
    pub fn closest(&self) -> Option<Rect> {
        let path = FailureSummary::parse(self.failure()?).closest?;
        // The report names the window by its title, which a trace's tree leaves out, so
        // paths are compared below their window.
        let below = |path: &str| path.split_once(" / ").map(|(_, rest)| rest.to_owned());
        let wanted = below(&path)?;
        let node = self
            .tree_before
            .iter()
            .find(|node| below(&node.path.to_string()).as_deref() == Some(wanted.as_str()))?;
        (node.bounds.width > 0.0 && node.bounds.height > 0.0).then_some(node.bounds)
    }

    /// How long the step took in virtual time.
    #[must_use]
    pub fn duration(&self) -> VirtualDuration {
        self.step
            .virtual_end
            .saturating_sub(self.step.virtual_start)
    }

    /// The locator the step used, as canonical text.
    #[must_use]
    pub fn locator(&self) -> Option<&str> {
        match &self.step.kind {
            StepKind::Action {
                locator: Some(locator),
                ..
            } => Some(locator.as_str()),
            StepKind::Expect { subject, .. } => Some(subject.as_str()),
            _ => None,
        }
    }

    /// The point an action used: the recorded one, or the centre of its target.
    #[must_use]
    pub fn action_point(&self) -> Option<Point> {
        let StepKind::Action { point, .. } = &self.step.kind else {
            return None;
        };
        if !self.uses_pointer() {
            return None;
        }
        point.or_else(|| {
            self.target
                .map(|t| Point::new(t.x + t.width / 2.0, t.y + t.height / 2.0))
        })
    }

    /// Whether the step is a mouse or touch action, which presses at a point, rather than a
    /// keyboard one. An action studio does not know counts as one when it recorded a point.
    #[must_use]
    pub fn uses_pointer(&self) -> bool {
        let StepKind::Action { action, point, .. } = &self.step.kind else {
            return false;
        };
        let verb = action.split_whitespace().next().unwrap_or_default();
        match verb {
            "click" | "dblclick" | "triple_click" | "right_click" | "hover" | "drag_to"
            | "drop_files" | "scroll" | "check" | "uncheck" | "tap" | "set_checked" => true,
            "press" | "fill" | "press_sequentially" | "clear" | "focus" | "select_text"
            | "select_text_range" | "scroll_into_view" | "settle" | "dispatch" => false,
            _ => point.is_some(),
        }
    }

    /// What the step did to the app, for its mark on the snapshot: a press at a point, a
    /// chord on the focused node, or text typed into it.
    #[must_use]
    pub fn marker(&self) -> Option<Marker> {
        let StepKind::Action { action, input, .. } = &self.step.kind else {
            return None;
        };
        if self.uses_pointer() {
            return self.action_point().map(Marker::Pointer);
        }
        let verb = action.split_whitespace().next().unwrap_or_default();
        let on = self.target;
        match verb {
            "press" => Some(Marker::Keys {
                on,
                chord: input.clone().unwrap_or_else(|| "key".to_owned()),
            }),
            "fill" | "press_sequentially" => Some(Marker::Typed {
                on,
                text: input.clone().unwrap_or_default(),
            }),
            "clear" => Some(Marker::Typed {
                on,
                text: String::new(),
            }),
            _ => None,
        }
    }

    /// Whether the frame after the step differs from the frame before it; `None` when
    /// either is missing.
    #[must_use]
    pub fn visual_change(&self) -> Option<bool> {
        let before = self.frame_before.as_ref()?;
        let after = self.frame_after.as_ref()?;
        Some(before.pixels != after.pixels || before.rgba() != after.rgba())
    }

    /// The area to outline on the frame: the target, or a small square around the point an
    /// action used.
    #[must_use]
    pub fn acted_on(&self) -> Option<Rect> {
        self.target.or_else(|| {
            self.action_point().map(|p| {
                Rect::new(
                    Point::new(p.x - 4.0, p.y - 4.0),
                    icedwright_types::Size::new(8.0, 8.0),
                )
            })
        })
    }

    /// Where the test made the call.
    #[must_use]
    pub fn location(&self) -> &SourceLocation {
        &self.step.location
    }
}

/// The bounds of the node a step's locator names: in the tree before an action, or after an
/// `expect`, where what it found is what counts.
fn target(kind: &StepKind, before: &SemanticTree, after: &SemanticTree) -> Option<Rect> {
    let (selector, tree) = match kind {
        StepKind::Action {
            locator: Some(locator),
            ..
        } => (locator.as_str(), before),
        StepKind::Expect { subject, .. } => (subject.as_str(), after),
        _ => return None,
    };
    let parsed: icedwright_locator::Locator = selector.parse().ok()?;
    let id = icedwright_locator::resolve(tree, &parsed).ok()?;
    let bounds = tree.get(id)?.bounds;
    (bounds.width > 0.0 && bounds.height > 0.0).then_some(bounds)
}

/// A file the test attached to its trace.
#[derive(Debug, Clone)]
pub struct Attachment {
    /// Its file name.
    pub name: String,
    /// Its bytes, for saving.
    pub bytes: Arc<[u8]>,
    /// The image, when it is a PNG.
    pub image: Option<FrameImage>,
    /// The text, when it is short UTF-8.
    pub text: Option<String>,
}

impl Attachment {
    /// The longest text shown in place.
    pub const TEXT_LIMIT: usize = 64 * 1024;

    /// An attachment from its bytes, decoded once.
    #[must_use]
    pub fn new(name: String, bytes: Vec<u8>, scale: f32) -> Self {
        let image = name
            .ends_with(".png")
            .then(|| FrameImage::decode_png(&bytes, scale).ok())
            .flatten();
        let text = (image.is_none() && bytes.len() <= Self::TEXT_LIMIT)
            .then(|| String::from_utf8(bytes.clone()).ok())
            .flatten();
        Self {
            name,
            bytes: bytes.into(),
            image,
            text,
        }
    }

    /// Its size, for people.
    #[must_use]
    pub fn size_label(&self) -> String {
        let bytes = self.bytes.len();
        match bytes {
            0..1024 => format!("{bytes} B"),
            1024..1_048_576 => format!("{:.1} KiB", bytes as f64 / 1024.0),
            _ => format!("{:.1} MiB", bytes as f64 / 1_048_576.0),
        }
    }
}

/// How a step's input is marked on its snapshot.
#[derive(Debug, Clone, PartialEq)]
pub enum Marker {
    /// A mouse or touch press at this point.
    Pointer(Point),
    /// A chord pressed with this node focused, such as `Enter`.
    Keys {
        /// The focused node, when the trace knows it.
        on: Option<Rect>,
        /// The chord.
        chord: String,
    },
    /// Text typed into this node; empty for a clear.
    Typed {
        /// The node typed into, when the trace knows it.
        on: Option<Rect>,
        /// The text.
        text: String,
    },
}

impl Marker {
    /// The marker's words: the chord, or the text typed.
    #[must_use]
    pub fn label(&self) -> Option<String> {
        match self {
            Marker::Pointer(_) => None,
            Marker::Keys { chord, .. } => Some(format!("Key {chord}")),
            Marker::Typed { text, .. } if text.is_empty() => Some("Cleared".to_owned()),
            Marker::Typed { text, .. } => Some(format!("Typed \"{text}\"")),
        }
    }
}

/// Where the mouse was when step `index` began: the point of the last pointer action before
/// it, as Playwright keeps its cursor between snapshots.
#[must_use]
pub fn pointer_before(steps: &[StepModel], index: usize) -> Option<Point> {
    steps
        .get(..index)?
        .iter()
        .rev()
        .find_map(StepModel::action_point)
}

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

/// Why the trace at `path` did not open, for the trace page: a file that could not be read
/// says so, and one that is not a trace says that, with the reader's own words beneath.
#[must_use]
pub fn open_error(path: &std::path::Path, error: &StudioError) -> String {
    match error {
        StudioError::Io { reason, .. } => {
            format!("Could not read {}\n{reason}", path.display())
        }
        StudioError::Trace(reason) => format!(
            "{} is not a trace this studio can read\n{reason}",
            path.display()
        ),
        other => format!("Could not open {}\n{other}", path.display()),
    }
}

/// An opened trace.
#[derive(Debug, Clone)]
pub struct TraceModel {
    /// What the trace is of.
    pub meta: TraceMeta,
    /// The icedwright version that wrote it.
    pub written_by: String,
    /// Frames dropped to fit the size cap.
    pub frames_dropped: u32,
    /// Every step, in order.
    pub steps: Vec<StepModel>,
    /// Files the test attached.
    pub attachments: Vec<Attachment>,
}

/// A one-line description of a step.
#[must_use]
pub fn step_label(kind: &StepKind) -> String {
    match kind {
        StepKind::Action {
            action,
            locator,
            point,
            ..
        } => match (locator, point) {
            (Some(locator), _) => format!("{action} {}", locator.as_str()),
            (None, Some(point)) => format!("{action} at {},{}", point.x, point.y),
            (None, None) => action.clone(),
        },
        StepKind::Expect {
            subject,
            assertion,
            negated,
        } => {
            let not = if *negated { "not()." } else { "" };
            format!("expect({}).{not}{assertion}", subject.as_str())
        }
        StepKind::Advance { by } => format!("advance {by}"),
        StepKind::Task { name, control } => format!("{control} {name}"),
        StepKind::Window { window, change } => format!("{change} {window}"),
        _ => "step".to_owned(),
    }
}

/// What produced a message, in a few words.
#[must_use]
pub fn origin_label(origin: &TraceOrigin) -> String {
    match origin {
        TraceOrigin::Widget { event } => format!("input event {event}"),
        TraceOrigin::Task(task) => task.to_string(),
        TraceOrigin::Subscription(subscription) => subscription.to_string(),
    }
}

/// What happened to a task, in a few words.
#[must_use]
pub fn task_change_label(change: &TraceTaskChange) -> String {
    match change {
        TraceTaskChange::Spawned {
            by_message: Some(m),
        } => format!("spawned by message {m}"),
        TraceTaskChange::Spawned { by_message: None } => "spawned".to_owned(),
        TraceTaskChange::Held => "held".to_owned(),
        TraceTaskChange::Released => "released".to_owned(),
        TraceTaskChange::Resolved => "resolved".to_owned(),
        TraceTaskChange::Replaced => "replaced".to_owned(),
        TraceTaskChange::Finished => "finished".to_owned(),
        TraceTaskChange::Failed { error } => format!("failed: {error}"),
        TraceTaskChange::Aborted => "aborted".to_owned(),
        _ => "changed".to_owned(),
    }
}

/// Trees and frames by hash, so a blob shared by many steps is parsed once.
#[derive(Default)]
struct Blobs {
    trees: BTreeMap<BlobHash, Arc<SemanticTree>>,
    frames: BTreeMap<BlobHash, FrameImage>,
}

impl Blobs {
    fn tree(
        &mut self,
        reader: &TraceReader,
        blob: &BlobRef<Yaml>,
    ) -> Result<Arc<SemanticTree>, StudioError> {
        if let Some(tree) = self.trees.get(&blob.hash) {
            return Ok(Arc::clone(tree));
        }
        let text = reader.tree(blob)?;
        let tree = Arc::new(
            yaml::read(&text)
                .map_err(|e| StudioError::Trace(format!("a tree does not parse: {e}")))?,
        );
        self.trees.insert(blob.hash, Arc::clone(&tree));
        Ok(tree)
    }

    fn frame(
        &mut self,
        reader: &TraceReader,
        blob: Option<&BlobRef<Png>>,
        scale: f32,
    ) -> Result<Option<FrameImage>, StudioError> {
        let Some(blob) = blob else {
            return Ok(None);
        };
        if let Some(frame) = self.frames.get(&blob.hash) {
            return Ok(Some(frame.clone()));
        }
        let png = reader.frame(blob)?;
        let frame = FrameImage::decode_png(png.as_bytes(), scale)?;
        self.frames.insert(blob.hash, frame.clone());
        Ok(Some(frame))
    }
}

/// Traces written before every step kept a frame after left it out when nothing was redrawn.
/// With no frame dropped, a missing frame is the one before it, so it is carried forward.
fn carry_unchanged_frames(steps: &mut [StepModel]) {
    let mut latest: Option<FrameImage> = None;
    for step in steps {
        if step.frame_before.is_none() {
            step.frame_before.clone_from(&latest);
        }
        if step.frame_after.is_none() {
            step.frame_after.clone_from(&step.frame_before);
        }
        if step.frame_after.is_some() {
            latest.clone_from(&step.frame_after);
        }
    }
}

impl TraceModel {
    /// Reads a trace from its bytes. A trace from a newer icedwright is refused with a
    /// message naming the version that wrote it.
    pub fn load(bytes: Vec<u8>) -> Result<Self, StudioError> {
        let reader = TraceReader::from_bytes(bytes)?;
        Self::from_reader(&reader)
    }

    /// Parses every tree and decodes every frame `reader` holds.
    pub fn from_reader(reader: &TraceReader) -> Result<Self, StudioError> {
        let scale = reader.meta().scale_factor.get();
        let mut blobs = Blobs::default();
        let mut sources: BTreeMap<String, Option<Arc<[String]>>> = BTreeMap::new();
        let mut steps = Vec::with_capacity(reader.steps().len());
        for step in reader.steps() {
            let tree_before = blobs.tree(reader, &step.tree_before)?;
            let tree_after = blobs.tree(reader, &step.tree_after)?;
            let file = step.location.file.clone();
            if !sources.contains_key(&file) {
                let text = reader.source(&file)?;
                sources.insert(file.clone(), text.map(|t| lines_of(&t)));
            }
            let source = sources.get(&file).cloned().flatten().map(|lines| Source {
                lines,
                line: step.location.line,
            });
            let frames = (
                blobs.frame(reader, step.frame_before.as_ref(), scale)?,
                blobs.frame(reader, step.frame_after.as_ref(), scale)?,
            );
            steps.push(StepModel::new(
                step.clone(),
                (tree_before, tree_after),
                frames,
                source,
            ));
        }
        if reader.frames_dropped() == 0 {
            carry_unchanged_frames(&mut steps);
        }
        let attachments = reader
            .attachments()
            .into_iter()
            .map(|name| {
                let bytes = reader.attachment(&name)?.unwrap_or_default();
                Ok(Attachment::new(name, bytes, scale))
            })
            .collect::<Result<_, StudioError>>()?;
        Ok(Self {
            meta: reader.meta().clone(),
            written_by: reader.written_by().to_owned(),
            frames_dropped: reader.frames_dropped(),
            steps,
            attachments,
        })
    }

    /// The first failing step, which studio opens at.
    #[must_use]
    pub fn first_failure(&self) -> Option<usize> {
        self.steps.iter().position(StepModel::failed)
    }

    /// Whether any step failed.
    #[must_use]
    pub fn failed(&self) -> bool {
        self.steps.iter().any(StepModel::failed)
    }

    /// When the last step ended, from boot.
    #[must_use]
    pub fn duration(&self) -> VirtualDuration {
        self.steps
            .last()
            .map_or(VirtualDuration::ZERO, |step| step.step.virtual_end)
    }
}

/// A file's lines, shared by every step that points into it.
#[must_use]
pub fn lines_of(text: &str) -> Arc<[String]> {
    text.lines().map(str::to_owned).collect()
}

#[cfg(test)]
mod tests {
    use icedwright_trace::{CanonicalSelector, SelectorText};

    use super::*;
    use crate::fixture;

    const REPORT: &str = "expect(get_by_role(role::ListItem).name(\"Buy milks\")).to_be_visible() failed\n\
        after 5.000 s of virtual time, 4 attempts\n\n  Expected: visible\n  Received: not attached\n\n\
        \x20 Resolved to nothing:\n    Closest:\n      - window \"Todo\" / scrollview / #todo-list / \
        listitem \"Buy milk\"   similarity 0.94\n\n  Call log:\n";

    #[test]
    fn a_damaged_trace_says_it_is_not_a_trace_and_why() {
        let error = TraceModel::load(b"PK\x03\x04 not really a zip".to_vec());
        let Err(error) = error else {
            panic!("garbage loaded as a trace");
        };
        let path = std::path::Path::new("target/icedwright/traces/x.iwtrace");
        let message = open_error(path, &error);
        let mut lines = message.lines();
        assert_eq!(
            lines.next(),
            Some("target/icedwright/traces/x.iwtrace is not a trace this studio can read")
        );
        assert!(lines.next().is_some_and(|reason| !reason.is_empty()));
        let missing = StudioError::Io {
            path: path.display().to_string(),
            reason: "No such file or directory".to_owned(),
        };
        assert_eq!(
            open_error(path, &missing),
            "Could not read target/icedwright/traces/x.iwtrace\nNo such file or directory"
        );
    }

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
    fn a_written_trace_loads_with_its_trees_diffs_and_frames() -> Result<(), StudioError> {
        let model = TraceModel::load(fixture::trace_bytes()?)?;
        assert_eq!(model.meta.test, "fixture::adds_an_item");
        assert_eq!(model.steps.len(), 3);
        let add = &model.steps[1];
        assert_eq!(add.label, "click role=button[name=\"Add\"]");
        assert_eq!(add.diff.added.len(), 1, "{:?}", add.diff);
        assert!(add.frame_before.is_some() && add.frame_after.is_some());
        assert_eq!(
            add.source.as_ref().and_then(Source::current),
            Some("ui.get_by_role(role::Button).name(\"Add\").click()?;")
        );
        assert_eq!(model.first_failure(), Some(2));
        assert_eq!(
            add.acted_on(),
            Some(Rect::new(
                Point::new(10.0, 40.0),
                icedwright_types::Size::new(60.0, 24.0)
            ))
        );
        Ok(())
    }

    #[test]
    fn an_older_trace_shows_the_unchanged_frame_for_steps_that_drew_nothing()
    -> Result<(), StudioError> {
        let model = TraceModel::load(fixture::trace_bytes()?)?;
        let mut steps = model.steps.clone();
        let expected: Vec<_> = steps.iter().map(|s| s.frame_after.clone()).collect();
        assert!(expected.iter().all(Option::is_some));
        steps[2].frame_after = None;
        steps[1].frame_before = None;
        carry_unchanged_frames(&mut steps);
        assert_eq!(steps[1].frame_before, steps[0].frame_after);
        assert_eq!(steps[2].frame_after, steps[2].frame_before);
        Ok(())
    }

    #[test]
    fn a_newer_format_names_the_version_that_wrote_it() -> Result<(), StudioError> {
        let error = TraceModel::load(fixture::newer_trace_bytes()?).err();
        let text = error.map(|e| e.to_string()).unwrap_or_default();
        assert!(text.contains("is newer than this reader"), "{text}");
        assert!(text.contains("icedwright 9.0.0"), "{text}");
        Ok(())
    }

    struct Selector(&'static str);

    impl CanonicalSelector for Selector {
        fn canonical(&self) -> String {
            self.0.to_owned()
        }
    }

    #[test]
    fn labels_say_what_each_step_did() {
        let action = StepKind::Action {
            action: "click".to_owned(),
            locator: Some(SelectorText::of(&Selector("role=button[name=\"Add\"]"))),
            resolved: None,
            point: None,
            input: None,
        };
        assert_eq!(step_label(&action), "click role=button[name=\"Add\"]");
        let at_point = StepKind::Action {
            action: "click".to_owned(),
            locator: None,
            resolved: None,
            point: Some(Point::new(4.0, 5.5)),
            input: None,
        };
        assert_eq!(step_label(&at_point), "click at 4,5.5");
        let expect = StepKind::Expect {
            subject: SelectorText::of(&Selector("text=\"Saved\"")),
            assertion: "to_be_visible".to_owned(),
            negated: true,
        };
        assert_eq!(
            step_label(&expect),
            "expect(text=\"Saved\").not().to_be_visible"
        );
        let task = StepKind::Task {
            name: "LoadTodos".to_owned(),
            control: "release".to_owned(),
        };
        assert_eq!(step_label(&task), "release LoadTodos");
    }

    #[test]
    fn origins_and_task_changes_read_as_words() {
        assert_eq!(
            origin_label(&TraceOrigin::Widget { event: 2 }),
            "input event 2"
        );
        assert_eq!(
            task_change_label(&TraceTaskChange::Failed {
                error: "offline".to_owned()
            }),
            "failed: offline"
        );
        assert_eq!(
            task_change_label(&TraceTaskChange::Spawned {
                by_message: Some(1)
            }),
            "spawned by message 1"
        );
    }
}
