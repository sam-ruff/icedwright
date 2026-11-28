//! A trace as studio shows it: every tree parsed and every frame decoded once, when the file
//! is opened, so scrubbing only picks what to draw.

use std::collections::BTreeMap;
use std::sync::Arc;

use icedwright_semantics::{SemanticTree, TreeDiff, diff, yaml};
use icedwright_trace::{
    BlobHash, BlobRef, Png, Step, StepKind, TraceMeta, TraceOrigin, TraceReader, TraceTaskChange,
    Yaml,
};
use icedwright_types::{Point, Rect};

use crate::error::StudioError;
use crate::frame::FrameImage;

/// One step, ready to show.
#[derive(Debug, Clone)]
pub struct StepModel {
    /// The step as stored.
    pub step: Step,
    /// What the step did, in one line.
    pub label: String,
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
    /// The test line that made the call, when the trace carries the source.
    pub source_line: Option<String>,
}

impl StepModel {
    /// Whether the step failed or panicked.
    #[must_use]
    pub fn failed(&self) -> bool {
        self.step.outcome.is_failure()
    }

    /// The area to outline on the frame: the acted-on node's bounds before the step when the
    /// tree has them, or a small square around the point acted on.
    #[must_use]
    pub fn acted_on(&self) -> Option<Rect> {
        let StepKind::Action { locator, point, .. } = &self.step.kind else {
            return None;
        };
        let from_locator = locator.as_ref().and_then(|selector| {
            let parsed: icedwright_locator::Locator = selector.as_str().parse().ok()?;
            let id = icedwright_locator::resolve(&self.tree_before, &parsed).ok()?;
            let bounds = self.tree_before.get(id)?.bounds;
            (bounds.width > 0.0 && bounds.height > 0.0).then_some(bounds)
        });
        from_locator.or_else(|| {
            point.map(|p| {
                Rect::new(
                    Point::new(p.x - 4.0, p.y - 4.0),
                    icedwright_types::Size::new(8.0, 8.0),
                )
            })
        })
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
        let mut sources: BTreeMap<String, Option<Vec<String>>> = BTreeMap::new();
        let mut steps = Vec::with_capacity(reader.steps().len());
        for step in reader.steps() {
            let tree_before = blobs.tree(reader, &step.tree_before)?;
            let tree_after = blobs.tree(reader, &step.tree_after)?;
            let file = step.location.file.clone();
            if !sources.contains_key(&file) {
                let text = reader.source(&file)?;
                sources.insert(
                    file.clone(),
                    text.map(|t| t.lines().map(str::to_owned).collect()),
                );
            }
            let source_line = sources
                .get(&file)
                .and_then(Option::as_ref)
                .and_then(|lines| {
                    let index = usize::try_from(step.location.line).ok()?.checked_sub(1)?;
                    lines.get(index).map(|line| line.trim().to_owned())
                });
            steps.push(StepModel {
                label: step_label(&step.kind),
                diff: diff(&tree_before, &tree_after),
                frame_before: blobs.frame(reader, step.frame_before.as_ref(), scale)?,
                frame_after: blobs.frame(reader, step.frame_after.as_ref(), scale)?,
                tree_before,
                tree_after,
                source_line,
                step: step.clone(),
            });
        }
        if reader.frames_dropped() == 0 {
            carry_unchanged_frames(&mut steps);
        }
        Ok(Self {
            meta: reader.meta().clone(),
            written_by: reader.written_by().to_owned(),
            frames_dropped: reader.frames_dropped(),
            steps,
        })
    }

    /// The first failing step, which studio opens at.
    #[must_use]
    pub fn first_failure(&self) -> Option<usize> {
        self.steps.iter().position(StepModel::failed)
    }
}

#[cfg(test)]
mod tests {
    use icedwright_trace::{CanonicalSelector, SelectorText};

    use super::*;
    use crate::fixture;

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
            add.source_line.as_deref(),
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
        };
        assert_eq!(step_label(&action), "click role=button[name=\"Add\"]");
        let at_point = StepKind::Action {
            action: "click".to_owned(),
            locator: None,
            resolved: None,
            point: Some(Point::new(4.0, 5.5)),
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
