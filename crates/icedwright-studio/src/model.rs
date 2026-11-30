//! A trace as studio shows it: every tree parsed, every frame decoded and every step's target
//! resolved once, when the file is opened or a headed step arrives, so scrubbing only picks
//! what to draw. What a step says is `icedwright_insight`'s, shared with `cargo icedwright`;
//! studio adds the decoded frames.

use std::collections::BTreeMap;
use std::ops::{Deref, DerefMut};
use std::sync::Arc;

use icedwright_insight::InsightError;
use icedwright_semantics::SemanticTree;
use icedwright_trace::{BlobHash, BlobRef, Png, Step, TraceMeta, TraceReader};
use icedwright_types::{Point, VirtualDuration};

pub use icedwright_insight::failure::FailureSummary;
pub use icedwright_insight::step::{
    Category, Marker, Source, StepInfo, lines_of, origin_label, step_label, task_change_label,
};
use icedwright_insight::trace::TraceInfo;

use crate::error::StudioError;
use crate::frame::FrameImage;

/// One step, ready to show: what it says, and its frames decoded.
#[derive(Clone)]
pub struct StepModel {
    /// What the step says, which every field and method of [`StepInfo`] reads through.
    pub info: StepInfo,
    /// The frame before the step, unless it was not kept.
    pub frame_before: Option<FrameImage>,
    /// The frame after the step, unless it was not kept.
    pub frame_after: Option<FrameImage>,
}

// The debug text is a summary: a step's trees run to thousands of nodes, and a test harness
// records the debug text of every message it applies.
impl std::fmt::Debug for StepModel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StepModel")
            .field("label", &self.info.label)
            .field("frame_before", &self.frame_before)
            .field("frame_after", &self.frame_after)
            .finish_non_exhaustive()
    }
}

impl Deref for StepModel {
    type Target = StepInfo;

    fn deref(&self) -> &StepInfo {
        &self.info
    }
}

impl DerefMut for StepModel {
    fn deref_mut(&mut self) -> &mut StepInfo {
        &mut self.info
    }
}

impl AsRef<StepInfo> for StepModel {
    fn as_ref(&self) -> &StepInfo {
        &self.info
    }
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
        Self {
            info: StepInfo::new(step, trees, source),
            frame_before: frames.0,
            frame_after: frames.1,
        }
    }

    /// Whether the frame after the step differs from the frame before it; `None` when
    /// either is missing.
    #[must_use]
    pub fn visual_change(&self) -> Option<bool> {
        let before = self.frame_before.as_ref()?;
        let after = self.frame_after.as_ref()?;
        // One decoded frame shared by both is unchanged without comparing its pixels.
        if before.handle.id() == after.handle.id() {
            return Some(false);
        }
        Some(before.pixels != after.pixels || before.rgba() != after.rgba())
    }
}

/// A file the test attached to its trace.
#[derive(Clone)]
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

impl std::fmt::Debug for Attachment {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Attachment")
            .field("name", &self.name)
            .field("bytes", &self.bytes.len())
            .field("image", &self.image)
            .finish_non_exhaustive()
    }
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
        icedwright_insight::step::size_label(self.bytes.len())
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
        .find_map(|step| step.action_point())
}

/// Why the trace at `path` did not open, for the trace page: a file that could not be read
/// says so, and one that is not a trace says that, with the reader's own words beneath.
#[must_use]
pub fn open_error(path: &std::path::Path, error: &StudioError) -> String {
    let shared = match error {
        StudioError::Io { path, reason } => InsightError::Io {
            path: path.clone(),
            reason: reason.clone(),
        },
        StudioError::Trace(reason) => InsightError::Trace(reason.clone()),
        other => InsightError::Runner(other.to_string()),
    };
    icedwright_insight::failure::open_error(path, &shared)
}

/// An opened trace.
#[derive(Clone)]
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

impl std::fmt::Debug for TraceModel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TraceModel")
            .field("test", &self.meta.test)
            .field("written_by", &self.written_by)
            .field("frames_dropped", &self.frames_dropped)
            .field("steps", &self.steps.len())
            .field("attachments", &self.attachments)
            .finish_non_exhaustive()
    }
}

/// Frames by hash, so a frame shared by many steps is decoded once.
struct Frames(BTreeMap<BlobHash, FrameImage>);

impl Frames {
    /// Reads each distinct frame `blobs` name once and decodes them all, spread over the
    /// machine's cores.
    fn read<'a>(
        reader: &TraceReader,
        blobs: impl IntoIterator<Item = &'a BlobRef<Png>>,
        scale: f32,
    ) -> Result<Self, StudioError> {
        let mut pngs: BTreeMap<BlobHash, Png> = BTreeMap::new();
        for blob in blobs {
            if let std::collections::btree_map::Entry::Vacant(slot) = pngs.entry(blob.hash) {
                slot.insert(reader.frame(blob)?);
            }
        }
        let (hashes, pngs): (Vec<BlobHash>, Vec<Png>) = pngs.into_iter().unzip();
        let frames = decode_all(&pngs, scale)?;
        Ok(Self(hashes.into_iter().zip(frames).collect()))
    }

    fn get(&self, blob: Option<&BlobRef<Png>>) -> Option<FrameImage> {
        blob.and_then(|blob| self.0.get(&blob.hash)).cloned()
    }
}

/// Decodes `pngs` in order, on as many threads as the machine has cores.
fn decode_all(pngs: &[Png], scale: f32) -> Result<Vec<FrameImage>, StudioError> {
    let threads = std::thread::available_parallelism().map_or(1, std::num::NonZeroUsize::get);
    let chunk = pngs.len().div_ceil(threads).max(1);
    let decode = |pngs: &[Png]| {
        pngs.iter()
            .map(|png| FrameImage::decode_png(png.as_bytes(), scale))
            .collect::<Result<Vec<_>, StudioError>>()
    };
    if pngs.len() <= chunk {
        return decode(pngs);
    }
    std::thread::scope(|scope| {
        let workers: Vec<_> = pngs
            .chunks(chunk)
            .map(|part| scope.spawn(move || decode(part)))
            .collect();
        let mut frames = Vec::with_capacity(pngs.len());
        for worker in workers {
            let part = worker
                .join()
                .map_err(|_| StudioError::Trace("decoding a frame panicked".to_owned()))??;
            frames.extend(part);
        }
        Ok(frames)
    })
}

/// Traces written before every step kept a frame after left it out when nothing was redrawn.
/// With no frame dropped, a missing frame is the one before it, so it is carried forward.
fn carry_unchanged_frames(steps: &mut [StepModel]) {
    icedwright_insight::step::carry_unchanged_frames(
        steps
            .iter_mut()
            .map(|step| (&mut step.frame_before, &mut step.frame_after)),
    );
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
        let info = TraceInfo::from_reader(reader)?;
        let blobs = info
            .steps
            .iter()
            .flat_map(|info| [&info.step.frame_before, &info.step.frame_after])
            .flatten();
        let frames = Frames::read(reader, blobs, scale)?;
        let mut steps: Vec<StepModel> = info
            .steps
            .into_iter()
            .map(|info| StepModel {
                frame_before: frames.get(info.step.frame_before.as_ref()),
                frame_after: frames.get(info.step.frame_after.as_ref()),
                info,
            })
            .collect();
        if info.frames_dropped == 0 {
            carry_unchanged_frames(&mut steps);
        }
        let attachments = info
            .attachments
            .into_iter()
            .map(|(name, bytes)| Attachment::new(name, bytes, scale))
            .collect();
        Ok(Self {
            meta: info.meta,
            written_by: info.written_by,
            frames_dropped: info.frames_dropped,
            steps,
            attachments,
        })
    }

    /// The first failing step, which studio opens at.
    #[must_use]
    pub fn first_failure(&self) -> Option<usize> {
        icedwright_insight::trace::first_failure(&self.steps)
    }

    /// Whether any step failed.
    #[must_use]
    pub fn failed(&self) -> bool {
        self.first_failure().is_some()
    }

    /// When the last step ended, from boot.
    #[must_use]
    pub fn duration(&self) -> VirtualDuration {
        icedwright_insight::trace::duration(&self.steps)
    }
}

#[cfg(test)]
mod tests {
    use icedwright_trace::{
        CanonicalSelector, SelectorText, StepKind, TraceOrigin, TraceTaskChange,
    };
    use icedwright_types::Rect;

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
    fn frames_decoded_across_threads_keep_their_order() -> Result<(), StudioError> {
        let reader = TraceReader::from_bytes(fixture::trace_bytes()?)?;
        let distinct: Vec<Png> = reader
            .steps()
            .iter()
            .flat_map(|step| [&step.frame_before, &step.frame_after])
            .flatten()
            .map(|blob| reader.frame(blob))
            .collect::<Result<_, _>>()?;
        assert!(distinct.len() > 1);
        let pngs: Vec<Png> = distinct.iter().cycle().take(97).cloned().collect();
        let decoded = decode_all(&pngs, 1.0)?;
        assert_eq!(decoded.len(), pngs.len());
        for (png, frame) in pngs.iter().zip(&decoded) {
            let alone = FrameImage::decode_png(png.as_bytes(), 1.0)?;
            assert_eq!(frame.rgba(), alone.rgba());
        }
        assert!(decode_all(&[], 1.0)?.is_empty());
        Ok(())
    }

    #[test]
    fn a_visual_change_is_read_from_the_pixels_or_the_shared_frame() -> Result<(), StudioError> {
        let mut step = TraceModel::load(fixture::trace_bytes()?)?.steps.remove(0);
        let grey = FrameImage::from_rgba(2, 1, vec![9; 8], 1.0);
        step.frame_before = Some(grey.clone());
        step.frame_after = Some(grey.clone());
        assert_eq!(step.visual_change(), Some(false), "one frame shared");
        step.frame_after = Some(FrameImage::from_rgba(2, 1, vec![9; 8], 1.0));
        assert_eq!(
            step.visual_change(),
            Some(false),
            "two decodes, same pixels"
        );
        step.frame_after = Some(FrameImage::from_rgba(2, 1, vec![7; 8], 1.0));
        assert_eq!(step.visual_change(), Some(true));
        step.frame_after = None;
        assert_eq!(step.visual_change(), None);
        Ok(())
    }

    #[test]
    fn each_distinct_frame_is_decoded_once_and_shared() -> Result<(), StudioError> {
        let model = TraceModel::load(fixture::trace_bytes()?)?;
        let pairs = model.steps.windows(2);
        for pair in pairs {
            let (Some(after), Some(next_before)) = (&pair[0].frame_after, &pair[1].frame_before)
            else {
                continue;
            };
            if after.rgba() == next_before.rgba() {
                assert_eq!(
                    after.handle.id(),
                    next_before.handle.id(),
                    "one decode, shared"
                );
            }
        }
        Ok(())
    }

    #[test]
    fn a_loaded_traces_debug_text_is_a_summary_whatever_its_size() -> Result<(), StudioError> {
        let model = TraceModel::load(fixture::trace_bytes()?)?;
        let one = format!("{model:?}");
        assert!(one.contains("steps: 3"), "{one}");
        let mut bigger = model.clone();
        bigger.steps = model.steps.iter().cycle().take(300).cloned().collect();
        assert_eq!(
            format!("{bigger:?}").len(),
            one.len() + 2,
            "only the step count grows"
        );
        let step = format!("{:?}", model.steps[1]);
        assert!(step.len() < 300, "{step}");
        Ok(())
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
