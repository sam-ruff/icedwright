//! Visual snapshots of each studio view in light and dark, at a desktop and a narrow size.
//! Each test compares four baselines, so a change to the design shows up as a reviewable diff.

mod common;
mod scenes;

use icedwright::prelude::*;
use icedwright_studio::Appearance;

/// Compares `scene` in both themes at both sizes with its baselines.
fn looks_right(scene_name: &str) -> icedwright::Result {
    let all = [scenes::trace(), scenes::headed(), scenes::others()].concat();
    let scene = all
        .into_iter()
        .find(|s| s.name == scene_name)
        .ok_or_else(|| {
            icedwright::Error::other(std::io::Error::other(format!("no scene {scene_name}")))
        })?;
    for (theme, appearance) in [("light", Appearance::Light), ("dark", Appearance::Dark)] {
        for (size_name, size) in [("desktop", common::DESKTOP), ("narrow", common::NARROW)] {
            let mut ui = scenes::open(&scene, appearance, size)?;
            ui.to_match_image(
                &format!("{scene_name}-{theme}-{size_name}"),
                &Screenshot::new(),
            )?;
        }
    }
    Ok(())
}

// milestone: Traces and studio
#[test]
fn the_trace_viewer_looks_right() -> icedwright::Result {
    looks_right("trace-step-action-snapshot")
}

// milestone: Traces and studio
#[test]
fn the_headed_view_looks_right() -> icedwright::Result {
    looks_right("headed-paused")
}

// milestone: Traces and studio
#[test]
fn the_inspector_looks_right() -> icedwright::Result {
    looks_right("inspector-attached")
}

// milestone: Traces and studio
#[test]
fn the_recorder_looks_right() -> icedwright::Result {
    looks_right("recorder-recording")
}

// milestone: Traces and studio
#[test]
fn review_looks_right() -> icedwright::Result {
    looks_right("review-pending")
}

// milestone: Audits and exploration
#[test]
fn coverage_looks_right() -> icedwright::Result {
    looks_right("coverage-report")
}
