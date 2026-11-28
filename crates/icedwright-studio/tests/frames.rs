//! Every step of real traces shows its own frames. Sessions on several example apps are
//! traced by the harness, opened in studio, and stepped through forwards and backwards by
//! keys, by clicking the actions list and by clicking along the filmstrip. At each step the
//! frames studio shows are compared with the PNGs the trace recorded for that step, the
//! rendered snapshot is checked to differ wherever the recorded frames differ, and the call
//! log and tree tabs are checked against the step.

mod common;
mod sessions;

use std::collections::BTreeMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};

use icedwright::prelude::*;
use icedwright::units::{Logical, Point, Rect};
use icedwright_semantics::{diff, yaml};
use icedwright_studio::viewer::{DetailTab, SnapshotTab, ViewerMessage};
use icedwright_studio::{FrameImage, Message, StartMode, Studio};
use icedwright_trace::{BlobHash, TraceReader};

/// What the trace recorded for each step, read straight from the archive.
struct Recorded {
    labels: Vec<String>,
    before: Vec<Option<Vec<u8>>>,
    after: Vec<Option<Vec<u8>>>,
    after_blob: Vec<Option<BlobHash>>,
    log_lines: Vec<usize>,
    tree_rows: Vec<usize>,
}

fn other(message: String) -> icedwright::Error {
    icedwright::Error::other(std::io::Error::other(message))
}

fn pixels(
    reader: &TraceReader,
    blob: Option<&icedwright_trace::BlobRef<icedwright_trace::Png>>,
    scale: f32,
) -> icedwright::Result<Option<Vec<u8>>> {
    let Some(blob) = blob else {
        return Ok(None);
    };
    let png = reader.frame(blob)?;
    let image = FrameImage::decode_png(png.as_bytes(), scale).map_err(icedwright::Error::other)?;
    Ok(image.rgba().map(<[u8]>::to_vec))
}

fn recorded(bytes: &[u8]) -> icedwright::Result<Recorded> {
    let reader = TraceReader::from_bytes(bytes.to_vec())?;
    let scale = reader.meta().scale_factor.get();
    let mut out = Recorded {
        labels: Vec::new(),
        before: Vec::new(),
        after: Vec::new(),
        after_blob: Vec::new(),
        log_lines: Vec::new(),
        tree_rows: Vec::new(),
    };
    for step in reader.steps() {
        out.labels
            .push(icedwright_studio::model::step_label(&step.kind));
        out.before
            .push(pixels(&reader, step.frame_before.as_ref(), scale)?);
        out.after
            .push(pixels(&reader, step.frame_after.as_ref(), scale)?);
        out.after_blob.push(step.frame_after.map(|blob| blob.hash));
        out.log_lines.push(step.log.len() + step.attempts.len());
        let before =
            yaml::read(&reader.tree(&step.tree_before)?).map_err(icedwright::Error::other)?;
        let after =
            yaml::read(&reader.tree(&step.tree_after)?).map_err(icedwright::Error::other)?;
        let shown = after
            .iter()
            .filter(|n| !n.ignored && !(n.role == Role::Window && n.parent.is_none()))
            .count();
        out.tree_rows
            .push(shown + diff(&before, &after).removed.len());
    }
    Ok(out)
}

fn open(
    bytes: Vec<u8>,
) -> icedwright::Result<Harness<impl TestProgram<State = Studio, Message = Message>>> {
    common::studio(
        common::services(bytes, common::no_app(), None),
        StartMode::Trace(PathBuf::from("out/traces/session.iwtrace")),
        common::DESKTOP,
    )
}

/// The frames studio shows for the selected step on the Before and After tabs.
fn shown(ui: &Harness<impl TestProgram<State = Studio>>) -> (Option<Vec<u8>>, Option<Vec<u8>>) {
    let steps = ui.state().trace().steps();
    let mut viewer = ui.state().trace().viewer.clone();
    let rgba = |frame: Option<&FrameImage>| frame.and_then(FrameImage::rgba).map(<[u8]>::to_vec);
    viewer.snapshot = SnapshotTab::Before;
    let before = rgba(viewer.shown(steps).after);
    viewer.snapshot = SnapshotTab::After;
    let after = rgba(viewer.shown(steps).after);
    (before, after)
}

/// A hash of the pixels studio draws inside its Snapshot image.
fn drawn(
    ui: &mut Harness<impl TestProgram<State = Studio, Message = Message>>,
) -> icedwright::Result<u64> {
    let bounds = ui
        .get_by_role(role::Image)
        .name("Snapshot")
        .resolve()?
        .node()
        .map(|n| n.bounds)
        .ok_or_else(|| other("no snapshot".to_owned()))?;
    let window = ui.main_window()?.id();
    let frame = ui.render(window)?;
    let crop = frame
        .crop(Logical(Rect::new(
            Point::new(bounds.x, bounds.y),
            icedwright::units::Size::new(bounds.width, bounds.height),
        )))
        .map_err(icedwright::Error::other)?;
    let mut hasher = DefaultHasher::new();
    crop.rgba().hash(&mut hasher);
    Ok(hasher.finish())
}

fn check_frames(
    ui: &Harness<impl TestProgram<State = Studio>>,
    expected: &Recorded,
    index: usize,
    how: &str,
) {
    assert_eq!(
        ui.state().trace().viewer.selected,
        index,
        "{how}: the selection"
    );
    let (before, after) = shown(ui);
    assert!(
        after.is_some(),
        "{how}: step {} shows a frame after",
        index + 1
    );
    assert!(
        before.is_some(),
        "{how}: step {} shows a frame before",
        index + 1
    );
    assert!(
        after == expected.after[index],
        "{how}: step {} shows the frame after the trace recorded for it",
        index + 1
    );
    assert!(
        before == expected.before[index],
        "{how}: step {} shows the frame before the trace recorded for it",
        index + 1
    );
}

/// How many actions rows one window clicks before the walk opens another.
const ROWS_PER_WINDOW: usize = 5;

/// Steps through every step of `bytes` in every way a person can, checking each one. The
/// trace must hold at least `frames` different frames, so the walk can tell steps apart.
fn walk(name: &str, bytes: Vec<u8>, frames: usize) -> icedwright::Result {
    let expected = recorded(&bytes)?;
    let count = expected.labels.len();
    assert!(count >= 4, "{name} has {count} steps");
    let distinct: std::collections::BTreeSet<_> = expected.after_blob.iter().flatten().collect();
    assert!(
        distinct.len() >= frames,
        "{name} draws {} different frames, fewer than {frames}",
        distinct.len()
    );
    let bytes_again = bytes.clone();
    let mut ui = open(bytes)?;
    expect(
        ui.get_by_role(role::List)
            .name("Steps")
            .get_by_role(role::ListItem),
    )
    .to_have_count(count)?;
    ui.get_by_role(role::Tab).name("After").click()?;

    let mut drawn_at: BTreeMap<usize, u64> = BTreeMap::new();
    ui.keyboard().press(chord!(Home))?;
    for index in 0..count {
        if index > 0 {
            ui.keyboard().press(chord!(ArrowDown))?;
        }
        check_frames(&ui, &expected, index, "down key");
        expect(ui.get_by_role(role::Image).name("Snapshot"))
            .to_have_accessible_description(format!("Step {}, after", index + 1).as_str())?;
        drawn_at.insert(index, drawn(&mut ui)?);
    }
    for a in 0..count {
        for b in a + 1..count {
            if expected.after_blob[a] != expected.after_blob[b] {
                assert_ne!(
                    drawn_at[&a],
                    drawn_at[&b],
                    "{name}: steps {} and {} recorded different frames but drew the same",
                    a + 1,
                    b + 1
                );
            }
        }
    }

    for index in (0..count).rev() {
        if index + 1 < count {
            ui.keyboard().press(chord!(ArrowUp))?;
        }
        check_frames(&ui, &expected, index, "up key");
    }

    for index in 0..count {
        // A fresh window every few rows, so the presses on one never run out of points 6 px
        // clear of each other, which iced could count as a double click.
        if index % ROWS_PER_WINDOW == 0 {
            ui = open(bytes_again.clone())?;
            ui.get_by_role(role::Tab).name("Log").click()?;
        }
        let row = format!("{} {}", index + 1, expected.labels[index]);
        ui.get_by_role(role::ListItem).name(row.as_str()).click()?;
        check_frames(&ui, &expected, index, "actions list");
        match expected.log_lines[index] {
            0 => expect(ui.get_by_role(role::Heading).name("Nothing logged")).to_be_visible()?,
            lines => expect(
                ui.get_by_role(role::List)
                    .name("Call log")
                    .get_by_role(role::ListItem),
            )
            .to_have_count(lines)?,
        }
    }

    // A fresh window for the filmstrip, whose clicks are its only presses, so none lands
    // within 6 px of an earlier one, which iced could count as a double click.
    let mut ui = open(bytes_again)?;
    ui.dispatch(Message::Trace(ViewerMessage::Tab(DetailTab::Tree)))?;
    let track = ui
        .get_by_role(role::Slider)
        .name("Timeline")
        .resolve()?
        .node()
        .map(|n| n.bounds)
        .ok_or_else(|| other("no timeline".to_owned()))?;
    let places = icedwright_studio::viewer::positions(ui.state().trace().steps(), false);
    for index in (0..count).rev() {
        let fraction = places.get(index).copied().unwrap_or_default();
        let neighbour = |other: Option<&f32>| other.map_or(1.0, |p| (p - fraction).abs());
        let spacing = track.width
            * neighbour(places.get(index.wrapping_sub(1))).min(neighbour(places.get(index + 1)));
        let centre = (track.width * fraction).clamp(0.5, track.width - 0.5);
        click_tick(&mut ui, centre, spacing, track)?;
        check_frames(&ui, &expected, index, "filmstrip");
        expect(
            ui.get_by_role(role::Tree)
                .name("Semantic tree")
                .get_by_role(role::TreeItem),
        )
        .to_have_count(expected.tree_rows[index])?;
    }
    Ok(())
}

/// Clicks the track at a point that selects the tick at `centre`. With ticks closer than
/// iced's 6 px double-click distance some points are refused, as one could merge with an
/// earlier press, so the points that still select the tick are tried in a fixed order: the
/// outcome is the same on every run.
fn click_tick(
    ui: &mut Harness<impl TestProgram<State = Studio, Message = Message>>,
    centre: f32,
    spacing: f32,
    track: icedwright_types::Rect,
) -> icedwright::Result {
    let reach = (spacing / 2.0 - 0.5).max(0.0);
    let mut offsets = vec![0.0_f32];
    let mut step = 1.0;
    while step <= reach {
        offsets.extend([step, -step]);
        step += 1.0;
    }
    let rows = [track.height / 2.0, 2.0, track.height - 2.0];
    let mut refused = None;
    for y in rows {
        for dx in &offsets {
            let x = (centre + dx).clamp(0.5, track.width - 0.5);
            let click = ui
                .get_by_role(role::Slider)
                .name("Timeline")
                .click_with(Click::new().position(Logical(Point::new(x, y))));
            match click {
                Ok(_) => return Ok(()),
                Err(error) if error.to_string().contains("was not sent") => refused = Some(error),
                Err(error) => return Err(error),
            }
        }
    }
    Err(refused.unwrap_or_else(|| other("no point to click".to_owned())))
}

fn trace_of(
    name: &str,
    session: fn(&Path) -> icedwright::Result<()>,
) -> icedwright::Result<Vec<u8>> {
    common::record_trace(name, session)
}

// milestone: Traces and studio
#[test]
fn every_step_of_a_long_todo_session_shows_its_own_frames() -> icedwright::Result {
    walk("todo", trace_of("todo_long", sessions::todo_long)?, 8)
}

// milestone: Traces and studio
#[test]
fn every_step_of_a_widget_zoo_session_shows_its_own_frames() -> icedwright::Result {
    walk("widget zoo", trace_of("zoo_forms", sessions::zoo_forms)?, 4)
}

// milestone: Traces and studio
#[test]
fn every_step_of_an_animated_session_shows_its_own_frames() -> icedwright::Result {
    walk("motion", trace_of("motion", sessions::motion)?, 4)
}

// milestone: Traces and studio
#[test]
fn every_step_of_a_two_window_session_shows_its_own_frames() -> icedwright::Result {
    // Traces keep the first window's frames, so the second window's steps share them.
    walk("windows", trace_of("windows", sessions::windows)?, 2)
}

// milestone: Traces and studio
#[test]
fn a_failing_trace_from_the_default_mode_shows_every_steps_frames() -> icedwright::Result {
    walk(
        "todo on failure",
        trace_of("todo_on_failure", sessions::todo_on_failure)?,
        4,
    )
}
