//! How long studio's common actions take, run in release with `cargo bench -p
//! icedwright-studio --bench actions`. Studio runs in a harness, as its tests drive it, over a
//! small trace and a large one recorded from the `todo` example, and each action is timed on
//! the wall clock: the update, view, layout and tree build it causes, and for opening a trace
//! the reading and decoding too. Next to each time are the messages and turns that could
//! change the screen it took, which are counted on the virtual clock and are the same on
//! every run. The table is for comparing two builds on one machine, not a pass mark.

#[path = "../tests/common/mod.rs"]
mod common;
#[path = "../tests/scenes/mod.rs"]
mod scenes;

use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use icedwright::prelude::*;
use icedwright::snapshot::review::{PendingRecord, PendingSnapshot};
use icedwright_studio::model::TraceModel;
use icedwright_studio::review::{Pending, ReviewEntry};
use icedwright_studio::viewer::StepTimes;
use icedwright_studio::{Appearance, FrameImage, Message, StartMode, Studio};
use icedwright_trace::{TraceConfig, TraceMode};
use todo::Ids;
use todo::store::MemoryStore;

/// Items the large trace adds, two steps each.
const ITEMS: usize = 110;

/// One action's timings and the work it caused.
struct Row {
    action: &'static str,
    times: Vec<Duration>,
    messages: usize,
    turns: u64,
}

impl Row {
    fn new(action: &'static str) -> Self {
        Self {
            action,
            times: Vec::new(),
            messages: 0,
            turns: 0,
        }
    }

    fn line(&self) -> String {
        let runs = self.times.len().max(1);
        let total: Duration = self.times.iter().sum();
        let mean = total / u32::try_from(runs).unwrap_or(u32::MAX);
        let max = self.times.iter().max().copied().unwrap_or_default();
        format!(
            "| {} | {} | {:.2} | {:.2} | {:.1} | {:.1} |",
            self.action,
            self.times.len(),
            mean.as_secs_f64() * 1000.0,
            max.as_secs_f64() * 1000.0,
            self.messages as f64 / runs as f64,
            self.turns as f64 / runs as f64,
        )
    }
}

#[expect(
    clippy::disallowed_methods,
    reason = "a benchmark measures real time; nothing waits on it"
)]
fn timed<T>(work: impl FnOnce() -> T) -> (T, Duration) {
    let start = std::time::Instant::now();
    let out = work();
    (out, start.elapsed())
}

/// Runs `action` on `ui`, adding its time and work to `row`.
fn measure<P: TestProgram<State = Studio, Message = Message>>(
    row: &mut Row,
    ui: &mut Harness<P>,
    action: impl FnOnce(&mut Harness<P>) -> icedwright::Result,
) -> icedwright::Result {
    let messages = ui.messages().len();
    let turns = ui.generation();
    let (result, time) = timed(|| action(ui));
    result?;
    row.times.push(time);
    row.messages += ui.messages().len() - messages;
    row.turns += ui.generation() - turns;
    Ok(())
}

/// The todo app with `ITEMS` items added one after another, each filled and added, at a
/// desktop size.
fn large_session(dir: &Path) -> icedwright::Result<()> {
    let program = todo::program(
        Box::new(MemoryStore::new(Vec::new())),
        todo::Annotations::On,
    );
    let mut ui = Harness::builder(program)
        .size((1024.0, 768.0))
        .trace(TraceConfig::new().mode(TraceMode::Always).out_dir(dir))
        .build()?;
    // Enter adds an item, as repeated clicks on one button would be refused as double clicks.
    let field = || get_by_test_id(Ids::NewItem).into_role::<role::TextBox>();
    for item in 0..ITEMS {
        ui.locate(field()).fill(&format!("Item {item}"))?;
        ui.locate(field()).press(chord!(Enter))?;
    }
    Ok(())
}

/// Four steps on the todo app, the size of the trace studio's tests open. It lives here
/// rather than in the shared test helpers because a trace names the file each step was called
/// from, and a path reached through `..` is refused.
fn small_session(dir: &Path) -> icedwright::Result<()> {
    let program = todo::program(
        Box::new(MemoryStore::new(Vec::new())),
        todo::Annotations::On,
    );
    let mut ui = Harness::builder(program)
        .size((640.0, 480.0))
        .trace(TraceConfig::new().mode(TraceMode::Always).out_dir(dir))
        .build()?;
    ui.get_by_test_id(Ids::NewItem)
        .into_role::<role::TextBox>()
        .fill("Buy milk")?;
    ui.get_by_role(role::Button).name("Add").click()?;
    ui.get_by_role(role::CheckBox).name("Buy milk").check()?;
    expect(ui.get_by_role(role::CheckBox).name("Buy milk")).to_be_checked()?;
    Ok(())
}

/// The large trace, for review's pending snapshots.
static LARGE: OnceLock<TraceModel> = OnceLock::new();

/// Three pending snapshots made from the large trace's frames, each with a baseline and a
/// diff, as review shows a changed snapshot.
fn large_pending() -> Pending {
    let frames: Vec<FrameImage> = LARGE
        .get()
        .map(|model| {
            model
                .steps
                .iter()
                .filter_map(|s| s.frame_after.clone())
                .collect()
        })
        .unwrap_or_default();
    let entry = |index: usize| {
        let snapshot = format!("item-{index}@desktop-light");
        Arc::new(ReviewEntry {
            snapshot: PendingSnapshot {
                dir: PathBuf::from("target/icedwright/snapshots-failed/todo").join(&snapshot),
                record: PendingRecord {
                    baseline: PathBuf::from("tests/screenshots").join(format!("{snapshot}.png")),
                    test: "examples_todo::snapshots::list".to_owned(),
                    snapshot,
                    variant: "desktop-light".to_owned(),
                    kind: "changed".to_owned(),
                    changed: Some(1840),
                    total: Some(786_432),
                    max_diff_pixels: 0,
                    max_diff_ratio: 0.0,
                    baseline_hash: None,
                },
            },
            baseline: frames.get(index.saturating_sub(1)).cloned(),
            actual: frames.get(index).cloned(),
            diff: frames.get(index).cloned(),
        })
    };
    Pending {
        out_dir: PathBuf::from("target/icedwright"),
        visual: [20, 120, 200].into_iter().map(entry).collect(),
        semantic: 0,
    }
}

fn opened(
    bytes: Vec<u8>,
) -> icedwright::Result<Harness<impl TestProgram<State = Studio, Message = Message>>> {
    common::studio(
        common::services(bytes, common::no_app(), None),
        StartMode::Trace(PathBuf::from("out/traces/bench.iwtrace")),
        common::DESKTOP,
    )
}

fn loaded(
    ui: &mut Harness<impl TestProgram<State = Studio, Message = Message>>,
) -> icedwright::Result {
    expect(
        ui.get_by_role(role::Status)
            .name(TextMatch::contains("Step ")),
    )
    .to_be_visible()?;
    Ok(())
}

fn open_row(action: &'static str, bytes: &[u8], runs: usize) -> icedwright::Result<Row> {
    let mut row = Row::new(action);
    for _ in 0..runs {
        let (ui, time) = timed(|| -> icedwright::Result<_> {
            let mut ui = opened(bytes.to_vec())?;
            loaded(&mut ui)?;
            Ok(ui)
        });
        let ui = ui?;
        row.times.push(time);
        row.messages += ui.messages().len();
        row.turns += ui.generation();
    }
    Ok(row)
}

fn scene_row(action: &'static str, name: &str, runs: usize) -> icedwright::Result<Row> {
    let all = [scenes::trace(), scenes::headed(), scenes::others()].concat();
    let Some(scene) = all.into_iter().find(|s| s.name == name) else {
        return Err(icedwright::Error::other(std::io::Error::other(format!(
            "no scene {name}"
        ))));
    };
    let mut row = Row::new(action);
    for _ in 0..runs {
        let (ui, time) = timed(|| scenes::open(&scene, Appearance::Light, common::DESKTOP));
        let ui = ui?;
        row.times.push(time);
        row.messages += ui.messages().len();
        row.turns += ui.generation();
    }
    Ok(row)
}

fn main() -> icedwright::Result {
    let small = common::record_trace("bench-small", small_session)?;
    let large = common::record_trace("bench-large", large_session)?;
    let mut rows = Vec::new();

    let mut parse = Row::new("Read and decode the large trace");
    for _ in 0..3 {
        let (model, time) = timed(|| TraceModel::load(large.clone()));
        let steps = model.map_err(icedwright::Error::other)?.steps.len();
        parse.times.push(time);
        if steps < ITEMS * 2 {
            return Err(icedwright::Error::other(std::io::Error::other(format!(
                "the large trace has {steps} steps"
            ))));
        }
    }
    rows.push(parse);
    rows.push(open_row("Open the small trace", &small, 5)?);
    rows.push(open_row("Open the large trace", &large, 3)?);

    let mut ui = opened(large.clone())?;
    loaded(&mut ui)?;
    ui.keyboard().press(chord!(Home))?;

    let mut step = Row::new("Step with the arrow keys");
    for _ in 0..40 {
        measure(&mut step, &mut ui, |ui| {
            ui.keyboard().press(chord!(ArrowDown))
        })?;
    }
    rows.push(step);

    let mut tabs = Row::new("Switch Action, Before, After, Compare");
    for _ in 0..5 {
        for key in [chord!("1"), chord!("2"), chord!("3"), chord!("4")] {
            measure(&mut tabs, &mut ui, |ui| ui.keyboard().press(key))?;
        }
    }
    rows.push(tabs);
    ui.keyboard().press(chord!("3"))?;

    let mut scrub = Row::new("Scrub the timeline");
    let last = ui.state().trace().steps().len().saturating_sub(1);
    let places = StepTimes::of(ui.state().trace().steps(), false).places();
    for index in [last / 2, last / 4, last, 3, last / 3, (2 * last) / 3] {
        let place = places.get(index).copied().unwrap_or_default();
        measure(&mut scrub, &mut ui, |ui| {
            ui.get_by_role(role::Slider)
                .name("Timeline")
                .set_value(f64::from(place))
                .map(|_| ())
        })?;
    }
    rows.push(scrub);

    let mut filter = Row::new("Filter the actions list");
    for text in ["click", "", "Item 4", "", "fill", ""] {
        measure(&mut filter, &mut ui, |ui| {
            ui.get_by_role(role::SearchBox)
                .name("Filter actions")
                .fill(text)
                .map(|_| ())
        })?;
    }
    rows.push(filter);

    let mut draw = Row::new("Draw the large trace's window");
    let window = ui.main_window()?.id();
    for _ in 0..5 {
        measure(&mut draw, &mut ui, |ui| ui.render(window).map(|_| ()))?;
    }
    rows.push(draw);

    rows.push(scene_row(
        "List tests and run them headed",
        "headed-test-list-ran",
        3,
    )?);

    let _ = LARGE.set(TraceModel::load(large.clone()).map_err(icedwright::Error::other)?);
    let pending = scenes::Scene {
        name: "bench-review",
        start: scenes::Start::Review(large_pending),
        acts: Vec::new(),
        narrow: false,
    };
    let mut decide = Row::new("Accept or reject in review");
    for button in ["Reject", "Accept", "Reject"] {
        let mut ui = scenes::open(&pending, Appearance::Light, common::DESKTOP)?;
        measure(&mut decide, &mut ui, |ui| {
            ui.get_by_role(role::Button)
                .name(button)
                .click()
                .map(|_| ())
        })?;
    }
    rows.push(decide);

    println!("| Action | Runs | Mean ms | Max ms | Messages per run | Screen turns per run |");
    println!("|---|---|---|---|---|---|");
    for row in &rows {
        println!("{}", row.line());
    }
    Ok(())
}
