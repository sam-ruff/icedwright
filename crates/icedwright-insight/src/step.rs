//! One step of a trace, with its trees parsed and its target resolved once, and the words
//! every tool uses for it: its label, its title, its call, its marker and its timing.

use std::sync::Arc;

use icedwright_semantics::{SemanticTree, TreeDiff, diff};
use icedwright_trace::{SourceLocation, Step, StepKind, StepOutcome, TraceOrigin, TraceTaskChange};
use icedwright_types::{Point, Rect, Size, VirtualDuration};

use crate::failure::FailureSummary;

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
    /// Anything newer than this reader.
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

    /// The category's name in lower case, such as `action`.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Category::Action => "action",
            Category::Expect => "expect",
            Category::Advance => "advance",
            Category::Task => "task",
            Category::Window => "window",
            Category::Other => "other",
        }
    }
}

/// Which of a step's two moments: before it ran, or once it settled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Moment {
    /// Before the step ran.
    Before,
    /// Once the step settled.
    After,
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
    /// How many lines either side of the step's line a source view shows.
    pub const CONTEXT: u32 = 6;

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

/// A file's lines, shared by every step that points into it.
#[must_use]
pub fn lines_of(text: &str) -> Arc<[String]> {
    text.lines().map(str::to_owned).collect()
}

/// One step with its trees, ready to show or print.
#[derive(Debug, Clone)]
pub struct StepInfo {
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
    /// The node the step acted on or tested, in frame coordinates.
    pub target: Option<Rect>,
    /// The test's source around the call, when known.
    pub source: Option<Source>,
}

impl AsRef<StepInfo> for StepInfo {
    fn as_ref(&self) -> &StepInfo {
        self
    }
}

impl StepInfo {
    /// A step with its trees, resolving its target once.
    #[must_use]
    pub fn new(
        step: Step,
        trees: (Arc<SemanticTree>, Arc<SemanticTree>),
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

    /// The tree at `moment`.
    #[must_use]
    pub fn tree(&self, moment: Moment) -> &Arc<SemanticTree> {
        match moment {
            Moment::Before => &self.tree_before,
            Moment::After => &self.tree_after,
        }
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
            StepKind::Advance { by } => ("advance".to_owned(), duration(*by)),
            StepKind::Task { name, control } => (control.clone(), name.clone()),
            StepKind::Window { window, change } => (change.clone(), format!("window {window}")),
            _ => (self.label.clone(), String::new()),
        }
    }

    /// The failure message, if it failed.
    #[must_use]
    pub fn failure(&self) -> Option<&str> {
        match &self.step.outcome {
            StepOutcome::Failed { message } | StepOutcome::Panicked { message } => Some(message),
            StepOutcome::Passed => None,
        }
    }

    /// How the step ended, in one word: `passed`, `failed` or `panicked`.
    #[must_use]
    pub fn outcome(&self) -> &'static str {
        match self.step.outcome {
            StepOutcome::Passed => "passed",
            StepOutcome::Failed { .. } => "failed",
            StepOutcome::Panicked { .. } => "panicked",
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
    /// keyboard one. An action this reader does not know counts as one when it recorded a
    /// point.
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

    /// The area to outline on the frame: the target, or a small square around the point an
    /// action used.
    #[must_use]
    pub fn acted_on(&self) -> Option<Rect> {
        self.target.or_else(|| {
            self.action_point()
                .map(|p| Rect::new(Point::new(p.x - 4.0, p.y - 4.0), Size::new(8.0, 8.0)))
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

/// A virtual duration for people: milliseconds under ten seconds, tenths of a second above.
#[must_use]
pub fn duration(value: VirtualDuration) -> String {
    let ms = value.as_millis();
    if ms < 10_000 {
        return format!("{ms} ms");
    }
    format!("{:.1} s", ms as f64 / 1000.0)
}

/// A size in bytes for people, such as `512 B` or `1.5 KiB`.
#[must_use]
pub fn size_label(bytes: usize) -> String {
    match bytes {
        0..1024 => format!("{bytes} B"),
        1024..1_048_576 => format!("{:.1} KiB", bytes as f64 / 1024.0),
        _ => format!("{:.1} MiB", bytes as f64 / 1_048_576.0),
    }
}

/// A tree diff's counts, such as `1 added, 0 changed, 2 removed`.
#[must_use]
pub fn diff_summary(diff: &TreeDiff) -> String {
    format!(
        "{} added, {} changed, {} removed",
        diff.added.len(),
        diff.changed.len(),
        diff.removed.len()
    )
}

/// Traces written before every step kept a frame after left it out when nothing was redrawn.
/// With no frame dropped, a missing frame is the one before it, so each pair of frames before
/// and after, in step order, takes the latest frame for whichever it lacks.
pub fn carry_unchanged_frames<'a, T: Clone + 'a>(
    frames: impl IntoIterator<Item = (&'a mut Option<T>, &'a mut Option<T>)>,
) {
    let mut latest: Option<T> = None;
    for (before, after) in frames {
        if before.is_none() {
            before.clone_from(&latest);
        }
        if after.is_none() {
            after.clone_from(before);
        }
        if after.is_some() {
            latest.clone_from(after);
        }
    }
}

#[cfg(test)]
mod tests {
    use icedwright_trace::{CanonicalSelector, SelectorText};

    use super::*;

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
        assert_eq!(Category::of(&task).name(), "task");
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

    #[test]
    fn durations_and_sizes_read_for_people() {
        assert_eq!(duration(VirtualDuration::from_millis(16)), "16 ms");
        assert_eq!(duration(VirtualDuration::from_secs(12)), "12.0 s");
        assert_eq!(size_label(512), "512 B");
        assert_eq!(size_label(1536), "1.5 KiB");
        assert_eq!(size_label(3 * 1_048_576), "3.0 MiB");
    }

    #[test]
    fn a_missing_frame_is_the_one_before_it() {
        let mut frames = vec![(Some(1), Some(2)), (None, Some(3)), (Some(3), None)];
        carry_unchanged_frames(frames.iter_mut().map(|(b, a)| (b, a)));
        assert_eq!(
            frames,
            [(Some(1), Some(2)), (Some(2), Some(3)), (Some(3), Some(3))]
        );
    }

    #[test]
    fn source_lines_come_with_their_numbers() {
        let source = Source {
            lines: lines_of("one\n  two\nthree\n"),
            line: 2,
        };
        assert_eq!(source.current(), Some("two"));
        assert_eq!(source.around(5, 0), vec![(1, "one"), (2, "  two")]);
        assert_eq!(source.around(0, 9).len(), 2);
    }
}
