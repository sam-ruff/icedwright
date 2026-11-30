//! Every studio view and state as a scene: where studio starts and what a person does to get
//! there. The review renders shoot each one, and the visual snapshot suite compares some.

#![allow(dead_code, reason = "each suite shoots its own subset of scenes")]

use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use futures::FutureExt as _;
use futures::future::BoxFuture;
use icedwright::prelude::*;
use icedwright::units::Size;
use icedwright_semantics::SemanticTree;
use icedwright_studio::headed::{ConnectionId, HeadedEvent, PausedAt};
use icedwright_studio::keys::Control;
use icedwright_studio::model::TraceModel;
use icedwright_studio::review::{Pending, PendingSnapshots, ReviewEntry};
use icedwright_studio::runner::{RunEvent, TestCase};
use icedwright_studio::viewer::{DetailTab, NarrowPane, SnapshotTab, ViewerMessage};
use icedwright_studio::{
    Appearance, FrameImage, Message, Services, StartMode, Studio, StudioError,
};

use super::common;

/// What a person does in a scene.
#[derive(Debug, Clone)]
pub enum Act {
    /// Clicks the tab with this name.
    Tab(&'static str),
    /// Clicks the button with this name.
    Button(&'static str),
    /// Clicks the list item with this name.
    Item(String),
    /// Presses keys.
    Press(Chord),
    /// Types into the text box with this name.
    Fill(&'static str, &'static str),
    /// Types into the search box with this name.
    Search(&'static str, &'static str),
    /// Something a pointer or the app would send, such as a hover over the snapshot.
    Send(Message),
}

/// Where studio starts.
#[derive(Debug, Clone)]
pub enum Start {
    /// Nothing open.
    Empty(StartMode),
    /// The todo trace.
    Trace,
    /// A trace that is not one.
    BrokenTrace,
    /// A trace still being read.
    LoadingTrace,
    /// Headed tests streaming these events.
    Headed(fn() -> Vec<HeadedEvent>),
    /// The inspector attached to the todo app.
    Inspector,
    /// The inspector attached to an app that keeps recording.
    Recording,
    /// Nothing open, with traces found on disk.
    Recent,
    /// Headed, with the workspace's tests to list.
    Workspace,
    /// The inspector failing to attach.
    InspectorError,
    /// Review over these pending snapshots.
    Review(fn() -> Pending),
    /// The coverage fixture.
    Coverage,
    /// A coverage file that does not parse.
    CoverageError,
}

/// One state of studio to render.
#[derive(Debug, Clone)]
pub struct Scene {
    /// The file name, without the theme and size.
    pub name: &'static str,
    /// Where studio starts.
    pub start: Start,
    /// What happens next.
    pub acts: Vec<Act>,
    /// Whether to render it at the narrow size too.
    pub narrow: bool,
}

fn scene(name: &'static str, start: Start, acts: Vec<Act>) -> Scene {
    Scene {
        name,
        start,
        acts,
        narrow: true,
    }
}

/// The sizes a scene is shot at.
pub fn sizes(scene: &Scene) -> Vec<(&'static str, Size)> {
    let mut sizes = vec![("desktop", common::DESKTOP)];
    if scene.narrow {
        sizes.push(("narrow", common::NARROW));
    }
    sizes
}

/// The todo trace, written once per test binary.
pub fn todo_trace() -> icedwright::Result<Vec<u8>> {
    static TRACE: OnceLock<Result<Vec<u8>, String>> = OnceLock::new();
    TRACE
        .get_or_init(|| common::todo_trace("scenes").map_err(|e| e.to_string()))
        .clone()
        .map_err(|e| icedwright::Error::other(std::io::Error::other(e)))
}

fn todo_model() -> Option<TraceModel> {
    todo_trace()
        .ok()
        .and_then(|bytes| TraceModel::load(bytes).ok())
}

/// Pending snapshots answered from memory.
#[derive(Debug, Clone)]
struct Seeded(fn() -> Pending);

impl PendingSnapshots for Seeded {
    fn default_out_dir(&self) -> PathBuf {
        PathBuf::from("target/icedwright")
    }

    fn list(&self, _: PathBuf) -> BoxFuture<'static, Result<Pending, StudioError>> {
        let pending = (self.0)();
        async move { Ok(pending) }.boxed()
    }

    fn accept(
        &self,
        _: icedwright::snapshot::review::PendingSnapshot,
    ) -> BoxFuture<'static, Result<(), StudioError>> {
        async { Ok(()) }.boxed()
    }

    fn reject(
        &self,
        _: icedwright::snapshot::review::PendingSnapshot,
    ) -> BoxFuture<'static, Result<(), StudioError>> {
        async { Ok(()) }.boxed()
    }
}

/// Relative to the crate, where tests run, so the path studio shows is the same everywhere.
fn coverage_fixture() -> PathBuf {
    PathBuf::from("tests/fixtures/coverage-merged.json")
}

fn services(start: &Start) -> icedwright::Result<(Services, StartMode)> {
    let trace_path = PathBuf::from("target/icedwright/traces/examples-todo/adds_and_ticks.iwtrace");
    Ok(match start {
        Start::Empty(mode) => (
            common::services(Vec::new(), common::no_app(), None),
            mode.clone(),
        ),
        Start::Trace => (
            common::services(todo_trace()?, common::no_app(), None),
            StartMode::Trace(trace_path),
        ),
        Start::BrokenTrace => (
            common::services(b"not a zip".to_vec(), common::no_app(), None),
            StartMode::Trace(PathBuf::from("target/icedwright/traces/broken.iwtrace")),
        ),
        Start::LoadingTrace => {
            let mut services = common::services(Vec::new(), common::no_app(), None);
            services.traces = Arc::new(common::Forever);
            (services, StartMode::Trace(trace_path))
        }
        Start::Headed(events) => {
            let headed = common::FakeHeaded {
                events: events(),
                ..common::FakeHeaded::default()
            };
            (
                common::services(Vec::new(), common::no_app(), Some(headed)),
                StartMode::Headed,
            )
        }
        Start::Recent => {
            let mut services = common::services(Vec::new(), common::no_app(), None);
            services.traces = Arc::new(common::ListedTraces {
                bytes: todo_trace()?,
                found: [
                    (
                        "examples-todo/a_failing_expect_says_what_it_found",
                        40,
                        true,
                    ),
                    ("examples-todo/adds_an_item", 300, false),
                    ("examples-widget-zoo/forms_round_trip", 7_400, false),
                    (
                        "icedwright-studio/the_picker_shows_the_locator",
                        200_000,
                        true,
                    ),
                ]
                .map(|(name, secs, failed)| icedwright_studio::FoundTrace {
                    path: PathBuf::from(format!("target/icedwright/traces/{name}.iwtrace")),
                    written: Some(
                        std::time::UNIX_EPOCH
                            + std::time::Duration::from_secs(1_795_903_500 - secs),
                    ),
                    failed: Some(failed),
                })
                .to_vec(),
            });
            (services, StartMode::Empty)
        }
        Start::Workspace => {
            let mut services = common::services(Vec::new(), common::no_app(), None);
            services.runner = Arc::new(common::FakeRunner {
                tests: workspace_tests(),
                ..common::FakeRunner::default()
            });
            (services, StartMode::Headed)
        }
        Start::Inspector => (
            common::services(Vec::new(), common::todo_app()?, None),
            StartMode::Attach { socket: None },
        ),
        Start::Recording => {
            let mut services = common::services(Vec::new(), common::todo_app()?, None);
            services.remote = Arc::new(common::StillRecording(common::todo_app()?));
            (services, StartMode::Attach { socket: None })
        }
        Start::InspectorError => (
            common::services(Vec::new(), common::no_app(), None),
            StartMode::Empty,
        ),
        Start::Review(pending) => {
            let mut services = common::services(Vec::new(), common::no_app(), None);
            services.snapshots = Arc::new(Seeded(*pending));
            (
                services,
                StartMode::Review(Some(PathBuf::from("target/icedwright"))),
            )
        }
        Start::Coverage => (
            common::services(Vec::new(), common::no_app(), None),
            StartMode::Coverage(coverage_fixture()),
        ),
        Start::CoverageError => (
            common::services(Vec::new(), common::no_app(), None),
            StartMode::Coverage(PathBuf::from("Cargo.toml")),
        ),
    })
}

/// Studio in `appearance` at `size`, driven through the scene's acts.
pub fn open(
    scene: &Scene,
    appearance: Appearance,
    size: Size,
) -> icedwright::Result<Harness<impl TestProgram<State = Studio, Message = Message>>> {
    let (services, start) = services(&scene.start)?;
    let mut ui = common::studio_in(services, start, size, appearance)?;
    if matches!(scene.start, Start::InspectorError) {
        ui.dispatch(Message::Connected(Err(StudioError::Remote(
            "no app is listening under $XDG_RUNTIME_DIR/icedwright; start one built with the probe's remote feature".to_owned(),
        ))))?;
    }
    for act in &scene.acts {
        act_on(&mut ui, act)?;
    }
    Ok(ui)
}

fn act_on(
    ui: &mut Harness<impl TestProgram<State = Studio, Message = Message>>,
    act: &Act,
) -> icedwright::Result {
    match act {
        Act::Tab(name) => {
            ui.get_by_role(role::Tab).name(*name).click()?;
        }
        Act::Button(name) => {
            ui.get_by_role(role::Button).name(*name).click()?;
        }
        Act::Item(name) => {
            ui.get_by_role(role::ListItem).name(name.as_str()).click()?;
        }
        Act::Press(chord) => ui.keyboard().press(*chord)?,
        Act::Fill(name, value) => {
            ui.get_by_role(role::TextBox).name(*name).fill(value)?;
        }
        Act::Search(name, value) => {
            ui.get_by_role(role::SearchBox).name(*name).fill(value)?;
        }
        Act::Send(message) => ui.dispatch(message.clone())?,
    }
    Ok(())
}

/// Shoots `scene` and writes it under `STUDIO_REVIEW_DIR` when that is set.
pub fn shoot(
    scene: &Scene,
    appearance: Appearance,
    size_name: &str,
    size: Size,
) -> icedwright::Result {
    let mut ui = open(scene, appearance, size)?;
    let window = ui.main_window()?.id();
    let frame = ui.render(window)?;
    assert!(
        frame
            .rgba()
            .chunks(4)
            .any(|pixel| pixel != &frame.rgba()[..4]),
        "{} drew nothing",
        scene.name
    );
    let Some(dir) = std::env::var_os("STUDIO_REVIEW_DIR").map(PathBuf::from) else {
        return Ok(());
    };
    let theme = match appearance {
        Appearance::Light => "light",
        Appearance::Dark => "dark",
    };
    let png = icedwright_trace::Png::encode(&frame).map_err(icedwright::Error::other)?;
    std::fs::create_dir_all(&dir)?;
    std::fs::write(
        dir.join(format!("{}-{theme}-{size_name}.png", scene.name)),
        png.as_bytes(),
    )?;
    Ok(())
}

fn label(index: usize) -> String {
    let label = todo_model()
        .and_then(|m| m.steps.get(index).map(|s| s.label.clone()))
        .unwrap_or_default();
    format!("{} {label}", index + 1)
}

/// The middle of the todo app's Add button, in its frame.
const ADD: icedwright_types::Point = icedwright_types::Point::new(596.0, 31.0);

fn trace_send(message: ViewerMessage) -> Act {
    Act::Send(Message::Trace(message))
}

/// The trace viewer's own states.
pub fn trace() -> Vec<Scene> {
    vec![
        scene("trace-empty", Start::Empty(StartMode::Empty), Vec::new()),
        scene("trace-recent", Start::Recent, Vec::new()),
        scene(
            "trace-damaged-file",
            Start::Recent,
            vec![Act::Send(Message::OpenPath(PathBuf::from(
                "target/icedwright/traces/damaged.iwtrace",
            )))],
        ),
        scene(
            "trace-actual-size",
            Start::Trace,
            vec![Act::Press(chord!("="))],
        ),
        scene(
            "trace-details-hidden",
            Start::Trace,
            vec![Act::Press(chord!("d"))],
        ),
        scene(
            "trace-picking",
            Start::Trace,
            vec![
                trace_send(ViewerMessage::Select(1)),
                Act::Press(chord!("p")),
                trace_send(ViewerMessage::FrameHovered(Some(ADD))),
            ],
        ),
        scene("trace-loading", Start::LoadingTrace, Vec::new()),
        scene("trace-error", Start::BrokenTrace, Vec::new()),
        scene("trace-failing-step-call", Start::Trace, Vec::new()),
        scene(
            "trace-step-action-snapshot",
            Start::Trace,
            vec![trace_send(ViewerMessage::Select(1))],
        ),
        Scene {
            narrow: false,
            ..scene(
                "trace-step-before",
                Start::Trace,
                vec![trace_send(ViewerMessage::Select(1)), Act::Tab("Before")],
            )
        },
        Scene {
            narrow: false,
            ..scene(
                "trace-step-after",
                Start::Trace,
                vec![trace_send(ViewerMessage::Select(1)), Act::Tab("After")],
            )
        },
        Scene {
            narrow: false,
            ..scene(
                "trace-step-compare",
                Start::Trace,
                vec![trace_send(ViewerMessage::Select(1)), Act::Tab("Compare")],
            )
        },
        Scene {
            narrow: false,
            ..scene(
                "trace-step-compare-side-by-side",
                Start::Trace,
                vec![
                    trace_send(ViewerMessage::Select(1)),
                    Act::Tab("Compare"),
                    Act::Tab("Side by side"),
                ],
            )
        },
        Scene {
            narrow: false,
            ..scene(
                "trace-step-compare-overlay",
                Start::Trace,
                vec![
                    trace_send(ViewerMessage::Select(1)),
                    Act::Tab("Compare"),
                    Act::Tab("Overlay"),
                ],
            )
        },
        scene(
            "trace-filmstrip-preview",
            Start::Trace,
            vec![trace_send(ViewerMessage::Preview(Some(1)))],
        ),
        scene(
            "trace-locator-picker",
            Start::Trace,
            vec![
                trace_send(ViewerMessage::Select(1)),
                Act::Press(chord!("p")),
                trace_send(ViewerMessage::FrameHovered(Some(ADD))),
            ],
        ),
        scene(
            "trace-locator-picked",
            Start::Trace,
            vec![
                trace_send(ViewerMessage::Select(1)),
                Act::Tab("After"),
                trace_send(ViewerMessage::FramePressed(ADD)),
                trace_send(ViewerMessage::Narrow(NarrowPane::Details)),
                Act::Fill("Locator", "role=checkbox"),
            ],
        ),
        scene(
            "trace-filtered-actions",
            Start::Trace,
            vec![
                trace_send(ViewerMessage::Narrow(NarrowPane::Actions)),
                Act::Search("Filter actions", "click"),
            ],
        ),
        scene(
            "trace-shortcuts",
            Start::Trace,
            vec![Act::Button("Show shortcuts")],
        ),
        Scene {
            narrow: true,
            ..scene(
                "trace-narrow-actions",
                Start::Trace,
                vec![trace_send(ViewerMessage::Narrow(NarrowPane::Actions))],
            )
        },
        scene(
            "trace-narrow-details",
            Start::Trace,
            vec![trace_send(ViewerMessage::Narrow(NarrowPane::Details))],
        ),
    ]
}

/// Each detail tab on a step that has something to show in it.
pub fn trace_tabs() -> Vec<Scene> {
    let on = |step: usize, tab: DetailTab| -> Vec<Act> {
        vec![
            trace_send(ViewerMessage::Select(step)),
            trace_send(ViewerMessage::Tab(tab)),
        ]
    };
    let mut scenes = vec![
        scene("trace-tab-call", Start::Trace, on(1, DetailTab::Call)),
        scene("trace-tab-log", Start::Trace, on(3, DetailTab::Log)),
        scene("trace-tab-tasks", Start::Trace, on(1, DetailTab::Tasks)),
        scene(
            "trace-tab-messages",
            Start::Trace,
            on(1, DetailTab::Messages),
        ),
        scene("trace-tab-state", Start::Trace, on(1, DetailTab::State)),
        scene("trace-tab-tree", Start::Trace, on(1, DetailTab::Tree)),
        scene("trace-tab-locator", Start::Trace, on(1, DetailTab::Locator)),
        scene("trace-tab-source", Start::Trace, on(1, DetailTab::Source)),
        scene(
            "trace-tab-attachments",
            Start::Trace,
            on(3, DetailTab::Attachments),
        ),
    ];
    for scene in &mut scenes {
        scene.narrow = scene.name == "trace-tab-call";
    }
    scenes.push(Scene {
        narrow: false,
        ..scene(
            "trace-snapshot-tabs-by-key",
            Start::Trace,
            vec![Act::Press(chord!(Home)), Act::Press(chord!("3"))],
        )
    });
    let _ = SnapshotTab::ALL;
    scenes
}

fn steps_and_boot() -> (
    Vec<icedwright_studio::model::StepModel>,
    Option<FrameImage>,
    Arc<SemanticTree>,
) {
    let Some(model) = todo_model() else {
        return (Vec::new(), None, Arc::new(SemanticTree::default()));
    };
    let boot = model.steps.first().map_or_else(
        || (None, Arc::new(SemanticTree::default())),
        |s| (s.frame_before.clone(), Arc::clone(&s.tree_before)),
    );
    (model.steps, boot.0, boot.1)
}

fn connected(slow_mo: Option<std::time::Duration>, step_mode: bool) -> Vec<HeadedEvent> {
    let (_, frame, tree) = steps_and_boot();
    vec![HeadedEvent::Connected {
        connection: ConnectionId(0),
        test: "examples_todo::first_test::adds_an_item".to_owned(),
        step_mode,
        slow_mo,
        frame,
        tree,
    }]
}

fn with_steps(mut events: Vec<HeadedEvent>, count: usize) -> Vec<HeadedEvent> {
    let (steps, _, _) = steps_and_boot();
    events.extend(steps.into_iter().take(count).map(|step| HeadedEvent::Step {
        connection: ConnectionId(0),
        step: Box::new(step),
    }));
    events
}

fn headed_paused() -> Vec<HeadedEvent> {
    let (steps, _, _) = steps_and_boot();
    let mut events = with_steps(connected(None, true), 1);
    let next = steps.get(1);
    events.push(HeadedEvent::Paused {
        connection: ConnectionId(0),
        at: PausedAt {
            next: next.map(|s| format!("{}:{}", s.step.location.file, s.step.location.line)),
            label: next.map(|s| s.label.clone()),
            locator: next.and_then(|s| s.locator().map(str::to_owned)),
            target: next.and_then(|s| s.target),
            depth: 0,
        },
    });
    events
}

fn headed_running() -> Vec<HeadedEvent> {
    with_steps(
        connected(Some(std::time::Duration::from_millis(400)), false),
        2,
    )
}

fn headed_finished() -> Vec<HeadedEvent> {
    let mut events = with_steps(connected(None, false), 4);
    events.push(HeadedEvent::Finished {
        connection: ConnectionId(0),
        failure: Some("expect(get_by_role(role::CheckBox).name(\"Water the beans\")).to_be_visible() failed after 7 attempts".to_owned()),
    });
    let mut second = connected(None, false);
    if let Some(HeadedEvent::Connected {
        connection, test, ..
    }) = second.first_mut()
    {
        *connection = ConnectionId(1);
        *test = "examples_todo::first_test::a_failing_expect_says_what_it_found".to_owned();
    }
    events.extend(second);
    events
}

fn no_events() -> Vec<HeadedEvent> {
    Vec::new()
}

fn socket_failed() -> Vec<HeadedEvent> {
    let long = format!("/tmp/{}/icedwright/studio.sock", "session-".repeat(14));
    vec![HeadedEvent::Failed(StudioError::Headed(
        icedwright_studio::headed::check_socket_path(std::path::Path::new(&long))
            .err()
            .map_or_else(String::new, |e| e.to_string()),
    ))]
}

/// Tests a workspace might list, a few binaries deep.
pub fn workspace_tests() -> Vec<TestCase> {
    [
        (
            "examples-todo::first_test",
            "a_failing_expect_says_what_it_found",
        ),
        ("examples-todo::first_test", "adds_an_item"),
        ("examples-todo::first_test", "removes_an_item"),
        ("examples-todo::snapshots", "list"),
        ("examples-widget-zoo::forms", "forms_round_trip"),
        ("examples-widget-zoo::forms", "a_slider_drags_to_its_value"),
        ("examples-counter", "increment_and_decrement_move_the_count"),
    ]
    .map(|(binary, name)| TestCase::new(binary, name))
    .to_vec()
}

/// The headed view's states.
pub fn headed() -> Vec<Scene> {
    vec![
        scene("headed-empty", Start::Headed(no_events), Vec::new()),
        scene(
            "headed-socket-failed",
            Start::Headed(socket_failed),
            Vec::new(),
        ),
        scene(
            "headed-test-list",
            Start::Workspace,
            vec![Act::Button("List tests")],
        ),
        scene(
            "headed-test-list-ran",
            Start::Workspace,
            vec![
                Act::Button("List tests"),
                Act::Search("Filter tests", "first_test"),
                Act::Send(Message::RunTests(None)),
                Act::Send(Message::Ran(RunEvent::Ended {
                    test: TestCase::new("examples-todo::first_test", "adds_an_item"),
                    passed: true,
                })),
                Act::Send(Message::Ran(RunEvent::Ended {
                    test: TestCase::new(
                        "examples-todo::first_test",
                        "a_failing_expect_says_what_it_found",
                    ),
                    passed: false,
                })),
            ],
        ),
        scene("headed-paused", Start::Headed(headed_paused), Vec::new()),
        scene("headed-running", Start::Headed(headed_running), Vec::new()),
        scene(
            "headed-reviewing-a-step",
            Start::Headed(headed_running),
            vec![
                Act::Send(Message::HeadedViewer(ViewerMessage::Select(0))),
                Act::Send(Message::HeadedViewer(ViewerMessage::Tab(DetailTab::Log))),
            ],
        ),
        scene(
            "headed-pause-requested",
            Start::Headed(headed_running),
            vec![Act::Send(Message::Control(Control::ResumeOrPause))],
        ),
        scene(
            "headed-finished",
            Start::Headed(headed_finished),
            Vec::new(),
        ),
    ]
}

fn shade(frame: &FrameImage, tint: [u8; 3]) -> FrameImage {
    let pixels = frame.rgba().unwrap_or_default();
    let rgba: Vec<u8> = pixels
        .chunks(4)
        .flat_map(|p| {
            let mix = |a: u8, b: u8| ((u16::from(a) + u16::from(b)) / 2) as u8;
            [
                mix(p[0], tint[0]),
                mix(p[1], tint[1]),
                mix(p[2], tint[2]),
                255,
            ]
        })
        .collect();
    FrameImage::from_rgba(frame.pixels.0, frame.pixels.1, rgba, frame.scale)
}

fn pending_snapshots() -> Pending {
    let frames: Vec<FrameImage> = todo_model()
        .map(|m| {
            m.steps
                .iter()
                .filter_map(|s| s.frame_after.clone())
                .collect()
        })
        .unwrap_or_default();
    let entry = |snapshot: &str, kind: &str, index: usize| {
        let actual = frames.get(index).cloned();
        let baseline = (kind == "changed")
            .then(|| frames.get(index.saturating_sub(1)).cloned())
            .flatten();
        let diff = (kind == "changed")
            .then(|| actual.as_ref().map(|a| shade(a, [230, 20, 60])))
            .flatten();
        Arc::new(ReviewEntry {
            snapshot: icedwright::snapshot::review::PendingSnapshot {
                dir: PathBuf::from(format!(
                    "target/icedwright/snapshots-failed/todo/{snapshot}"
                )),
                record: icedwright::snapshot::review::PendingRecord {
                    baseline: PathBuf::from(format!("tests/screenshots/{snapshot}.png")),
                    test: "examples_todo::snapshots::list".to_owned(),
                    snapshot: snapshot.to_owned(),
                    variant: "desktop-light".to_owned(),
                    kind: kind.to_owned(),
                    changed: (kind == "changed").then_some(1840),
                    total: (kind == "changed").then_some(307_200),
                    max_diff_pixels: 0,
                    max_diff_ratio: 0.0,
                    baseline_hash: None,
                },
            },
            baseline,
            actual,
            diff,
        })
    };
    Pending {
        // Studio shows paths it joins onto this one. The trailing `/` keeps Windows from
        // joining with `\`, so the text, and so the snapshot, is the same everywhere.
        out_dir: PathBuf::from("target/icedwright/"),
        visual: vec![
            entry("list@desktop-light", "changed", 2),
            entry("empty@desktop-light", "new", 0),
        ],
        semantic: 1,
    }
}

fn nothing_pending() -> Pending {
    Pending {
        out_dir: PathBuf::from("target/icedwright"),
        visual: Vec::new(),
        semantic: 0,
    }
}

/// The inspector, recorder, review and coverage states.
pub fn others() -> Vec<Scene> {
    vec![
        scene(
            "inspector-empty",
            Start::Empty(StartMode::Empty),
            vec![Act::Press(chord!(Ctrl + "3"))],
        ),
        scene(
            "inspector-error",
            Start::InspectorError,
            vec![Act::Press(chord!(Ctrl + "3"))],
        ),
        scene(
            "inspector-attached",
            Start::Inspector,
            vec![
                Act::Send(Message::LivePressed(ADD)),
                Act::Send(Message::LiveHovered(Some(icedwright_types::Point::new(
                    35.0, 148.0,
                )))),
                Act::Fill("Locator", "role=button"),
            ],
        ),
        scene(
            "recorder-not-attached",
            Start::Empty(StartMode::Empty),
            vec![Act::Press(chord!(Ctrl + "4"))],
        ),
        scene(
            "recorder-recording",
            Start::Recording,
            vec![
                Act::Press(chord!(Ctrl + "4")),
                Act::Button("Start recording"),
            ],
        ),
        scene(
            "review-pending",
            Start::Review(pending_snapshots),
            Vec::new(),
        ),
        scene(
            "review-new-snapshot",
            Start::Review(pending_snapshots),
            vec![Act::Item(
                "examples_todo::snapshots::list empty@desktop-light".to_owned(),
            )],
        ),
        scene(
            "review-all-clear",
            Start::Review(nothing_pending),
            Vec::new(),
        ),
        scene(
            "coverage-empty",
            Start::Empty(StartMode::Empty),
            vec![Act::Press(chord!(Ctrl + "6"))],
        ),
        scene("coverage-report", Start::Coverage, Vec::new()),
        scene("coverage-error", Start::CoverageError, Vec::new()),
    ]
}
