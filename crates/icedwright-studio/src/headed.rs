//! Headed mode, studio's side: a test keeps running headlessly in its harness and streams each
//! step and its frame to studio over a local socket, framed as `icedwright-protocol` frames
//! with the message set below. Studio answers `continue` and `run` in step mode and
//! acknowledges each frame, after the slow-motion delay when one is set.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use futures::future::BoxFuture;
use futures::stream::BoxStream;
use futures::{FutureExt as _, StreamExt as _};
use icedwright_protocol::{FrameKind, WireFrame};
use icedwright_trace::Step;
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::unix::OwnedWriteHalf;
use tokio::sync::Mutex;

use crate::error::StudioError;
use crate::frame::FrameImage;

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
    },
    /// The test is waiting for `continue` or `run` before its next step.
    Paused {
        /// What the next step is, when the test knows.
        #[serde(default)]
        next: Option<String>,
    },
    /// A step ended. With `frame`, a binary frame holding its PNG follows.
    Step {
        /// The step record.
        step: Box<Step>,
        /// Whether a PNG follows.
        frame: bool,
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
    /// Runs the next step, then pauses again.
    Continue,
    /// Runs the rest of the test without pausing.
    Run,
    /// The last frame has been shown.
    Ack,
}

/// One connected test.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ConnectionId(pub u32);

/// What the listener tells studio.
#[derive(Debug, Clone)]
pub enum HeadedEvent {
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
    },
    /// The test waits for `continue`.
    Paused {
        /// Its connection.
        connection: ConnectionId,
        /// The next step, when known.
        next: Option<String>,
    },
    /// A step ended.
    Step {
        /// Its connection.
        connection: ConnectionId,
        /// The step.
        step: Box<Step>,
        /// Its frame after.
        frame: Option<FrameImage>,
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

/// Turns what one connection sent into studio's events, decoding frames at `scale`.
#[must_use]
pub fn events(
    connection: ConnectionId,
    incoming: Vec<Incoming>,
    scale: &mut f32,
) -> Vec<HeadedEvent> {
    incoming
        .into_iter()
        .map(|Incoming { message, png }| match message {
            HeadedMessage::Hello {
                test,
                step_mode,
                slow_mo_ms,
                scale: frames_at,
                ..
            } => {
                *scale = frames_at;
                HeadedEvent::Connected {
                    connection,
                    test,
                    step_mode,
                    slow_mo: slow_mo_ms.map(Duration::from_millis),
                    frame: png.and_then(|png| FrameImage::decode_png(&png, frames_at).ok()),
                }
            }
            HeadedMessage::Paused { next } => HeadedEvent::Paused { connection, next },
            HeadedMessage::Finished { failure } => HeadedEvent::Finished {
                connection,
                failure,
            },
            HeadedMessage::Step { step, .. } => HeadedEvent::Step {
                connection,
                step,
                frame: png.and_then(|png| FrameImage::decode_png(&png, *scale).ok()),
            },
        })
        .collect()
}

type Writers = Arc<Mutex<BTreeMap<ConnectionId, OwnedWriteHalf>>>;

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
                    "XDG_RUNTIME_DIR is not set, so there is no headed socket".to_owned(),
                )));
                return;
            };
            match bind(&path).await {
                Ok(listener) => {
                    tokio::spawn(accept(listener, sender, writers));
                }
                Err(error) => {
                    let _ = sender.unbounded_send(HeadedEvent::Failed(StudioError::Headed(
                        format!("{}: {error}", path.display()),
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

async fn bind(path: &std::path::Path) -> std::io::Result<tokio::net::UnixListener> {
    if let Some(parent) = path.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }
    if tokio::fs::try_exists(path).await? {
        tokio::fs::remove_file(path).await?;
    }
    tokio::net::UnixListener::bind(path)
}

async fn accept(
    listener: tokio::net::UnixListener,
    sender: futures::channel::mpsc::UnboundedSender<HeadedEvent>,
    writers: Writers,
) {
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
            let mut scale = 1.0;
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
                for event in events(connection, incoming, &mut scale) {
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
        };
        let drawn = HeadedMessage::Step {
            step: step()?,
            frame: true,
        };
        let unchanged = HeadedMessage::Step {
            step: step()?,
            frame: false,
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

    #[test]
    fn hello_sets_the_scale_frames_decode_at() -> Result<(), StudioError> {
        let mut scale = 1.0;
        let events = events(
            ConnectionId(3),
            vec![Incoming::bare(HeadedMessage::Hello {
                test: "t".to_owned(),
                step_mode: false,
                slow_mo_ms: Some(250),
                scale: 2.0,
                frame: false,
            })],
            &mut scale,
        );
        assert_eq!(scale, 2.0);
        assert!(matches!(
            events.as_slice(),
            [HeadedEvent::Connected { connection: ConnectionId(3), slow_mo: Some(d), .. }] if *d == Duration::from_millis(250)
        ));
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
