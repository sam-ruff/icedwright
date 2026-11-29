//! Headed mode end to end, without a socket or a second thread: a real todo test runs in step
//! mode against a scripted studio on the far end of its headed link, which answers each pause
//! and each step as a person would (continue, step into, pause, resume) and keeps every byte
//! the harness sent. Those bytes go through studio's own decoder into studio, which must keep
//! every step and every frame it received, each the same as the test's own trace recorded,
//! and still show each one once the test has ended.

mod common;

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use icedwright::prelude::*;
use icedwright::{Headed, HeadedLink};
use icedwright_studio::headed::{
    Connection, ConnectionId, HeadedDecoder, HeadedEvent, HeadedMessage, HeadedReply, events,
};
use icedwright_studio::viewer::{SnapshotTab, ViewerMessage};
use icedwright_studio::{FrameImage, HeadedStatus, Message, StartMode, Studio};
use icedwright_trace::{TraceConfig, TraceMode, TraceReader};
use todo::store::MemoryStore;
use todo::{Annotations, Ids};

/// What the scripted studio answers before a step when the test pauses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AtPause {
    StepOver,
    StepInto,
    Resume,
}

/// The far end of a headed link: it answers by a script and keeps every byte it was sent.
#[derive(Clone)]
struct ScriptedStudio {
    sent: Arc<Mutex<Vec<u8>>>,
    decoder: Arc<Mutex<HeadedDecoder>>,
    waiting: Arc<Mutex<VecDeque<HeadedMessage>>>,
    pauses: Arc<Mutex<VecDeque<AtPause>>>,
    /// After how many steps an acknowledgement asks the test to pause again.
    pause_after: usize,
    steps: Arc<Mutex<usize>>,
}

impl ScriptedStudio {
    fn new(pauses: &[AtPause], pause_after: usize) -> Self {
        Self {
            sent: Arc::default(),
            decoder: Arc::default(),
            waiting: Arc::default(),
            pauses: Arc::new(Mutex::new(pauses.iter().copied().collect())),
            pause_after,
            steps: Arc::default(),
        }
    }

    fn bytes(&self) -> Vec<u8> {
        self.sent.lock().map(|b| b.clone()).unwrap_or_default()
    }
}

fn io(error: impl std::fmt::Display) -> std::io::Error {
    std::io::Error::other(error.to_string())
}

impl HeadedLink for ScriptedStudio {
    fn send(&mut self, bytes: &[u8]) -> std::io::Result<()> {
        self.sent.lock().map_err(io)?.extend_from_slice(bytes);
        let incoming = self.decoder.lock().map_err(io)?.push(bytes).map_err(io)?;
        let mut waiting = self.waiting.lock().map_err(io)?;
        waiting.extend(
            incoming
                .into_iter()
                .map(|incoming| incoming.message)
                .filter(|m| matches!(m, HeadedMessage::Paused { .. } | HeadedMessage::Step { .. })),
        );
        Ok(())
    }

    fn receive(&mut self, _within: Option<Duration>) -> std::io::Result<Vec<u8>> {
        let message = self
            .waiting
            .lock()
            .map_err(io)?
            .pop_front()
            .ok_or_else(|| io("the harness waited with nothing to answer"))?;
        let reply = match message {
            HeadedMessage::Paused { .. } => match self.pauses.lock().map_err(io)?.pop_front() {
                Some(AtPause::StepOver) => HeadedReply::Continue,
                Some(AtPause::StepInto) => HeadedReply::StepInto,
                Some(AtPause::Resume) | None => HeadedReply::Run,
            },
            _ => {
                let mut steps = self.steps.lock().map_err(io)?;
                *steps += 1;
                if *steps == self.pause_after {
                    HeadedReply::Pause
                } else {
                    HeadedReply::Ack
                }
            }
        };
        serde_json::to_vec(&reply).map_err(io)
    }
}

/// The trace a headed todo session writes, and what it sent studio, decoded by studio.
struct Session {
    trace: TraceReader,
    events: Vec<HeadedEvent>,
}

fn run_headed(name: &'static str, studio: ScriptedStudio) -> icedwright::Result<Session> {
    let dir = std::env::temp_dir().join(format!("icedwright-headed-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let link = studio.clone();
    let session_dir = dir.clone();
    let finished = std::thread::Builder::new()
        .name(format!("studio_headed::{name}"))
        .spawn(move || -> Result<(), String> {
            let program = todo::program(Box::new(MemoryStore::new(Vec::new())), Annotations::On);
            let mut ui = Harness::builder(program)
                .size((640.0, 480.0))
                .trace(
                    TraceConfig::new()
                        .mode(TraceMode::Always)
                        .out_dir(&session_dir),
                )
                .headed(Headed::Step)
                .headed_link(link)
                .build()
                .map_err(|e| e.to_string())?;
            let mut run = || -> icedwright::Result {
                let field = get_by_test_id(Ids::NewItem).into_role::<role::TextBox>();
                for title in ["Buy milk", "Water the beans", "Sow the leeks"] {
                    ui.locate(field.clone()).fill(title)?;
                    ui.get_by_role(role::Button).name("Add").click()?;
                }
                ui.get_by_role(role::CheckBox)
                    .name("Water the beans")
                    .check()?;
                expect(ui.get_by_role(role::ListItem)).to_have_count(3)?;
                ui.advance(VirtualDuration::from_secs(1))?;
                Ok(())
            };
            run().map_err(|e| e.to_string())
        })?
        .join()
        .map_err(|_| icedwright::Error::other(std::io::Error::other("the headed test panicked")))?;
    finished.map_err(|e| icedwright::Error::other(std::io::Error::other(e)))?;

    let path = find_trace(&dir, name).ok_or_else(|| {
        icedwright::Error::other(std::io::Error::other(format!("no trace for {name}")))
    })?;
    let trace = TraceReader::open(&path)?;
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_file(&path);

    let mut decoder = HeadedDecoder::default();
    let incoming = decoder
        .push(&studio.bytes())
        .map_err(icedwright::Error::other)?;
    let events = events(ConnectionId(0), incoming, &mut Connection::default());
    Ok(Session { trace, events })
}

fn find_trace(dir: &std::path::Path, name: &str) -> Option<PathBuf> {
    let file = format!("{name}.iwtrace");
    let mut dirs = vec![dir.to_path_buf()];
    let env = icedwright::EnvOverrides::from_env().ok();
    dirs.extend(env.as_ref().and_then(|e| e.trace_dir.clone()));
    dirs.extend(env.as_ref().and_then(|e| e.out_dir.clone()));
    while let Some(dir) = dirs.pop() {
        for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                dirs.push(path);
            } else if path.file_name().is_some_and(|n| n == file.as_str()) {
                return Some(path);
            }
        }
    }
    None
}

fn pixels(frame: Option<&FrameImage>) -> Option<Vec<u8>> {
    frame.and_then(FrameImage::rgba).map(<[u8]>::to_vec)
}

fn trace_pixels(
    trace: &TraceReader,
    index: usize,
    after: bool,
) -> icedwright::Result<Option<Vec<u8>>> {
    let Some(step) = trace.steps().get(index) else {
        return Ok(None);
    };
    let blob = if after {
        step.frame_after
    } else {
        step.frame_before
    };
    let Some(blob) = blob else {
        return Ok(None);
    };
    let png = trace.frame(&blob)?;
    let scale = trace.meta().scale_factor.get();
    let image = FrameImage::decode_png(png.as_bytes(), scale).map_err(icedwright::Error::other)?;
    Ok(image.rgba().map(<[u8]>::to_vec))
}

fn open_headed(
    events: Vec<HeadedEvent>,
) -> icedwright::Result<(
    Harness<impl TestProgram<State = Studio, Message = Message>>,
    common::FakeHeaded,
)> {
    let headed = common::FakeHeaded {
        events,
        ..common::FakeHeaded::default()
    };
    let ui = common::studio(
        common::services(Vec::new(), common::no_app(), Some(headed.clone())),
        StartMode::Headed,
        common::DESKTOP,
    )?;
    Ok((ui, headed))
}

// milestone: Traces and studio
#[test]
fn step_mode_pauses_before_each_step_and_pause_stops_a_resumed_test() -> icedwright::Result {
    let script = [
        AtPause::StepOver,
        AtPause::StepInto,
        AtPause::StepOver,
        AtPause::Resume,
    ];
    let session = run_headed("pauses", ScriptedStudio::new(&script, 6))?;
    let kinds: Vec<&str> = session
        .events
        .iter()
        .map(|event| match event {
            HeadedEvent::Connected { .. } => "connected",
            HeadedEvent::Paused { .. } => "paused",
            HeadedEvent::Step { .. } => "step",
            HeadedEvent::Finished { .. } => "finished",
            _ => "other",
        })
        .collect();
    let steps = session.trace.steps().len();
    assert_eq!(kinds.iter().filter(|k| **k == "step").count(), steps);
    assert_eq!(kinds.first(), Some(&"connected"));
    assert_eq!(kinds.last(), Some(&"finished"));
    // Four pauses before resume, then none until the sixth step's acknowledgement asks for
    // one, after which the test pauses before its seventh step and the script resumes it.
    let before_seventh = kinds
        .iter()
        .enumerate()
        .filter(|(_, k)| **k == "step")
        .nth(5)
        .map(|(at, _)| at)
        .unwrap_or_default();
    assert_eq!(kinds.get(before_seventh + 1), Some(&"paused"), "{kinds:?}");
    assert_eq!(
        kinds.iter().filter(|k| **k == "paused").count(),
        5,
        "{kinds:?}"
    );
    for event in &session.events {
        if let HeadedEvent::Paused { at, .. } = event {
            assert!(at.label.is_some(), "a pause names the step it waits before");
            assert!(
                at.next
                    .as_deref()
                    .is_some_and(|n| n.contains("headed_frames.rs"))
            );
        }
    }
    // The same session in studio lists every step it ran.
    let (mut ui, _) = open_headed(session.events)?;
    expect(
        ui.get_by_role(role::List)
            .name("Steps")
            .get_by_role(role::ListItem),
    )
    .to_have_count(steps)?;
    Ok(())
}

// milestone: Traces and studio
#[test]
fn every_headed_frame_is_kept_and_matches_the_tests_own_trace() -> icedwright::Result {
    let session = run_headed("frames", ScriptedStudio::new(&[AtPause::Resume], 0))?;
    let steps = session.trace.steps().len();
    assert!(steps >= 8, "{steps} steps");
    let (mut ui, headed) = open_headed(session.events)?;
    expect(ui.get_by_role(role::Status).name("Passed").nth(0)).to_be_visible()?;
    assert_eq!(ui.state().headed().steps().len(), steps);
    let acks = headed
        .replies()
        .iter()
        .filter(|(_, reply)| *reply == HeadedReply::Ack)
        .count();
    assert_eq!(acks, steps, "studio acknowledged every step it was shown");

    // The test has ended; every step is still there to review, by key and by click.
    ui.keyboard().press(chord!(Home))?;
    for index in 0..steps {
        if index > 0 {
            ui.keyboard().press(chord!(ArrowDown))?;
        }
        let state = ui.state().headed();
        assert_eq!(state.viewer.selected, index);
        assert!(!state.follow, "stepping reviews instead of following");
        let step = &state.steps()[index];
        assert_eq!(
            pixels(step.frame_after.as_ref()),
            trace_pixels(&session.trace, index, true)?,
            "step {} keeps the frame after it was sent",
            index + 1
        );
        assert_eq!(
            pixels(step.frame_before.as_ref()),
            trace_pixels(&session.trace, index, false)?,
            "step {} keeps the frame before",
            index + 1
        );
        let mut viewer = state.viewer.clone();
        viewer.snapshot = SnapshotTab::After;
        assert_eq!(
            pixels(viewer.shown(state.steps()).after),
            trace_pixels(&session.trace, index, true)?,
            "step {} shows its own frame",
            index + 1
        );
    }
    let label = {
        let steps = ui.state().headed().steps();
        format!("2 {}", steps[1].label)
    };
    ui.get_by_role(role::ListItem)
        .name(label.as_str())
        .click()?;
    assert_eq!(ui.state().headed().viewer.selected, 1);
    ui.dispatch(Message::HeadedViewer(ViewerMessage::Snapshot(
        SnapshotTab::Action,
    )))?;
    expect(ui.get_by_role(role::Image).name("Snapshot"))
        .to_have_accessible_description("Step 2, as it was acted on")?;
    ui.get_by_role(role::Button).name("Back to live").click()?;
    assert!(ui.state().headed().follow);
    assert_eq!(ui.state().headed().viewer.selected, steps - 1);
    Ok(())
}

// milestone: Traces and studio
#[test]
fn a_paused_test_shows_its_next_target_and_answers_the_controls() -> icedwright::Result {
    let session = run_headed("controls", ScriptedStudio::new(&[AtPause::StepOver], 0))?;
    let paused_at = session
        .events
        .iter()
        .position(|e| matches!(e, HeadedEvent::Paused { .. }))
        .unwrap_or_default();
    let second_pause = session
        .events
        .iter()
        .enumerate()
        .filter(|(_, e)| matches!(e, HeadedEvent::Paused { .. }))
        .nth(1)
        .map(|(at, _)| at)
        .unwrap_or(paused_at);
    let events: Vec<HeadedEvent> = session.events.into_iter().take(second_pause + 1).collect();
    let (mut ui, headed) = open_headed(events)?;
    let status = ui.state().headed().shown().map(|t| t.status());
    assert_eq!(status, Some(HeadedStatus::Paused));
    expect(ui.get_by_role(role::Status).name(TextMatch::contains(
        "Paused before click role=button[name=\"Add\"]",
    )))
    .to_be_visible()?;
    let target = ui
        .state()
        .headed()
        .shown()
        .and_then(|t| t.paused.as_ref())
        .and_then(|p| p.target);
    assert!(
        target.is_some(),
        "the Add button is outlined on the live frame"
    );

    ui.get_by_role(role::Button).name("Step over").click()?;
    assert_eq!(
        headed.replies().last().map(|(_, r)| *r),
        Some(HeadedReply::Continue)
    );
    ui.dispatch(Message::Headed(HeadedEvent::Paused {
        connection: ConnectionId(0),
        at: icedwright_studio::headed::PausedAt {
            next: None,
            label: None,
            locator: None,
            target: None,
            depth: 0,
        },
    }))?;
    ui.keyboard().press(chord!(F11))?;
    assert_eq!(
        headed.replies().last().map(|(_, r)| *r),
        Some(HeadedReply::StepInto)
    );
    ui.dispatch(Message::HeadedViewer(ViewerMessage::Select(0)))?;
    assert!(!ui.state().headed().follow);
    Ok(())
}
