//! Headed mode, the harness's side: the test keeps running headlessly on virtual time and
//! streams each step and its frame to studio's headed socket. Pacing comes from studio's
//! answers, never from a delay: after every step the harness waits for studio's `ack`, which
//! studio holds back for the slow-motion time, and in step mode it waits for `continue` or
//! `run` before every step.

use std::fmt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use icedwright_protocol::{FrameKind, HEADER_LEN, WireFrame};
use icedwright_trace::Step;
use serde::{Deserialize, Serialize};

/// Whether a test shows itself in studio as it runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum Headed {
    /// Headless only.
    #[default]
    Off,
    /// Streams every step to studio.
    Watch,
    /// Streams every step and waits for studio's Continue before each one.
    Step,
}

impl Headed {
    /// Reads `ICEDWRIGHT_HEADED`: `1`, `on` or `true` to watch, `step` to pause before every
    /// step, `0`, `off` or `false` for neither.
    pub(crate) fn parse(value: &str) -> Option<Self> {
        match value {
            "1" | "on" | "true" => Some(Self::Watch),
            "step" => Some(Self::Step),
            "0" | "off" | "false" => Some(Self::Off),
            _ => None,
        }
    }
}

/// The connection to studio, behind a trait so the pacing can be tested without a socket.
#[cfg_attr(test, mockall::automock)]
pub trait HeadedLink {
    /// Sends encoded frames.
    fn send(&mut self, bytes: &[u8]) -> std::io::Result<()>;
    /// Blocks until studio's next answer arrives and returns its JSON.
    fn receive(&mut self) -> std::io::Result<Vec<u8>>;
}

/// What the harness sends, in studio's `HeadedMessage` shape.
#[derive(Debug, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Outgoing<'a> {
    Hello {
        test: &'a str,
        step_mode: bool,
        slow_mo_ms: Option<u64>,
        scale: f32,
    },
    Paused {
        next: Option<&'a str>,
    },
    Step {
        step: &'a Step,
        frame: bool,
    },
    Finished {
        failure: Option<&'a str>,
    },
}

/// What studio answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Reply {
    Continue,
    Run,
    Ack,
}

fn encode(message: &Outgoing<'_>, png: Option<&[u8]>) -> std::io::Result<Vec<u8>> {
    let json = serde_json::to_vec(message).map_err(std::io::Error::other)?;
    let mut bytes = WireFrame::json(json)
        .encode()
        .map_err(std::io::Error::other)?;
    if let Some(png) = png {
        let frame = WireFrame::binary(png.to_vec())
            .encode()
            .map_err(std::io::Error::other)?;
        bytes.extend(frame);
    }
    Ok(bytes)
}

/// A test's headed connection. Any failure on the link closes it with one line on stderr,
/// and the test carries on headless.
pub(crate) struct HeadedSession {
    link: Option<Box<dyn HeadedLink>>,
    step_mode: bool,
}

impl fmt::Debug for HeadedSession {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HeadedSession")
            .field("connected", &self.link.is_some())
            .field("step_mode", &self.step_mode)
            .finish()
    }
}

/// How a session starts.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Hello<'a> {
    pub(crate) test: &'a str,
    pub(crate) mode: Headed,
    pub(crate) slow_mo: Option<Duration>,
    pub(crate) scale: f32,
}

impl HeadedSession {
    /// Greets studio over `link`; `None` if the greeting fails or the mode is off.
    pub(crate) fn start(link: Box<dyn HeadedLink>, hello: Hello<'_>) -> Option<Self> {
        if hello.mode == Headed::Off {
            return None;
        }
        let mut session = Self {
            link: Some(link),
            step_mode: hello.mode == Headed::Step,
        };
        let slow_mo_ms = hello
            .slow_mo
            .map(|d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX));
        session.send(
            &Outgoing::Hello {
                test: hello.test,
                step_mode: session.step_mode,
                slow_mo_ms,
                scale: hello.scale,
            },
            None,
        );
        session.link.is_some().then_some(session)
    }

    pub(crate) fn connected(&self) -> bool {
        self.link.is_some()
    }

    fn close(&mut self, error: &std::io::Error) {
        if self.link.take().is_some() {
            eprintln!("icedwright: the headed link to studio closed ({error}); running headless");
        }
    }

    fn send(&mut self, message: &Outgoing<'_>, png: Option<&[u8]>) {
        let Some(link) = self.link.as_mut() else {
            return;
        };
        if let Err(error) = encode(message, png).and_then(|bytes| link.send(&bytes)) {
            self.close(&error);
        }
    }

    /// Waits for one of `wanted`, ignoring any other answer.
    fn wait_for(&mut self, wanted: &[Reply]) -> Option<Reply> {
        loop {
            let link = self.link.as_mut()?;
            let answer = link.receive().and_then(|json| {
                serde_json::from_slice::<Reply>(&json).map_err(std::io::Error::other)
            });
            match answer {
                Ok(reply) if wanted.contains(&reply) => return Some(reply),
                Ok(_) => {}
                Err(error) => {
                    self.close(&error);
                    return None;
                }
            }
        }
    }

    /// In step mode, tells studio the test is paused and waits for Continue or Run. Returns
    /// whether it waited, since a person may have held the test for any length of time.
    pub(crate) fn pause(&mut self, next: Option<&str>) -> bool {
        if !self.step_mode || self.link.is_none() {
            return false;
        }
        self.send(&Outgoing::Paused { next }, None);
        if self.wait_for(&[Reply::Continue, Reply::Run]) == Some(Reply::Run) {
            self.step_mode = false;
        }
        true
    }

    /// Sends a step and its frame, then waits for studio to acknowledge it.
    pub(crate) fn step(&mut self, step: &Step, png: Option<&[u8]>) {
        self.send(
            &Outgoing::Step {
                step,
                frame: png.is_some(),
            },
            png,
        );
        let _ = self.wait_for(&[Reply::Ack]);
    }

    /// Tells studio the test ended.
    pub(crate) fn finish(mut self, failure: Option<&str>) {
        self.send(&Outgoing::Finished { failure }, None);
    }
}

/// Studio's headed socket under a runtime directory.
pub(crate) fn socket_in(runtime_dir: &Path) -> PathBuf {
    runtime_dir.join("icedwright").join("studio.sock")
}

/// Studio's headed socket, over a Unix stream.
#[cfg(unix)]
struct UnixLink {
    stream: std::os::unix::net::UnixStream,
}

#[cfg(unix)]
impl HeadedLink for UnixLink {
    fn send(&mut self, bytes: &[u8]) -> std::io::Result<()> {
        use std::io::Write as _;
        self.stream.write_all(bytes)
    }

    fn receive(&mut self) -> std::io::Result<Vec<u8>> {
        use std::io::Read as _;
        let mut header = [0; HEADER_LEN];
        self.stream.read_exact(&mut header)?;
        let (kind, length) = WireFrame::decode_header(header).map_err(std::io::Error::other)?;
        let mut payload = vec![0; length];
        self.stream.read_exact(&mut payload)?;
        if kind != FrameKind::Json {
            return Err(std::io::Error::other("studio sent a binary frame"));
        }
        Ok(payload)
    }
}

/// Connects to the socket at `path`, saying in one line why not when nothing listens.
pub(crate) fn connect(path: &Path) -> Option<Box<dyn HeadedLink>> {
    #[cfg(unix)]
    {
        match std::os::unix::net::UnixStream::connect(path) {
            Ok(stream) => Some(Box::new(UnixLink { stream })),
            Err(error) => {
                eprintln!(
                    "icedwright: headed mode found no studio on {} ({error}); start `icedwright-studio headed` first. Running headless",
                    path.display()
                );
                None
            }
        }
    }
    #[cfg(not(unix))]
    {
        eprintln!(
            "icedwright: headed mode needs a Unix socket, which {} is not on this platform; running headless",
            path.display()
        );
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use icedwright_trace::{
        RealSpan, SourceLocation, StepKind, StepOutcome, TraceConfig, TraceMeta, TraceStart,
        TraceWriter,
    };
    use icedwright_types::{ScaleFactor, VirtualDuration};
    use mockall::Sequence;

    fn json(reply: &str) -> std::io::Result<Vec<u8>> {
        Ok(format!("{{\"type\":\"{reply}\"}}").into_bytes())
    }

    fn step() -> Step {
        let meta = TraceMeta {
            test: "t".to_owned(),
            crate_name: "c".to_owned(),
            iced_version: "0.14".to_owned(),
            windows: Vec::new(),
            theme: None,
            scale_factor: ScaleFactor::ONE,
            failure: None,
        };
        let start = TraceStart {
            boot: None,
            tree: String::new(),
            frame: None,
        };
        let mut writer = TraceWriter::new(meta, &TraceConfig::new(), start);
        let location = SourceLocation {
            file: "tests/ui.rs".to_owned(),
            line: 3,
            column: 5,
        };
        let kind = StepKind::Advance {
            by: VirtualDuration::from_secs(1),
        };
        let _ = writer
            .begin_step(kind, location, VirtualDuration::ZERO)
            .end(
                StepOutcome::Passed,
                VirtualDuration::from_secs(1),
                RealSpan {
                    start: Duration::ZERO,
                    end: Duration::ZERO,
                },
            );
        writer.last_step().cloned().unwrap()
    }

    fn hello(mode: Headed) -> Hello<'static> {
        Hello {
            test: "ui::adds",
            mode,
            slow_mo: Some(Duration::from_millis(250)),
            scale: 1.0,
        }
    }

    /// The JSON frames in `bytes`, decoded.
    fn messages(bytes: &[u8]) -> Vec<serde_json::Value> {
        let mut rest = bytes;
        let mut out = Vec::new();
        while let Some((frame, used)) = WireFrame::decode(rest).unwrap() {
            if frame.kind == FrameKind::Json {
                out.push(serde_json::from_slice(&frame.payload).unwrap());
            }
            rest = rest.get(used..).unwrap();
        }
        out
    }

    #[test]
    fn hello_carries_step_mode_and_slow_motion() {
        let mut link = MockHeadedLink::new();
        link.expect_send()
            .withf(|bytes| {
                let sent = messages(bytes);
                sent.len() == 1
                    && sent[0]["type"] == "hello"
                    && sent[0]["test"] == "ui::adds"
                    && sent[0]["step_mode"] == true
                    && sent[0]["slow_mo_ms"] == 250
            })
            .times(1)
            .returning(|_| Ok(()));
        let session = HeadedSession::start(Box::new(link), hello(Headed::Step));
        assert!(session.is_some_and(|s| s.connected()));
    }

    #[test]
    fn off_never_touches_the_link() {
        let link = MockHeadedLink::new();
        assert!(HeadedSession::start(Box::new(link), hello(Headed::Off)).is_none());
    }

    #[test]
    fn step_mode_waits_for_continue_and_run_ends_the_pauses() {
        let mut link = MockHeadedLink::new();
        let mut order = Sequence::new();
        link.expect_send()
            .times(1)
            .in_sequence(&mut order)
            .returning(|_| Ok(()));
        link.expect_send()
            .withf(|bytes| messages(bytes)[0]["type"] == "paused")
            .times(1)
            .in_sequence(&mut order)
            .returning(|_| Ok(()));
        link.expect_receive()
            .times(1)
            .in_sequence(&mut order)
            .returning(|| json("ack"));
        link.expect_receive()
            .times(1)
            .in_sequence(&mut order)
            .returning(|| json("continue"));
        link.expect_send()
            .withf(|bytes| messages(bytes)[0]["type"] == "paused")
            .times(1)
            .in_sequence(&mut order)
            .returning(|_| Ok(()));
        link.expect_receive()
            .times(1)
            .in_sequence(&mut order)
            .returning(|| json("run"));
        let mut session = HeadedSession::start(Box::new(link), hello(Headed::Step)).unwrap();
        assert!(
            session.pause(Some("tests/ui.rs:3")),
            "the first pause waits"
        );
        assert!(session.pause(None), "the second pause waits for run");
        assert!(!session.pause(None), "after run nothing pauses");
    }

    #[test]
    fn watch_mode_never_pauses() {
        let mut link = MockHeadedLink::new();
        link.expect_send().times(1).returning(|_| Ok(()));
        let mut session = HeadedSession::start(Box::new(link), hello(Headed::Watch)).unwrap();
        assert!(!session.pause(None));
    }

    #[test]
    fn a_step_and_its_frame_wait_for_the_acknowledgement() {
        let step = step();
        let mut link = MockHeadedLink::new();
        let mut order = Sequence::new();
        link.expect_send()
            .times(1)
            .in_sequence(&mut order)
            .returning(|_| Ok(()));
        link.expect_send()
            .withf(|bytes| {
                let mut kinds = Vec::new();
                let mut rest = bytes;
                while let Some((frame, used)) = WireFrame::decode(rest).unwrap() {
                    kinds.push((frame.kind, frame.payload));
                    rest = rest.get(used..).unwrap();
                }
                let [(FrameKind::Json, json), (FrameKind::Binary, png)] = kinds.as_slice() else {
                    return false;
                };
                let message: serde_json::Value = serde_json::from_slice(json).unwrap();
                message["type"] == "step" && message["frame"] == true && png == b"png"
            })
            .times(1)
            .in_sequence(&mut order)
            .returning(|_| Ok(()));
        link.expect_receive()
            .times(1)
            .in_sequence(&mut order)
            .returning(|| json("ack"));
        let mut session = HeadedSession::start(Box::new(link), hello(Headed::Watch)).unwrap();
        session.step(&step, Some(b"png"));
        assert!(session.connected());
    }

    #[test]
    fn a_closed_link_falls_back_to_headless() {
        let step = step();
        let mut link = MockHeadedLink::new();
        link.expect_send().times(1).returning(|_| Ok(()));
        link.expect_send()
            .times(1)
            .returning(|_| Err(std::io::Error::from(std::io::ErrorKind::BrokenPipe)));
        let mut session = HeadedSession::start(Box::new(link), hello(Headed::Step)).unwrap();
        session.step(&step, None);
        assert!(!session.connected());
        assert!(!session.pause(None), "a closed link never pauses");
        session.step(&step, None);
        session.finish(None);
    }

    #[test]
    fn a_failed_greeting_runs_headless() {
        let mut link = MockHeadedLink::new();
        link.expect_send()
            .returning(|_| Err(std::io::Error::from(std::io::ErrorKind::ConnectionRefused)));
        assert!(HeadedSession::start(Box::new(link), hello(Headed::Watch)).is_none());
    }

    #[test]
    fn studio_going_away_while_paused_carries_on() {
        let mut link = MockHeadedLink::new();
        link.expect_send().returning(|_| Ok(()));
        link.expect_receive()
            .times(1)
            .returning(|| Err(std::io::Error::from(std::io::ErrorKind::UnexpectedEof)));
        let mut session = HeadedSession::start(Box::new(link), hello(Headed::Step)).unwrap();
        assert!(session.pause(None));
        assert!(!session.connected());
    }

    #[test]
    fn the_environment_names_three_modes() {
        assert_eq!(Headed::parse("1"), Some(Headed::Watch));
        assert_eq!(Headed::parse("step"), Some(Headed::Step));
        assert_eq!(Headed::parse("off"), Some(Headed::Off));
        assert_eq!(Headed::parse("sometimes"), None);
    }

    #[test]
    fn the_socket_lives_under_the_runtime_directory() {
        assert_eq!(
            socket_in(Path::new("/run/user/1000")),
            PathBuf::from("/run/user/1000/icedwright/studio.sock")
        );
    }
}
