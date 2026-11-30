//! Headed mode, studio's side: a test keeps running headlessly in its harness and streams each
//! step and its frame to studio over a local socket, framed as `icedwright-protocol` frames
//! with the message set below. Studio answers `continue`, `step_into` and `run` in step mode,
//! and acknowledges each frame after the slow-motion delay when one is set, or with `pause` to
//! stop a running test before its next step.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use futures::future::BoxFuture;
use futures::stream::BoxStream;
use futures::{FutureExt as _, StreamExt as _};
use icedwright_protocol::{FrameKind, WireFrame};
use icedwright_semantics::{SemanticTree, yaml};
use icedwright_trace::{Step, StepKind};
use serde::{Deserialize, Serialize};
use tokio::io::AsyncWriteExt as _;
use tokio::sync::Mutex;

use crate::error::StudioError;
use crate::frame::FrameImage;
use crate::model::{StepModel, step_label};
use icedwright_types::Rect;

/// The headed socket's file name under `$XDG_RUNTIME_DIR/icedwright/`.
pub const SOCKET: &str = "studio.sock";

/// What a headed test sends.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum HeadedMessage {
    /// The first message on a connection.
    Hello {
        /// The test's path.
        test: String,
        /// Whether the test waits for `continue` before every step.
        step_mode: bool,
        /// How long each frame stays up before studio acknowledges it.
        #[serde(default)]
        slow_mo_ms: Option<u64>,
        /// Physical pixels per logical pixel in the frames.
        #[serde(default = "one")]
        scale: f32,
        /// Whether a binary frame holding the PNG at boot follows.
        #[serde(default)]
        frame: bool,
        /// The tree at boot, as trace YAML.
        #[serde(default)]
        tree: Option<String>,
    },
    /// The test is waiting for `continue`, `step_into` or `run` before its next step.
    Paused {
        /// Where the next step is, as `file:line`, when the test knows.
        #[serde(default)]
        next: Option<String>,
        /// What the next step will do.
        #[serde(default)]
        kind: Option<StepKind>,
        /// 0 for a step the test called itself, more for a step inside one.
        #[serde(default)]
        depth: u32,
    },
    /// A step ended. With `frame`, a binary frame holding its PNG follows.
    Step {
        /// The step record.
        step: Box<Step>,
        /// Whether a PNG follows.
        frame: bool,
        /// The tree after the step, as trace YAML, when it changed.
        #[serde(default)]
        tree: Option<String>,
    },
    /// The test ended.
    Finished {
        /// Its failure message, if it failed.
        #[serde(default)]
        failure: Option<String>,
    },
}

const fn one() -> f32 {
    1.0
}

impl HeadedMessage {
    /// Whether a binary frame holding a PNG follows this message.
    #[must_use]
    pub fn carries_frame(&self) -> bool {
        match self {
            HeadedMessage::Hello { frame, .. } | HeadedMessage::Step { frame, .. } => *frame,
            HeadedMessage::Paused { .. } | HeadedMessage::Finished { .. } => false,
        }
    }
}

/// What studio answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum HeadedReply {
    /// Runs the next step the test called, then pauses again: step over.
    Continue,
    /// Pauses before the next step at any depth, nested steps included: step into.
    StepInto,
    /// Runs on without pausing.
    Run,
    /// The last frame has been shown.
    Ack,
    /// The last frame has been shown; pause before the next step.
    Pause,
}

/// One connected test.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ConnectionId(pub u32);

/// What the listener tells studio.
#[derive(Debug, Clone)]
pub enum HeadedEvent {
    /// The socket is open and tests can connect to it.
    Listening(PathBuf),
    /// A test connected.
    Connected {
        /// Its connection.
        connection: ConnectionId,
        /// Its path.
        test: String,
        /// Whether it waits before every step.
        step_mode: bool,
        /// How long to show each frame.
        slow_mo: Option<Duration>,
        /// What the app showed at boot, the first step's frame before.
        frame: Option<FrameImage>,
        /// The tree at boot.
        tree: Arc<SemanticTree>,
    },
    /// The test waits before its next step.
    Paused {
        /// Its connection.
        connection: ConnectionId,
        /// Where it waits and what comes next.
        at: PausedAt,
    },
    /// A step ended, with the tree and frame it left, carried forward from the step before
    /// when it changed neither.
    Step {
        /// Its connection.
        connection: ConnectionId,
        /// The step, ready to show.
        step: Box<StepModel>,
    },
    /// The test ended.
    Finished {
        /// Its connection.
        connection: ConnectionId,
        /// Its failure, if any.
        failure: Option<String>,
    },
    /// The connection closed.
    Closed {
        /// Its connection.
        connection: ConnectionId,
    },
    /// The listener could not start or stopped.
    Failed(StudioError),
}

/// Where a paused test waits.
#[derive(Debug, Clone, PartialEq)]
pub struct PausedAt {
    /// Where the next step is, as `file:line`, when known.
    pub next: Option<String>,
    /// What the next step will do, in one line, when known.
    pub label: Option<String>,
    /// The locator the next step names, when it names one.
    pub locator: Option<String>,
    /// The node that locator finds now, outlined on the live frame.
    pub target: Option<Rect>,
    /// How deep the next step is nested: 0 for a step the test called itself.
    pub depth: u32,
}

impl PausedAt {
    /// What the pause is before, for the status line.
    #[must_use]
    pub fn describe(&self) -> String {
        let inside = if self.depth > 0 {
            "inside the step, "
        } else {
            ""
        };
        match (&self.label, &self.next) {
            (Some(label), Some(next)) => format!("Paused {inside}before {label} at {next}"),
            (Some(label), None) => format!("Paused {inside}before {label}"),
            (None, Some(next)) => format!("Paused {inside}before {next}"),
            (None, None) => "Paused".to_owned(),
        }
    }
}

/// What one connection has shown so far, so a step that changed nothing carries the tree and
/// frame before it, and pauses can resolve their next target.
#[derive(Debug, Clone)]
pub struct Connection {
    /// Physical pixels per logical pixel in the frames.
    pub scale: f32,
    /// The latest tree.
    pub tree: Arc<SemanticTree>,
    /// The latest frame.
    pub frame: Option<FrameImage>,
}

impl Default for Connection {
    fn default() -> Self {
        Self {
            scale: 1.0,
            tree: Arc::new(SemanticTree::default()),
            frame: None,
        }
    }
}

/// Accepts headed tests.
#[cfg_attr(test, mockall::automock)]
pub trait HeadedListener: Send + Sync {
    /// Starts listening; every event from every test that connects.
    fn listen(&self) -> BoxStream<'static, HeadedEvent>;
    /// Sends `reply` to one test.
    fn reply(
        &self,
        connection: ConnectionId,
        reply: HeadedReply,
    ) -> BoxFuture<'static, Result<(), StudioError>>;
}

/// One message as it arrived, with the PNG that followed it when it carried one.
#[derive(Debug, Clone, PartialEq)]
pub struct Incoming {
    /// The message.
    pub message: HeadedMessage,
    /// The PNG.
    pub png: Option<Vec<u8>>,
}

impl Incoming {
    /// A message without a frame.
    #[must_use]
    pub fn bare(message: HeadedMessage) -> Self {
        Self { message, png: None }
    }
}

/// The frames of one connection, as bytes arrive in any chunks.
#[derive(Debug, Default)]
pub struct HeadedDecoder {
    buffer: Vec<u8>,
    awaiting_png: Option<HeadedMessage>,
}

fn bad(reason: impl std::fmt::Display) -> StudioError {
    StudioError::Headed(format!("a headed test sent a bad frame: {reason}"))
}

impl HeadedDecoder {
    /// Takes `bytes` and returns every message they complete.
    pub fn push(&mut self, bytes: &[u8]) -> Result<Vec<Incoming>, StudioError> {
        self.buffer.extend_from_slice(bytes);
        let mut out = Vec::new();
        loop {
            let Some((frame, used)) = WireFrame::decode(&self.buffer).map_err(bad)? else {
                return Ok(out);
            };
            self.buffer.drain(..used);
            match (frame.kind, self.awaiting_png.take()) {
                (FrameKind::Binary, Some(message)) => out.push(Incoming {
                    message,
                    png: Some(frame.payload),
                }),
                (FrameKind::Binary, None) => {
                    return Err(bad("a frame with no message before it"));
                }
                (FrameKind::Json, Some(_)) => return Err(bad("a message's frame is missing")),
                (FrameKind::Json, None) => {
                    let message: HeadedMessage =
                        serde_json::from_slice(&frame.payload).map_err(bad)?;
                    if message.carries_frame() {
                        self.awaiting_png = Some(message);
                    } else {
                        out.push(Incoming::bare(message));
                    }
                }
            }
        }
    }
}

/// The bytes of one message, and of its PNG when it carries one.
pub fn encode(message: &HeadedMessage, png: Option<&[u8]>) -> Result<Vec<u8>, StudioError> {
    let json = serde_json::to_vec(message).map_err(bad)?;
    let mut bytes = WireFrame::json(json).encode().map_err(bad)?;
    if let Some(png) = png {
        bytes.extend(WireFrame::binary(png.to_vec()).encode().map_err(bad)?);
    }
    Ok(bytes)
}

/// Turns what one connection sent into studio's events: frames decoded, trees parsed and each
/// step built once here, off studio's update, with `state` carrying what came before.
#[must_use]
pub fn events(
    connection: ConnectionId,
    incoming: Vec<Incoming>,
    state: &mut Connection,
) -> Vec<HeadedEvent> {
    incoming
        .into_iter()
        .map(|Incoming { message, png }| match message {
            HeadedMessage::Hello {
                test,
                step_mode,
                slow_mo_ms,
                scale,
                tree,
                ..
            } => {
                state.scale = scale;
                state.frame = png.and_then(|png| FrameImage::decode_png(&png, scale).ok());
                if let Some(tree) = tree.as_deref().and_then(parse_tree) {
                    state.tree = tree;
                }
                HeadedEvent::Connected {
                    connection,
                    test,
                    step_mode,
                    slow_mo: slow_mo_ms.map(Duration::from_millis),
                    frame: state.frame.clone(),
                    tree: Arc::clone(&state.tree),
                }
            }
            HeadedMessage::Paused { next, kind, depth } => {
                let locator = kind.as_ref().and_then(next_locator);
                let target = locator
                    .as_deref()
                    .and_then(|locator| resolve_bounds(&state.tree, locator));
                HeadedEvent::Paused {
                    connection,
                    at: PausedAt {
                        next,
                        label: kind.as_ref().map(step_label),
                        locator,
                        target,
                        depth,
                    },
                }
            }
            HeadedMessage::Finished { failure } => HeadedEvent::Finished {
                connection,
                failure,
            },
            HeadedMessage::Step { step, tree, .. } => {
                let tree_before = Arc::clone(&state.tree);
                if let Some(tree) = tree.as_deref().and_then(parse_tree) {
                    state.tree = tree;
                }
                let frame_before = state.frame.clone();
                if let Some(frame) =
                    png.and_then(|png| FrameImage::decode_png(&png, state.scale).ok())
                {
                    state.frame = Some(frame);
                }
                let model = StepModel::new(
                    *step,
                    (tree_before, Arc::clone(&state.tree)),
                    (frame_before, state.frame.clone()),
                    None,
                );
                HeadedEvent::Step {
                    connection,
                    step: Box::new(model),
                }
            }
        })
        .collect()
}

/// The locator a step names, as canonical text.
fn next_locator(kind: &StepKind) -> Option<String> {
    match kind {
        StepKind::Action {
            locator: Some(locator),
            ..
        } => Some(locator.as_str().to_owned()),
        StepKind::Expect { subject, .. } => Some(subject.as_str().to_owned()),
        _ => None,
    }
}

/// The bounds of the one node `locator` finds in `tree`.
fn resolve_bounds(tree: &SemanticTree, locator: &str) -> Option<Rect> {
    let parsed: icedwright_locator::Locator = locator.parse().ok()?;
    let id = icedwright_locator::resolve(tree, &parsed).ok()?;
    let bounds = tree.get(id)?.bounds;
    (bounds.width > 0.0 && bounds.height > 0.0).then_some(bounds)
}

/// A tree from trace YAML; one that does not parse is left out, as a trace's would be.
fn parse_tree(text: &str) -> Option<Arc<SemanticTree>> {
    yaml::read(text).ok().map(Arc::new)
}

#[cfg(unix)]
type Listener = tokio::net::UnixListener;
#[cfg(unix)]
type Writer = tokio::net::unix::OwnedWriteHalf;
/// Nothing listens here until the named-pipe transport exists, so no test ever connects.
#[cfg(not(unix))]
type Listener = std::convert::Infallible;
#[cfg(not(unix))]
type Writer = tokio::io::Sink;

type Writers = Arc<Mutex<BTreeMap<ConnectionId, Writer>>>;

/// Listens on the headed socket.
#[derive(Debug, Clone)]
pub struct SocketHeadedListener {
    path: Option<PathBuf>,
    writers: Writers,
}

impl SocketHeadedListener {
    /// A listener for the socket at `path`; `None` when `XDG_RUNTIME_DIR` is not set.
    #[must_use]
    pub fn new(path: Option<PathBuf>) -> Self {
        Self {
            path,
            writers: Arc::default(),
        }
    }
}

impl HeadedListener for SocketHeadedListener {
    fn listen(&self) -> BoxStream<'static, HeadedEvent> {
        let path = self.path.clone();
        let writers = Arc::clone(&self.writers);
        let (sender, receiver) = futures::channel::mpsc::unbounded();
        let start = async move {
            let Some(path) = path else {
                let _ = sender.unbounded_send(HeadedEvent::Failed(StudioError::Headed(
                    "XDG_RUNTIME_DIR is not set, so there is no headed socket. Set it and retry."
                        .to_owned(),
                )));
                return;
            };
            if let Err(error) = check_socket_path(&path) {
                let _ = sender.unbounded_send(HeadedEvent::Failed(error));
                return;
            }
            match bind(&path).await {
                Ok(listener) => {
                    let _ = sender.unbounded_send(HeadedEvent::Listening(path));
                    tokio::spawn(accept(listener, sender, writers));
                }
                Err(error) => {
                    let _ = sender.unbounded_send(HeadedEvent::Failed(StudioError::Headed(
                        format!("Could not listen on {}: {error}", path.display()),
                    )));
                }
            }
        };
        futures::stream::once(start)
            .filter_map(|()| async { None })
            .chain(receiver)
            .boxed()
    }

    fn reply(
        &self,
        connection: ConnectionId,
        reply: HeadedReply,
    ) -> BoxFuture<'static, Result<(), StudioError>> {
        let writers = Arc::clone(&self.writers);
        async move {
            let json = serde_json::to_vec(&reply).map_err(bad)?;
            let bytes = WireFrame::json(json).encode().map_err(bad)?;
            let mut writers = writers.lock().await;
            let writer = writers
                .get_mut(&connection)
                .ok_or_else(|| StudioError::Headed("the test has gone".to_owned()))?;
            writer
                .write_all(&bytes)
                .await
                .map_err(|e| StudioError::Headed(e.to_string()))
        }
        .boxed()
    }
}

/// The longest socket path Linux takes: `sun_path` holds 108 bytes, one of them the nul.
pub const SOCKET_PATH_MAX: usize = 107;

/// Refuses a socket path too long to bind, saying why and what to do, since the system's
/// own error for it does not.
pub fn check_socket_path(path: &std::path::Path) -> Result<(), StudioError> {
    let length = path.as_os_str().len();
    if length <= SOCKET_PATH_MAX {
        return Ok(());
    }
    Err(StudioError::Headed(format!(
        "The headed socket path {} is {length} bytes, longer than the {SOCKET_PATH_MAX} a Unix \
         socket allows. Start studio with XDG_RUNTIME_DIR set to a shorter directory, such as \
         /run/user/$(id -u), and retry.",
        path.display()
    )))
}

#[cfg(unix)]
async fn bind(path: &std::path::Path) -> std::io::Result<Listener> {
    if let Some(parent) = path.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }
    if tokio::fs::try_exists(path).await? {
        tokio::fs::remove_file(path).await?;
    }
    tokio::net::UnixListener::bind(path)
}

#[cfg(not(unix))]
async fn bind(_: &std::path::Path) -> std::io::Result<Listener> {
    Err(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        "headed mode needs a Unix socket; the Windows named-pipe transport is planned for a \
         milestone after \"Remote and MCP\"",
    ))
}

#[cfg(not(unix))]
async fn accept(
    listener: Listener,
    _: futures::channel::mpsc::UnboundedSender<HeadedEvent>,
    _: Writers,
) {
    match listener {}
}

#[cfg(unix)]
async fn accept(
    listener: Listener,
    sender: futures::channel::mpsc::UnboundedSender<HeadedEvent>,
    writers: Writers,
) {
    use tokio::io::AsyncReadExt as _;
    let mut next = 0;
    while let Ok((stream, _)) = listener.accept().await {
        let connection = ConnectionId(next);
        next += 1;
        let (mut read, write) = stream.into_split();
        writers.lock().await.insert(connection, write);
        let sender = sender.clone();
        let writers = Arc::clone(&writers);
        tokio::spawn(async move {
            let mut decoder = HeadedDecoder::default();
            let mut state = Connection::default();
            let mut chunk = vec![0; 64 * 1024];
            loop {
                let read = match read.read(&mut chunk).await {
                    Ok(0) | Err(_) => break,
                    Ok(n) => n,
                };
                let incoming = match decoder.push(chunk.get(..read).unwrap_or_default()) {
                    Ok(incoming) => incoming,
                    Err(error) => {
                        let _ = sender.unbounded_send(HeadedEvent::Failed(error));
                        break;
                    }
                };
                for event in events(connection, incoming, &mut state) {
                    let _ = sender.unbounded_send(event);
                }
            }
            writers.lock().await.remove(&connection);
            let _ = sender.unbounded_send(HeadedEvent::Closed { connection });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::TraceModel;

    #[test]
    fn a_socket_path_too_long_to_bind_is_explained() {
        let fits = PathBuf::from("/run/user/1000/icedwright/studio.sock");
        assert_eq!(check_socket_path(&fits), Ok(()));
        let long = PathBuf::from(format!("/tmp/{}/icedwright/studio.sock", "x".repeat(100)));
        let error = check_socket_path(&long).map_err(|e| e.to_string());
        assert!(
            error
                .is_err_and(|e| e.contains("longer than the 107") && e.contains("XDG_RUNTIME_DIR"))
        );
    }

    #[cfg(not(unix))]
    #[tokio::test]
    async fn a_listener_says_which_transport_is_missing() {
        let path = std::env::temp_dir().join(SOCKET);
        let mut events = SocketHeadedListener::new(Some(path)).listen();
        let Some(HeadedEvent::Failed(error)) = events.next().await else {
            panic!("expected the listener to fail");
        };
        assert!(error.to_string().contains("named-pipe"), "{error}");
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_listener_says_where_it_listens_or_why_it_cannot() {
        let dir = std::env::temp_dir().join(format!("iw-listen-{}", std::process::id()));
        let path = dir.join(SOCKET);
        let mut events = SocketHeadedListener::new(Some(path.clone())).listen();
        assert!(matches!(events.next().await, Some(HeadedEvent::Listening(p)) if p == path));
        let long = dir.join("x".repeat(120)).join(SOCKET);
        let mut refused = SocketHeadedListener::new(Some(long)).listen();
        assert!(matches!(refused.next().await, Some(HeadedEvent::Failed(_))));
        let mut unset = SocketHeadedListener::new(None).listen();
        assert!(matches!(unset.next().await, Some(HeadedEvent::Failed(_))));
        let _ = std::fs::remove_dir_all(dir);
    }

    fn step() -> Result<Box<Step>, StudioError> {
        let model = TraceModel::load(crate::fixture::trace_bytes()?)?;
        model
            .steps
            .first()
            .map(|s| Box::new(s.step.clone()))
            .ok_or_else(|| StudioError::Trace("no steps".to_owned()))
    }

    #[test]
    fn messages_and_frames_decode_from_any_chunking() -> Result<(), StudioError> {
        let hello = HeadedMessage::Hello {
            test: "ui::adds".to_owned(),
            step_mode: true,
            slow_mo_ms: Some(250),
            scale: 2.0,
            frame: true,
            tree: Some("- role: window\n".to_owned()),
        };
        let drawn = HeadedMessage::Step {
            step: step()?,
            frame: true,
            tree: None,
        };
        let unchanged = HeadedMessage::Step {
            step: step()?,
            frame: false,
            tree: None,
        };
        let mut bytes = encode(&hello, Some(b"boot"))?;
        bytes.extend(encode(&drawn, Some(b"png"))?);
        bytes.extend(encode(&unchanged, None)?);
        bytes.extend(encode(&HeadedMessage::Finished { failure: None }, None)?);
        for size in [1, 7, bytes.len()] {
            let mut decoder = HeadedDecoder::default();
            let mut out = Vec::new();
            for chunk in bytes.chunks(size) {
                out.extend(decoder.push(chunk)?);
            }
            assert_eq!(
                out,
                vec![
                    Incoming {
                        message: hello.clone(),
                        png: Some(b"boot".to_vec())
                    },
                    Incoming {
                        message: drawn.clone(),
                        png: Some(b"png".to_vec())
                    },
                    Incoming::bare(unchanged.clone()),
                    Incoming::bare(HeadedMessage::Finished { failure: None }),
                ],
                "chunks of {size}"
            );
        }
        Ok(())
    }

    #[test]
    fn a_hello_from_before_boot_frames_needs_no_frame() -> Result<(), StudioError> {
        let json = br#"{"type":"hello","test":"t","step_mode":false}"#.to_vec();
        let bytes = WireFrame::json(json)
            .encode()
            .map_err(|e| StudioError::Headed(e.to_string()))?;
        let out = HeadedDecoder::default().push(&bytes)?;
        assert!(matches!(
            out.as_slice(),
            [Incoming {
                message: HeadedMessage::Hello { frame: false, .. },
                png: None
            }]
        ));
        Ok(())
    }

    #[test]
    fn a_frame_without_its_step_is_refused() -> Result<(), StudioError> {
        let bytes = WireFrame::binary(b"png".to_vec())
            .encode()
            .map_err(|e| StudioError::Headed(e.to_string()))?;
        assert!(HeadedDecoder::default().push(&bytes).is_err());
        Ok(())
    }

    /// The fixture trace's tree before its Add click, which has the button's bounds.
    fn tree_with_add() -> Result<String, StudioError> {
        let reader = icedwright_trace::TraceReader::from_bytes(crate::fixture::trace_bytes()?)?;
        let step = reader
            .steps()
            .get(1)
            .ok_or_else(|| StudioError::Trace("no step".to_owned()))?;
        Ok(reader.tree(&step.tree_before)?)
    }

    fn png(shade: u8) -> Result<Vec<u8>, StudioError> {
        let frame = icedwright_types::Frame::new(
            vec![shade; 4 * 4 * 4],
            icedwright_types::units::Physical::new(icedwright_types::Size::new(4, 4)),
            icedwright_types::ScaleFactor::ONE,
        )
        .map_err(|e| StudioError::Trace(e.to_string()))?;
        Ok(icedwright_trace::Png::encode(&frame)?.as_bytes().to_vec())
    }

    fn red(frame: Option<&FrameImage>) -> Option<u8> {
        frame
            .and_then(FrameImage::rgba)
            .and_then(|p| p.first().copied())
    }

    #[test]
    fn hello_sets_the_scale_frames_decode_at() -> Result<(), StudioError> {
        let mut state = Connection::default();
        let events = events(
            ConnectionId(3),
            vec![Incoming::bare(HeadedMessage::Hello {
                test: "t".to_owned(),
                step_mode: false,
                slow_mo_ms: Some(250),
                scale: 2.0,
                frame: false,
                tree: Some(tree_with_add()?),
            })],
            &mut state,
        );
        assert_eq!(state.scale, 2.0);
        assert!(state.tree.iter().count() > 1, "the boot tree was kept");
        assert!(matches!(
            events.as_slice(),
            [HeadedEvent::Connected { connection: ConnectionId(3), slow_mo: Some(d), .. }] if *d == Duration::from_millis(250)
        ));
        Ok(())
    }

    #[test]
    fn a_step_that_drew_nothing_keeps_the_frame_and_tree_before_it() -> Result<(), StudioError> {
        let mut state = Connection::default();
        let hello = Incoming {
            message: HeadedMessage::Hello {
                test: "t".to_owned(),
                step_mode: false,
                slow_mo_ms: None,
                scale: 1.0,
                frame: true,
                tree: Some(tree_with_add()?),
            },
            png: Some(png(10)?),
        };
        let drawn = Incoming {
            message: HeadedMessage::Step {
                step: step()?,
                frame: true,
                tree: None,
            },
            png: Some(png(20)?),
        };
        let quiet = Incoming::bare(HeadedMessage::Step {
            step: step()?,
            frame: false,
            tree: None,
        });
        let out = events(ConnectionId(0), vec![hello, drawn, quiet], &mut state);
        let steps: Vec<&StepModel> = out
            .iter()
            .filter_map(|event| match event {
                HeadedEvent::Step { step, .. } => Some(&**step),
                _ => None,
            })
            .collect();
        let [first, second] = steps.as_slice() else {
            return Err(StudioError::Trace(format!(
                "two steps, not {}",
                steps.len()
            )));
        };
        assert_eq!(red(first.frame_before.as_ref()), Some(10));
        assert_eq!(red(first.frame_after.as_ref()), Some(20));
        assert_eq!(red(second.frame_before.as_ref()), Some(20));
        assert_eq!(red(second.frame_after.as_ref()), Some(20));
        assert!(Arc::ptr_eq(&second.tree_before, &second.tree_after));
        Ok(())
    }

    #[test]
    fn paused_names_the_next_step_and_finds_its_target_now() -> Result<(), StudioError> {
        let mut state = Connection {
            tree: parse_tree(&tree_with_add()?)
                .ok_or_else(|| StudioError::Trace("the tree parses".to_owned()))?,
            ..Connection::default()
        };
        let json = br#"{"type":"paused","next":"tests/ui.rs:9","kind":{"action":{"action":"click","locator":"role=button[name=\"Add\"]","resolved":null,"point":null}},"depth":1}"#;
        let message: HeadedMessage =
            serde_json::from_slice(json).map_err(|e| StudioError::Headed(e.to_string()))?;
        let out = events(ConnectionId(0), vec![Incoming::bare(message)], &mut state);
        let [HeadedEvent::Paused { at, .. }] = out.as_slice() else {
            return Err(StudioError::Trace("one pause".to_owned()));
        };
        assert_eq!(at.depth, 1);
        assert_eq!(at.label.as_deref(), Some("click role=button[name=\"Add\"]"));
        assert!(at.target.is_some(), "the Add button is outlined");
        assert_eq!(
            at.describe(),
            "Paused inside the step, before click role=button[name=\"Add\"] at tests/ui.rs:9"
        );
        Ok(())
    }

    #[test]
    fn replies_serialise_by_name() -> Result<(), serde_json::Error> {
        assert_eq!(
            serde_json::to_string(&HeadedReply::Continue)?,
            "{\"type\":\"continue\"}"
        );
        Ok(())
    }
}
