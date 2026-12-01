//! A whole trace: every tree parsed and every step's target resolved once, when the file is
//! read. Frames stay as the PNG blobs the trace holds, for each tool to decode as it needs.

use std::collections::BTreeMap;
use std::sync::Arc;

use icedwright_semantics::{SemanticTree, yaml};
use icedwright_trace::{BlobHash, BlobRef, Png, TraceMeta, TraceReader, Yaml};
use icedwright_types::VirtualDuration;

use crate::error::InsightError;
use crate::failure::FailureSummary;
use crate::parallel;
use crate::step::{Source, StepInfo, carry_unchanged_frames, lines_of};

/// A step's frames before and after, when the trace kept them.
pub type StepFrames = (Option<BlobRef<Png>>, Option<BlobRef<Png>>);

/// An opened trace, without its frames decoded.
#[derive(Debug, Clone)]
pub struct TraceInfo {
    /// What the trace is of.
    pub meta: TraceMeta,
    /// The icedwright version that wrote it.
    pub written_by: String,
    /// Frames dropped to fit the size cap.
    pub frames_dropped: u32,
    /// Every step, in order.
    pub steps: Vec<StepInfo>,
    /// Files the test attached, by name, with their bytes.
    pub attachments: Vec<(String, Vec<u8>)>,
}

/// Trees by hash, so a tree shared by many steps is parsed once.
struct Trees(BTreeMap<BlobHash, Arc<SemanticTree>>);

impl Trees {
    /// Reads each distinct tree `reader`'s steps name once and parses them all, spread over
    /// the machine's cores.
    fn read(reader: &TraceReader) -> Result<Self, InsightError> {
        let mut texts: BTreeMap<BlobHash, String> = BTreeMap::new();
        for step in reader.steps() {
            for blob in [&step.tree_before, &step.tree_after] {
                if let std::collections::btree_map::Entry::Vacant(slot) = texts.entry(blob.hash) {
                    slot.insert(reader.tree(blob)?);
                }
            }
        }
        let (hashes, texts): (Vec<BlobHash>, Vec<String>) = texts.into_iter().unzip();
        let trees = parallel::map(
            &texts,
            |text| {
                yaml::read(text)
                    .map(Arc::new)
                    .map_err(|e| InsightError::Trace(format!("a tree does not parse: {e}")))
            },
            || InsightError::Trace("parsing a tree panicked".to_owned()),
        )?;
        Ok(Self(hashes.into_iter().zip(trees).collect()))
    }

    fn get(&self, blob: &BlobRef<Yaml>) -> Result<Arc<SemanticTree>, InsightError> {
        self.0
            .get(&blob.hash)
            .cloned()
            .ok_or_else(|| InsightError::Trace(format!("no tree {}", blob.member())))
    }
}

impl TraceInfo {
    /// Reads a trace from its bytes. A trace from a newer icedwright is refused with a
    /// message naming the version that wrote it.
    pub fn load(bytes: Vec<u8>) -> Result<Self, InsightError> {
        let reader = TraceReader::from_bytes(bytes)?;
        Self::from_reader(&reader)
    }

    /// Parses every tree `reader` holds and finds each step's source.
    pub fn from_reader(reader: &TraceReader) -> Result<Self, InsightError> {
        let trees = Trees::read(reader)?;
        let mut sources: BTreeMap<String, Option<Arc<[String]>>> = BTreeMap::new();
        let mut parts = Vec::with_capacity(reader.steps().len());
        for step in reader.steps() {
            let tree_before = trees.get(&step.tree_before)?;
            let tree_after = trees.get(&step.tree_after)?;
            let file = step.location.file.clone();
            if !sources.contains_key(&file) {
                let text = reader.source(&file)?;
                sources.insert(file.clone(), text.map(|t| lines_of(&t)));
            }
            let source = sources.get(&file).cloned().flatten().map(|lines| Source {
                lines,
                line: step.location.line,
            });
            parts.push((step, (tree_before, tree_after), source));
        }
        // Each step diffs its two trees and resolves its target, which outweighs the parsing.
        let steps = parallel::map(
            &parts,
            |(step, trees, source)| {
                Ok(StepInfo::new(
                    (*step).clone(),
                    trees.clone(),
                    source.clone(),
                ))
            },
            || InsightError::Trace("reading a step panicked".to_owned()),
        )?;
        let attachments = reader
            .attachments()
            .into_iter()
            .map(|name| {
                let bytes = reader.attachment(&name)?.unwrap_or_default();
                Ok((name, bytes))
            })
            .collect::<Result<_, InsightError>>()?;
        Ok(Self {
            meta: reader.meta().clone(),
            written_by: reader.written_by().to_owned(),
            frames_dropped: reader.frames_dropped(),
            steps,
            attachments,
        })
    }

    /// The first failing step, which a viewer opens at.
    #[must_use]
    pub fn first_failure(&self) -> Option<usize> {
        first_failure(&self.steps)
    }

    /// Whether any step failed.
    #[must_use]
    pub fn failed(&self) -> bool {
        self.first_failure().is_some()
    }

    /// When the last step ended, from boot.
    #[must_use]
    pub fn duration(&self) -> VirtualDuration {
        duration(&self.steps)
    }

    /// What went wrong: the first failing step's report, or the test's own failure message
    /// when no step failed.
    #[must_use]
    pub fn failure(&self) -> Option<FailureSummary> {
        let report = self
            .first_failure()
            .and_then(|index| self.steps.get(index))
            .and_then(StepInfo::failure)
            .or(self.meta.failure.as_deref())?;
        Some(FailureSummary::parse(report))
    }

    /// Each step's frames before and after, as the trace holds them. With no frame dropped,
    /// a step that kept no frame shows the one before it.
    #[must_use]
    pub fn frames(&self) -> Vec<StepFrames> {
        let mut frames: Vec<StepFrames> = self
            .steps
            .iter()
            .map(|s| (s.step.frame_before, s.step.frame_after))
            .collect();
        if self.frames_dropped == 0 {
            carry_unchanged_frames(frames.iter_mut().map(|(before, after)| (before, after)));
        }
        frames
    }
}

/// The index of the first failing step among `steps`.
#[must_use]
pub fn first_failure(steps: &[impl AsRef<StepInfo>]) -> Option<usize> {
    steps.iter().position(|step| step.as_ref().failed())
}

/// When the last of `steps` ended, from boot.
#[must_use]
pub fn duration(steps: &[impl AsRef<StepInfo>]) -> VirtualDuration {
    steps
        .last()
        .map_or(VirtualDuration::ZERO, |step| step.as_ref().step.virtual_end)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture;
    use crate::step::Moment;

    #[test]
    fn a_written_trace_loads_with_its_trees_targets_and_sources() -> Result<(), InsightError> {
        let trace = TraceInfo::load(fixture::trace_bytes()?)?;
        assert_eq!(trace.meta.test, "fixture::adds_an_item");
        assert_eq!(trace.steps.len(), 3);
        let add = &trace.steps[1];
        assert_eq!(add.label, "click role=button[name=\"Add\"]");
        assert_eq!(add.diff.added.len(), 1, "{:?}", add.diff);
        assert_eq!(
            add.source.as_ref().and_then(Source::current),
            Some("ui.get_by_role(role::Button).name(\"Add\").click()?;")
        );
        assert_eq!(
            add.tree(Moment::After).iter().count(),
            add.tree(Moment::Before).iter().count() + 1
        );
        assert_eq!(trace.first_failure(), Some(2));
        assert!(trace.failed());
        assert_eq!(trace.duration(), VirtualDuration::from_secs(5));
        assert_eq!(
            trace.failure().map(|f| f.headline),
            Some("expect timed out".to_owned())
        );
        Ok(())
    }

    #[test]
    fn every_step_has_its_frames() -> Result<(), InsightError> {
        let trace = TraceInfo::load(fixture::trace_bytes()?)?;
        let frames = trace.frames();
        assert_eq!(frames.len(), 3);
        assert!(frames.iter().all(|(b, a)| b.is_some() && a.is_some()));
        Ok(())
    }

    #[test]
    fn a_newer_format_names_the_version_that_wrote_it() -> Result<(), InsightError> {
        let error = TraceInfo::load(fixture::newer_trace_bytes()?).err();
        let text = error.map(|e| e.to_string()).unwrap_or_default();
        assert!(text.contains("is newer than this reader"), "{text}");
        assert!(text.contains("icedwright 9.0.0"), "{text}");
        Ok(())
    }
}
