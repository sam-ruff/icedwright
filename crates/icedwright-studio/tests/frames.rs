//! Every step of real traces shows its own frames. Sessions on several example apps are
//! traced by the harness, opened in studio, and stepped through forwards and backwards by
//! keys, by clicking the actions list and by clicking along the filmstrip. At each step the
//! frames studio shows are compared with the PNGs the trace recorded for that step, the
//! rendered snapshot is checked to differ wherever the recorded frames differ, and the call
//! log and tree tabs are checked against the step.
//!
//! Each test walks a few steps one way, so each stays quick under any load; together they
//! cover every step of every session every way. A session's trace is recorded once per build
//! of this binary and kept beside it, so the tests do not each run the session again.

mod common;
mod sessions;

use std::collections::BTreeMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::ops::Range;
use std::path::{Path, PathBuf};

use icedwright::prelude::*;
use icedwright::units::{Logical, Point, Rect, Size};
use icedwright_semantics::{diff, yaml};
use icedwright_studio::viewer::{DetailTab, NO_CHANGE, SnapshotTab, StepTimes, ViewerMessage};
use icedwright_studio::{FrameImage, Message, StartMode, Studio};
use icedwright_trace::{BlobHash, TraceReader};

/// How many steps one test walks.
const CHUNK: usize = 6;

/// A small window, so each step renders quickly.
const WINDOW: Size = Size::new(960.0, 680.0);

/// A traced session and how many different frames it must draw, so a walk can tell its
/// steps apart.
#[derive(Debug, Clone, Copy)]
enum Session {
    TodoLong,
    ZooForms,
    Motion,
    Windows,
    TodoOnFailure,
}

impl Session {
    fn name(self) -> &'static str {
        match self {
            Session::TodoLong => "todo_long",
            Session::ZooForms => "zoo_forms",
            Session::Motion => "motion",
            Session::Windows => "windows",
            Session::TodoOnFailure => "todo_on_failure",
        }
    }

    fn record(self) -> fn(&Path) -> icedwright::Result<()> {
        match self {
            Session::TodoLong => sessions::todo_long,
            Session::ZooForms => sessions::zoo_forms,
            Session::Motion => sessions::motion,
            Session::Windows => sessions::windows,
            Session::TodoOnFailure => sessions::todo_on_failure,
        }
    }

    /// The different frames the session must draw. Traces keep the first window's frames,
    /// so the two-window session's second window shares them.
    fn frames(self) -> usize {
        match self {
            Session::TodoLong => 8,
            Session::Windows => 2,
            _ => 4,
        }
    }

    /// How many tests of [`CHUNK`] steps cover it; each walk checks this matches the trace.
    fn chunks(self) -> usize {
        match self {
            Session::TodoLong => 4,
            Session::ZooForms | Session::Motion => 2,
            _ => 1,
        }
    }
}

/// How a walk moves between steps.
#[derive(Debug, Clone, Copy)]
enum Pass {
    /// Down through the steps by key, then back up.
    Keys,
    /// Clicking each row of the actions list.
    List,
    /// Clicking each step along the filmstrip.
    Filmstrip,
}

fn other(message: String) -> icedwright::Error {
    icedwright::Error::other(std::io::Error::other(message))
}

/// The session's trace, recorded once per build of this test binary and kept under cargo's
/// directory for test files. A test that finds it reads it; the first writes it whole, by a
/// rename, so another never reads half a file.
fn trace(session: Session) -> icedwright::Result<Vec<u8>> {
    let exe = std::env::current_exe()?;
    let built = std::fs::metadata(&exe)?
        .modified()?
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("studio-frames");
    let path = dir.join(format!("{}-{built}.iwtrace", session.name()));
    if let Ok(bytes) = std::fs::read(&path) {
        return Ok(bytes);
    }
    let bytes = common::record_trace(session.name(), session.record())?;
    std::fs::create_dir_all(&dir)?;
    let partial = dir.join(format!(
        "{}-{built}.{}.partial",
        session.name(),
        std::process::id()
    ));
    std::fs::write(&partial, &bytes)?;
    std::fs::rename(&partial, &path)?;
    Ok(bytes)
}

/// What the trace recorded for the steps a test looks at, read straight from the archive.
struct Recorded {
    labels: Vec<String>,
    before: BTreeMap<usize, Option<Vec<u8>>>,
    after: BTreeMap<usize, Option<Vec<u8>>>,
    after_blob: Vec<Option<BlobHash>>,
    log_lines: Vec<usize>,
    tree_rows: BTreeMap<usize, usize>,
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

/// Every step's label and frame identity, and the pixels and tree of the steps in `range`.
fn recorded(bytes: &[u8], range: &Range<usize>) -> icedwright::Result<Recorded> {
    let reader = TraceReader::from_bytes(bytes.to_vec())?;
    let scale = reader.meta().scale_factor.get();
    let mut out = Recorded {
        labels: Vec::new(),
        before: BTreeMap::new(),
        after: BTreeMap::new(),
        after_blob: Vec::new(),
        log_lines: Vec::new(),
        tree_rows: BTreeMap::new(),
    };
    for (index, step) in reader.steps().iter().enumerate() {
        out.labels
            .push(icedwright_studio::model::step_label(&step.kind));
        out.after_blob.push(step.frame_after.map(|blob| blob.hash));
        out.log_lines.push(step.log.len() + step.attempts.len());
        if !range.contains(&index) {
            continue;
        }
        out.before
            .insert(index, pixels(&reader, step.frame_before.as_ref(), scale)?);
        out.after
            .insert(index, pixels(&reader, step.frame_after.as_ref(), scale)?);
        let before =
            yaml::read(&reader.tree(&step.tree_before)?).map_err(icedwright::Error::other)?;
        let after =
            yaml::read(&reader.tree(&step.tree_after)?).map_err(icedwright::Error::other)?;
        let shown = after
            .iter()
            .filter(|n| !n.ignored && !(n.role == Role::Window && n.parent.is_none()))
            .count();
        out.tree_rows
            .insert(index, shown + diff(&before, &after).removed.len());
    }
    Ok(out)
}

fn open(
    bytes: Vec<u8>,
) -> icedwright::Result<Harness<impl TestProgram<State = Studio, Message = Message>>> {
    common::studio(
        common::services(bytes, common::no_app(), None),
        StartMode::Trace(PathBuf::from("out/traces/session.iwtrace")),
        WINDOW,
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
            Size::new(bounds.width, bounds.height),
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
        Some(&after) == expected.after.get(&index),
        "{how}: step {} shows the frame after the trace recorded for it",
        index + 1
    );
    assert!(
        Some(&before) == expected.before.get(&index),
        "{how}: step {} shows the frame before the trace recorded for it",
        index + 1
    );
}

/// The caption the After tab gives step `index`.
fn after_caption(expected: &Recorded, index: usize) -> String {
    let caption = format!("Step {}, after", index + 1);
    if expected.before.get(&index) == expected.after.get(&index) {
        format!("{caption}  ·  {NO_CHANGE}")
    } else {
        caption
    }
}

/// Walks chunk `chunk` of `session` by `pass`.
fn part(session: Session, pass: Pass, chunk: usize) -> icedwright::Result {
    let bytes = trace(session)?;
    let reader = TraceReader::from_bytes(bytes.clone())?;
    let count = reader.steps().len();
    // The tests cover the session exactly: none walks nothing, and none is missing.
    assert!(count >= 4, "{} has {count} steps", session.name());
    assert!(
        count > (session.chunks() - 1) * CHUNK && count <= session.chunks() * CHUNK,
        "{} has {count} steps, which {} tests of {CHUNK} do not fit; change its chunks",
        session.name(),
        session.chunks()
    );
    let distinct: std::collections::BTreeSet<_> = reader
        .steps()
        .iter()
        .filter_map(|s| s.frame_after.map(|b| b.hash))
        .collect();
    assert!(
        distinct.len() >= session.frames(),
        "{} draws {} different frames, fewer than {}",
        session.name(),
        distinct.len(),
        session.frames()
    );
    let range = (chunk * CHUNK).min(count)..((chunk + 1) * CHUNK).min(count);
    let expected = recorded(&bytes, &range)?;
    match pass {
        Pass::Keys => keys(bytes, &expected, range, session),
        Pass::List => list(bytes, &expected, range),
        Pass::Filmstrip => filmstrip(bytes, &expected, range),
    }
}

fn keys(
    bytes: Vec<u8>,
    expected: &Recorded,
    range: Range<usize>,
    session: Session,
) -> icedwright::Result {
    let mut ui = open(bytes)?;
    expect(
        ui.get_by_role(role::List)
            .name("Steps")
            .get_by_role(role::ListItem),
    )
    .to_have_count(expected.labels.len())?;
    ui.keyboard().press(chord!(Home))?;
    for _ in 0..range.start {
        ui.keyboard().press(chord!(ArrowDown))?;
    }
    let mut drawn_at: BTreeMap<usize, u64> = BTreeMap::new();
    for index in range.clone() {
        if index > range.start {
            ui.keyboard().press(chord!(ArrowDown))?;
        }
        check_frames(&ui, expected, index, "down key");
        expect(ui.get_by_role(role::Image).name("Snapshot"))
            .to_have_accessible_description(after_caption(expected, index).as_str())?;
        drawn_at.insert(index, drawn(&mut ui)?);
    }
    for a in range.clone() {
        for b in a + 1..range.end {
            if expected.after_blob[a] != expected.after_blob[b] {
                assert_ne!(
                    drawn_at[&a],
                    drawn_at[&b],
                    "{}: steps {} and {} recorded different frames but drew the same",
                    session.name(),
                    a + 1,
                    b + 1
                );
            }
        }
    }
    for index in range.clone().rev() {
        if index + 1 < range.end {
            ui.keyboard().press(chord!(ArrowUp))?;
        }
        check_frames(&ui, expected, index, "up key");
    }
    Ok(())
}

fn list(bytes: Vec<u8>, expected: &Recorded, range: Range<usize>) -> icedwright::Result {
    let mut ui = open(bytes)?;
    ui.get_by_role(role::Tab).name("Log").click()?;
    for index in range {
        let row = format!("{} {}", index + 1, expected.labels[index]);
        ui.get_by_role(role::ListItem).name(row.as_str()).click()?;
        check_frames(&ui, expected, index, "actions list");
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
    Ok(())
}

fn filmstrip(bytes: Vec<u8>, expected: &Recorded, range: Range<usize>) -> icedwright::Result {
    let mut ui = open(bytes)?;
    ui.dispatch(Message::Trace(ViewerMessage::Tab(DetailTab::Tree)))?;
    let track = ui
        .get_by_role(role::Slider)
        .name("Timeline")
        .resolve()?
        .node()
        .map(|n| n.bounds)
        .ok_or_else(|| other("no timeline".to_owned()))?;
    let places = StepTimes::of(ui.state().trace().steps(), false).places();
    for index in range.rev() {
        let place = places.get(index).copied().unwrap_or_default();
        let neighbour = |other: Option<&f32>| other.map_or(1.0, |p| (p - place).abs());
        let gap =
            neighbour(places.get(index.wrapping_sub(1))).min(neighbour(places.get(index + 1)));
        let spacing = common::tick_x(track, &places, gap) - common::tick_x(track, &places, 0.0);
        let centre = common::tick_x(track, &places, place).clamp(0.5, track.width - 0.5);
        click_tick(&mut ui, centre, spacing, track)?;
        check_frames(&ui, expected, index, "filmstrip");
        expect(
            ui.get_by_role(role::Tree)
                .name("Semantic tree")
                .get_by_role(role::TreeItem),
        )
        .to_have_count(expected.tree_rows[&index])?;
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

macro_rules! walks {
    ($($test:ident: $session:ident $pass:ident $chunk:literal;)*) => {
        $(
            // milestone: Traces and studio
            #[test]
            fn $test() -> icedwright::Result {
                part(Session::$session, Pass::$pass, $chunk)
            }
        )*
    };
}

walks! {
    todo_long_keys_0: TodoLong Keys 0;
    todo_long_keys_1: TodoLong Keys 1;
    todo_long_keys_2: TodoLong Keys 2;
    todo_long_keys_3: TodoLong Keys 3;
    todo_long_list_0: TodoLong List 0;
    todo_long_list_1: TodoLong List 1;
    todo_long_list_2: TodoLong List 2;
    todo_long_list_3: TodoLong List 3;
    todo_long_filmstrip_0: TodoLong Filmstrip 0;
    todo_long_filmstrip_1: TodoLong Filmstrip 1;
    todo_long_filmstrip_2: TodoLong Filmstrip 2;
    todo_long_filmstrip_3: TodoLong Filmstrip 3;
    zoo_keys_0: ZooForms Keys 0;
    zoo_keys_1: ZooForms Keys 1;
    zoo_list_0: ZooForms List 0;
    zoo_list_1: ZooForms List 1;
    zoo_filmstrip_0: ZooForms Filmstrip 0;
    zoo_filmstrip_1: ZooForms Filmstrip 1;
    motion_keys_0: Motion Keys 0;
    motion_keys_1: Motion Keys 1;
    motion_list_0: Motion List 0;
    motion_list_1: Motion List 1;
    motion_filmstrip_0: Motion Filmstrip 0;
    motion_filmstrip_1: Motion Filmstrip 1;
    windows_keys: Windows Keys 0;
    windows_list: Windows List 0;
    windows_filmstrip: Windows Filmstrip 0;
    on_failure_keys: TodoOnFailure Keys 0;
    on_failure_list: TodoOnFailure List 0;
    on_failure_filmstrip: TodoOnFailure Filmstrip 0;
}
