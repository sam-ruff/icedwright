//! What studio writes out: a step list as Markdown, a snapshot as PNG, and where each goes.
//! Everything here is pure; [`Exports`](crate::Exports) does the writing.

use std::path::{Path, PathBuf};

use icedwright_types::units::Physical;
use icedwright_types::{Frame, ScaleFactor, Size};

pub use icedwright_insight::step::duration;

use crate::error::StudioError;
use crate::frame::FrameImage;
use crate::model::StepModel;

/// `n` and the noun for it: "1 step", "2 steps", "3 matches". `noun` is the singular, and
/// takes a regular English plural.
#[must_use]
pub fn count(n: usize, noun: &str) -> String {
    if n == 1 {
        return format!("1 {noun}");
    }
    let es = ["ch", "sh", "s", "x"].iter().any(|end| noun.ends_with(end));
    format!("{n} {noun}{}", if es { "es" } else { "s" })
}

/// A headed run as studio received it, to write as a trace file.
#[derive(Debug, Clone)]
pub struct HeadedRun {
    /// The test's path.
    pub test: String,
    /// Its failure, if it failed.
    pub failure: Option<String>,
    /// What the app showed at boot.
    pub boot_frame: Option<FrameImage>,
    /// The tree at boot.
    pub boot_tree: std::sync::Arc<icedwright_semantics::SemanticTree>,
    /// Every step, with its frames and trees.
    pub steps: Vec<StepModel>,
}

/// A tree as a trace stores it: every window's YAML with bounds and ids.
fn tree_yaml(tree: &icedwright_semantics::SemanticTree) -> String {
    let options = icedwright_semantics::yaml::YamlOptions {
        include_bounds: true,
        include_ids: true,
        ..icedwright_semantics::yaml::YamlOptions::default()
    };
    tree.roots()
        .iter()
        .map(|root| icedwright_semantics::yaml::write(tree, *root, &options))
        .collect::<Vec<_>>()
        .join("\n")
}

fn png_of(frame: Option<&FrameImage>) -> Result<Option<icedwright_trace::Png>, StudioError> {
    frame
        .map(|frame| Ok(icedwright_trace::Png::from_bytes(png(frame)?)?))
        .transpose()
}

/// `run` as a trace file, which the trace viewer and `cargo icedwright trace open` read like
/// any other: its steps, their messages, tasks and call logs, each step's tree and frame, and
/// the source each step names.
pub fn headed_trace(run: &HeadedRun) -> Result<Vec<u8>, StudioError> {
    use icedwright_trace::{RealSpan, TraceConfig, TraceMeta, TraceStart, TraceWriter};
    let scale = run
        .boot_frame
        .iter()
        .chain(run.steps.iter().filter_map(|s| s.frame_after.as_ref()))
        .find_map(|frame| icedwright_types::ScaleFactor::try_from(frame.scale).ok())
        .unwrap_or_default();
    let meta = TraceMeta {
        test: run.test.clone(),
        failure: run.failure.clone(),
        scale_factor: scale,
        ..TraceMeta::default()
    };
    let start = TraceStart {
        boot: None,
        tree: tree_yaml(&run.boot_tree),
        frame: png_of(run.boot_frame.as_ref())?,
    };
    let mut writer = TraceWriter::new(meta, &TraceConfig::new(), start);
    let mut sources = std::collections::BTreeMap::new();
    for model in &run.steps {
        let step = &model.step;
        if let Some(source) = &model.source {
            sources
                .entry(step.location.file.clone())
                .or_insert_with(|| source.lines.join("\n"));
        }
        let mut builder =
            writer.begin_step(step.kind.clone(), step.location.clone(), step.virtual_start);
        for message in &step.messages {
            builder.message(message.clone());
        }
        for task in &step.tasks {
            builder.task(task.clone());
        }
        for attempt in &step.attempts {
            builder.attempt(attempt.clone());
        }
        for line in &step.log {
            builder.log(line.clone());
        }
        builder.tree(tree_yaml(&model.tree_after));
        if let Some(png) = png_of(model.frame_after.as_ref())? {
            builder.frame(png);
        }
        let real = RealSpan {
            start: std::time::Duration::ZERO,
            end: std::time::Duration::ZERO,
        };
        let _ = builder.end(step.outcome.clone(), step.virtual_end, real);
    }
    for (file, text) in sources {
        writer.add_source(&file, text)?;
    }
    let mut bytes = Vec::new();
    writer.write(&mut bytes)?;
    Ok(bytes)
}

/// The steps as a Markdown table, for a bug report or a review.
#[must_use]
pub fn step_list(test: &str, steps: &[StepModel]) -> String {
    let mut out = format!(
        "# {test}\n\n| Step | Call | At | Took | Result | Source |\n|---|---|---|---|---|---|\n"
    );
    for (index, step) in steps.iter().enumerate() {
        let location = step.location();
        let result = match step.failure() {
            Some(message) => format!(
                "failed: {}",
                message
                    .lines()
                    .next()
                    .unwrap_or_default()
                    .replace('|', "\\|")
            ),
            None => "passed".to_owned(),
        };
        out.push_str(&format!(
            "| {} | `{}` | {} | {} | {result} | {}:{} |\n",
            index + 1,
            step.label.replace('|', "\\|").replace('`', "'"),
            duration(step.step.virtual_start),
            duration(step.duration()),
            location.file,
            location.line,
        ));
    }
    out
}

/// A test path as a file name: every character outside letters, digits, `-` and `_` becomes
/// `_`, so `todo::adds` and `todo/adds` both stay inside one directory.
#[must_use]
pub fn file_stem(test: &str) -> String {
    let stem: String = test
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if stem.is_empty() {
        "test".to_owned()
    } else {
        stem
    }
}

/// Where a trace's exports go: a directory beside it named after it.
#[must_use]
pub fn beside_trace(trace: &Path) -> PathBuf {
    let stem = trace
        .file_stem()
        .map_or_else(|| "trace".to_owned(), |s| s.to_string_lossy().into_owned());
    trace.with_file_name(format!("{stem}.exports"))
}

/// Where a headed test's exports go, under `root`.
#[must_use]
pub fn for_headed(root: &Path, test: &str) -> PathBuf {
    root.join("headed").join(file_stem(test))
}

/// The file name of step `index`'s snapshot of `what`, numbered from one.
#[must_use]
pub fn snapshot_name(index: usize, what: &str) -> String {
    format!("step-{:03}-{}.png", index + 1, what.to_lowercase())
}

/// A shown frame as PNG bytes, encoded the way traces encode frames.
pub fn png(frame: &FrameImage) -> Result<Vec<u8>, StudioError> {
    let rgba = frame
        .rgba()
        .ok_or_else(|| StudioError::Trace("the frame has no pixels to save".to_owned()))?;
    let scale = ScaleFactor::new(frame.scale).unwrap_or(ScaleFactor::ONE);
    let frame = Frame::new(
        rgba.to_vec(),
        Physical::new(Size::new(frame.pixels.0, frame.pixels.1)),
        scale,
    )
    .map_err(|e| StudioError::Trace(e.to_string()))?;
    let png = icedwright_trace::Png::encode(&frame)?;
    Ok(png.as_bytes().to_vec())
}

#[cfg(test)]
mod tests {
    use icedwright_types::VirtualDuration;

    use super::*;
    use crate::fixture;
    use crate::model::TraceModel;

    #[test]
    fn a_headed_run_saved_as_a_trace_keeps_the_scale_of_its_frames() -> Result<(), StudioError> {
        let mut model = TraceModel::load(fixture::trace_bytes()?)?;
        for step in &mut model.steps {
            for frame in [&mut step.frame_before, &mut step.frame_after]
                .into_iter()
                .flatten()
            {
                frame.scale = 2.0;
            }
        }
        let first = model
            .steps
            .first()
            .ok_or(StudioError::NotBuilt("fixture has steps"))?;
        let run = HeadedRun {
            test: "ui::adds".to_owned(),
            failure: None,
            boot_frame: first.frame_before.clone(),
            boot_tree: std::sync::Arc::clone(&first.tree_before),
            steps: model.steps.clone(),
        };
        let saved = TraceModel::load(headed_trace(&run)?)?;
        assert_eq!(saved.meta.scale_factor.get(), 2.0);
        let scale = saved
            .steps
            .first()
            .and_then(|s| s.frame_after.as_ref())
            .map(|f| f.scale);
        assert_eq!(scale, Some(2.0));
        Ok(())
    }

    #[test]
    fn a_headed_run_saved_as_a_trace_opens_with_the_same_steps_and_frames()
    -> Result<(), StudioError> {
        let model = TraceModel::load(fixture::trace_bytes()?)?;
        let run = HeadedRun {
            test: "ui::adds".to_owned(),
            failure: Some("boom".to_owned()),
            boot_frame: model.steps.first().and_then(|s| s.frame_before.clone()),
            boot_tree: std::sync::Arc::clone(
                &model
                    .steps
                    .first()
                    .ok_or(StudioError::NotBuilt("fixture has steps"))?
                    .tree_before,
            ),
            steps: model.steps.clone(),
        };
        let saved = TraceModel::load(headed_trace(&run)?)?;
        assert_eq!(saved.meta.test, "ui::adds");
        assert_eq!(saved.meta.failure.as_deref(), Some("boom"));
        assert_eq!(saved.steps.len(), model.steps.len());
        for (a, b) in saved.steps.iter().zip(&model.steps) {
            assert_eq!(a.label, b.label);
            assert_eq!(a.step.outcome, b.step.outcome);
            assert_eq!(
                a.frame_after
                    .as_ref()
                    .and_then(|f| f.rgba().map(<[u8]>::to_vec)),
                b.frame_after
                    .as_ref()
                    .and_then(|f| f.rgba().map(<[u8]>::to_vec)),
                "step {} keeps its own frame",
                a.label
            );
        }
        Ok(())
    }

    #[test]
    fn counts_agree_with_their_number() {
        assert_eq!(count(0, "message"), "0 messages");
        assert_eq!(count(1, "message"), "1 message");
        assert_eq!(count(3, "step"), "3 steps");
        assert_eq!(count(2, "match"), "2 matches");
        assert_eq!(count(0, "match"), "0 matches");
    }

    #[test]
    fn durations_read_as_people_say_them() {
        assert_eq!(duration(VirtualDuration::from_millis(16)), "16 ms");
        assert_eq!(duration(VirtualDuration::from_millis(12_340)), "12.3 s");
    }

    #[test]
    fn the_step_list_has_a_row_per_step_with_its_outcome() -> Result<(), StudioError> {
        let model = TraceModel::load(fixture::trace_bytes()?)?;
        let list = step_list(&model.meta.test, &model.steps);
        let rows: Vec<&str> = list.lines().filter(|l| l.starts_with("| ")).collect();
        assert_eq!(rows.len(), 1 + model.steps.len(), "{list}");
        assert!(list.starts_with("# fixture::adds_an_item\n"));
        assert!(
            rows[2].contains("`click role=button[name=\"Add\"]`"),
            "{list}"
        );
        assert!(
            rows.last().is_some_and(|row| row.contains("failed: ")),
            "{list}"
        );
        Ok(())
    }

    #[test]
    fn exports_land_beside_their_trace_or_under_the_headed_root() {
        assert_eq!(
            beside_trace(Path::new("/out/traces/todo/adds.iwtrace")),
            PathBuf::from("/out/traces/todo/adds.exports")
        );
        assert_eq!(
            for_headed(Path::new("target/icedwright"), "todo::adds an item"),
            PathBuf::from("target/icedwright/headed/todo__adds_an_item")
        );
        assert_eq!(file_stem("../.."), "_____");
        assert_eq!(snapshot_name(2, "After"), "step-003-after.png");
    }

    #[test]
    fn a_shown_frame_saves_as_the_png_it_came_from() -> Result<(), StudioError> {
        let model = TraceModel::load(fixture::trace_bytes()?)?;
        let frame = model.steps[1]
            .frame_after
            .clone()
            .ok_or_else(|| StudioError::Trace("no frame".to_owned()))?;
        let bytes = png(&frame)?;
        let back = FrameImage::decode_png(&bytes, frame.scale)?;
        assert_eq!(back.pixels, frame.pixels);
        assert_eq!(back.rgba(), frame.rgba());
        Ok(())
    }
}
