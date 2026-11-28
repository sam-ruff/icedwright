//! Headed mode against a stand-in for studio's headed socket: every step arrives with its
//! frame, step mode waits for Continue before each step, pacing comes from studio's
//! acknowledgements, and the trace is the same as a headless run's.

#![cfg(unix)]

use std::io::{Read as _, Write as _};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::time::Duration;

use iced::widget::{button, column, text};
use iced::{Element, Theme};
use icedwright::prelude::*;
use icedwright::{Headed, HeadedLink};
use icedwright_protocol::{FrameKind, HEADER_LEN, WireFrame};
use icedwright_trace::{TraceConfig, TraceMode, TraceReader};

#[derive(Debug, Clone)]
enum Message {
    Add,
}

fn update(value: &mut u32, Message::Add: Message) {
    *value += 1;
}

fn view(value: &u32) -> Element<'_, Message> {
    column![
        text(value.to_string()),
        button("Add").on_press(Message::Add)
    ]
    .into()
}

fn program() -> impl TestProgram<State = u32, Message = Message> {
    iced::application(u32::default, update, view).theme(Theme::Light)
}

fn read_frame(stream: &mut UnixStream) -> Option<WireFrame> {
    let mut header = [0; HEADER_LEN];
    stream.read_exact(&mut header).ok()?;
    let (kind, length) = WireFrame::decode_header(header).ok()?;
    let mut payload = vec![0; length];
    stream.read_exact(&mut payload).ok()?;
    Some(WireFrame { kind, payload })
}

fn reply(stream: &mut UnixStream, kind: &str) -> std::io::Result<()> {
    let json = format!("{{\"type\":\"{kind}\"}}").into_bytes();
    let bytes = WireFrame::json(json)
        .encode()
        .map_err(std::io::Error::other)?;
    stream.write_all(&bytes)
}

/// What the stand-in studio saw: each message's type, with `+png` after a step whose frame
/// followed, and the hello message itself.
#[derive(Debug, Default)]
struct Seen {
    log: Vec<String>,
    hello: Option<serde_json::Value>,
}

/// Accepts one headed test and answers it as studio does: `continue` to a pause, `ack` to a
/// step, until the test finishes.
fn stand_in_studio(listener: UnixListener) -> std::thread::JoinHandle<std::io::Result<Seen>> {
    std::thread::spawn(move || answer(&listener))
}

fn answer(listener: &UnixListener) -> std::io::Result<Seen> {
    let mut seen = Seen::default();
    let (mut stream, _) = listener.accept()?;
    while let Some(frame) = read_frame(&mut stream) {
        if frame.kind != FrameKind::Json {
            seen.log.push("a frame with no step before it".to_owned());
            break;
        }
        let message: serde_json::Value = serde_json::from_slice(&frame.payload)?;
        let kind = message["type"].as_str().unwrap_or_default().to_owned();
        match kind.as_str() {
            "hello" => seen.hello = Some(message),
            "paused" => {
                reply(&mut stream, "continue")?;
                seen.log.push(kind);
            }
            "step" => {
                let png = if message["frame"] == true {
                    read_frame(&mut stream)
                        .filter(|png| png.kind == FrameKind::Binary)
                        .filter(|png| png.payload.starts_with(b"\x89PNG"))
                        .map(|_| "step+png")
                        .unwrap_or("step with a bad frame")
                } else {
                    "step"
                };
                seen.log.push(png.to_owned());
                reply(&mut stream, "ack")?;
            }
            "finished" => {
                seen.log.push(kind);
                break;
            }
            _ => seen.log.push(kind),
        }
    }
    Ok(seen)
}

fn socket(name: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("iw-headed-{}-{name}.sock", std::process::id()));
    let _ = std::fs::remove_file(&path);
    path
}

// milestone: Traces and studio
#[test]
fn step_mode_pauses_before_every_step_and_streams_each_frame() -> icedwright::Result {
    let path = socket("step");
    let studio = stand_in_studio(UnixListener::bind(&path)?);
    let mut h = Harness::builder(program())
        .headed(Headed::Step)
        .headed_socket(&path)
        .trace(TraceConfig::new().mode(TraceMode::Off))
        .build()?;
    h.get_by_text("Add").click()?;
    h.get_by_text("Add").click()?;
    expect(h.get_by_text("2")).to_be_visible()?;
    drop(h);
    let seen = studio.join().unwrap()?;
    let _ = std::fs::remove_file(&path);
    let hello = seen.hello.unwrap();
    assert_eq!(hello["step_mode"], true);
    assert_eq!(
        seen.log,
        [
            "paused", "step+png", "paused", "step+png", "paused", "step+png", "finished"
        ]
    );
    Ok(())
}

/// Runs the same steps, headed in slow motion on `socket` when given, writing an `always`
/// trace under `dir`.
fn run(dir: &std::path::Path, socket: Option<&std::path::Path>) -> icedwright::Result<PathBuf> {
    let _ = std::fs::remove_dir_all(dir);
    let mut builder =
        Harness::builder(program()).trace(TraceConfig::new().mode(TraceMode::Always).out_dir(dir));
    if let Some(socket) = socket {
        builder = builder
            .headed(Headed::Watch)
            .slow_mo(Duration::from_millis(250))
            .headed_socket(socket);
    }
    let mut h = builder.build()?;
    h.get_by_text("Add").click()?;
    h.advance(icedwright::time::VirtualDuration::from_millis(250))?;
    expect(h.get_by_text("1")).to_be_visible()?;
    drop(h);
    let mut found = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(next) = stack.pop() {
        for entry in std::fs::read_dir(next)?.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|e| e == "iwtrace") {
                found.push(path);
            }
        }
    }
    assert_eq!(found.len(), 1, "{found:?}");
    Ok(found.remove(0))
}

// milestone: Traces and studio
#[test]
fn a_headed_run_in_slow_motion_traces_the_same_as_a_headless_one() -> icedwright::Result {
    let root = std::env::temp_dir().join(format!("iw-headed-trace-{}", std::process::id()));
    let headless = run(&root.join("headless"), None)?;

    let path = socket("slow");
    let studio = stand_in_studio(UnixListener::bind(&path)?);
    let headed = run(&root.join("headed"), Some(&path))?;
    let seen = studio.join().unwrap()?;
    let _ = std::fs::remove_file(&path);
    let hello = seen.hello.unwrap();
    assert_eq!(hello["step_mode"], false);
    assert_eq!(hello["slow_mo_ms"], 250);
    assert_eq!(seen.log.first().map(String::as_str), Some("step+png"));
    assert_eq!(seen.log.last().map(String::as_str), Some("finished"));
    assert!(
        !seen.log.iter().any(|kind| kind == "paused"),
        "{:?}",
        seen.log
    );

    let a = TraceReader::open(&headless)?;
    let b = TraceReader::open(&headed)?;
    assert_eq!(icedwright_trace::compare(&a, &b)?, None);
    let _ = std::fs::remove_dir_all(&root);
    Ok(())
}

/// A link that is already closed.
struct Gone;

impl HeadedLink for Gone {
    fn send(&mut self, _: &[u8]) -> std::io::Result<()> {
        Err(std::io::Error::from(std::io::ErrorKind::BrokenPipe))
    }

    fn receive(&mut self) -> std::io::Result<Vec<u8>> {
        Err(std::io::Error::from(std::io::ErrorKind::BrokenPipe))
    }
}

// milestone: Traces and studio
#[test]
fn with_no_studio_the_test_runs_headless() -> icedwright::Result {
    let mut gone = Harness::builder(program())
        .headed(Headed::Step)
        .headed_link(Gone)
        .build()?;
    gone.get_by_text("Add").click()?;
    expect(gone.get_by_text("1")).to_be_visible()?;

    let mut nobody = Harness::builder(program())
        .headed(Headed::Step)
        .headed_socket(socket("nobody"))
        .build()?;
    nobody.get_by_text("Add").click()?;
    expect(nobody.get_by_text("1")).to_be_visible()
}
