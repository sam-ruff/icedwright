//! Requests and replies over a transport: [`Connection`] is the object-safe, mockable raw
//! call, [`ConnectionExt`] the typed call every caller uses, and [`FramedConnection`] matches
//! replies to ids and fans notifications out.

use std::collections::HashMap;
use std::io;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use futures::future::BoxFuture;
use futures::stream::{self, BoxStream, StreamExt};
use icedwright_protocol::{ErrorBody, FrameKind, Notification, ProtocolError, Request, WireFrame};
use serde_json::{Value, json};
use tokio::sync::{broadcast, oneshot};

use crate::error::{RemoteError, Result};
use crate::transport::Transport;

/// A reply's result and the binary frame that followed it, if it announced one.
#[derive(Debug, Clone, PartialEq)]
pub struct RawReply {
    /// The `result` member.
    pub result: Value,
    /// The attachment's bytes.
    pub attachment: Option<Vec<u8>>,
}

impl RawReply {
    /// A reply with no attachment.
    #[must_use]
    pub fn new(result: Value) -> Self {
        Self {
            result,
            attachment: None,
        }
    }
}

/// One method name and its JSON params in, JSON out.
#[cfg_attr(test, mockall::automock)]
pub trait Connection: Send + Sync {
    /// Sends a request and waits for its reply.
    fn call_raw(&self, method: &'static str, params: Value)
    -> BoxFuture<'static, Result<RawReply>>;
    /// Notifications from now on.
    fn notifications(&self) -> BoxStream<'static, Notification>;
}

/// The typed call, so a request's response type follows from the request.
pub trait ConnectionExt: Connection {
    /// Sends `request` and reads its reply as `R::Response`.
    fn call<R>(&self, request: R) -> BoxFuture<'static, Result<R::Response>>
    where
        R: Request,
        R::Response: Send + 'static;
}

impl<C: Connection + ?Sized> ConnectionExt for C {
    fn call<R>(&self, request: R) -> BoxFuture<'static, Result<R::Response>>
    where
        R: Request,
        R::Response: Send + 'static,
    {
        let sent = serde_json::to_value(&request).map(|params| self.call_raw(R::METHOD, params));
        Box::pin(async move {
            let reply = sent?.await?;
            serde_json::from_value::<R::Response>(reply.result).map_err(|error| {
                RemoteError::Protocol(ProtocolError::Malformed(format!(
                    "the reply to {} has the wrong shape: {error}",
                    R::METHOD
                )))
            })
        })
    }
}

type Waiter = oneshot::Sender<Result<RawReply>>;

#[derive(Default)]
struct Pending {
    waiting: HashMap<u64, Waiter>,
    closed: Option<(io::ErrorKind, String)>,
}

fn lock(pending: &Mutex<Pending>) -> std::sync::MutexGuard<'_, Pending> {
    pending.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Matches replies to request ids and fans notifications out, over any transport. Its
/// reader runs as a task on the runtime it was built in.
pub struct FramedConnection {
    transport: Arc<dyn Transport>,
    pending: Arc<Mutex<Pending>>,
    next: AtomicU64,
    notifications: broadcast::Sender<Notification>,
}

impl std::fmt::Debug for FramedConnection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FramedConnection").finish_non_exhaustive()
    }
}

impl FramedConnection {
    /// Starts reading from `transport`. Must be called inside a tokio runtime.
    #[must_use]
    pub fn new(transport: Arc<dyn Transport>) -> Self {
        let pending = Arc::new(Mutex::new(Pending::default()));
        let (notifications, _) = broadcast::channel(256);
        tokio::spawn(read_loop(
            Arc::clone(&transport),
            Arc::clone(&pending),
            notifications.clone(),
        ));
        Self {
            transport,
            pending,
            next: AtomicU64::new(0),
            notifications,
        }
    }
}

fn close(pending: &Mutex<Pending>, kind: io::ErrorKind, message: String) {
    let waiting = {
        let mut pending = lock(pending);
        pending.closed = Some((kind, message.clone()));
        std::mem::take(&mut pending.waiting)
    };
    for (_, waiter) in waiting {
        let _ = waiter.send(Err(io::Error::new(kind, message.clone()).into()));
    }
}

async fn read_loop(
    transport: Arc<dyn Transport>,
    pending: Arc<Mutex<Pending>>,
    notifications: broadcast::Sender<Notification>,
) {
    loop {
        let frame = match transport.recv().await {
            Ok(frame) => frame,
            Err(error) => {
                let message = format!("the connection closed: {error}");
                close(&pending, error.kind(), message);
                return;
            }
        };
        if frame.kind != FrameKind::Json {
            continue;
        }
        let Ok(value) = serde_json::from_slice::<Value>(&frame.payload) else {
            continue;
        };
        let Some(id) = value.get("id").and_then(Value::as_u64) else {
            if let Ok(notification) = serde_json::from_value::<Notification>(value) {
                let _ = notifications.send(notification);
            }
            continue;
        };
        let mut attachment = None;
        if value.get("attachment").is_some() {
            match transport.recv().await {
                Ok(frame) if frame.kind == FrameKind::Binary => attachment = Some(frame.payload),
                _ => {
                    let message = "the attachment after a reply did not arrive".to_owned();
                    close(&pending, io::ErrorKind::InvalidData, message);
                    return;
                }
            }
        }
        let body = match value.get("error") {
            Some(error) => match serde_json::from_value::<ErrorBody>(error.clone()) {
                Ok(body) => Err(RemoteError::Protocol(body.into())),
                Err(e) => Err(RemoteError::Protocol(ProtocolError::Malformed(format!(
                    "an error reply could not be read: {e}"
                )))),
            },
            None => Ok(RawReply {
                result: value.get("result").cloned().unwrap_or(Value::Null),
                attachment,
            }),
        };
        let waiter = lock(&pending).waiting.remove(&id);
        if let Some(waiter) = waiter {
            let _ = waiter.send(body);
        }
    }
}

impl Connection for FramedConnection {
    fn call_raw(
        &self,
        method: &'static str,
        params: Value,
    ) -> BoxFuture<'static, Result<RawReply>> {
        let id = self.next.fetch_add(1, Ordering::Relaxed) + 1;
        let (sender, receiver) = oneshot::channel();
        {
            let mut pending = lock(&self.pending);
            if let Some((kind, message)) = pending.closed.clone() {
                return Box::pin(async move { Err(io::Error::new(kind, message).into()) });
            }
            pending.waiting.insert(id, sender);
        }
        let call = json!({ "id": id, "method": method, "params": params });
        let transport = Arc::clone(&self.transport);
        let pending = Arc::clone(&self.pending);
        Box::pin(async move {
            let frame = WireFrame::json(serde_json::to_vec(&call)?);
            if let Err(error) = transport.send(frame).await {
                lock(&pending).waiting.remove(&id);
                return Err(error.into());
            }
            receiver.await.unwrap_or_else(|_| {
                Err(io::Error::new(io::ErrorKind::BrokenPipe, "the connection closed").into())
            })
        })
    }

    fn notifications(&self) -> BoxStream<'static, Notification> {
        stream::unfold(self.notifications.subscribe(), |mut receiver| async move {
            loop {
                match receiver.recv().await {
                    Ok(notification) => return Some((notification, receiver)),
                    Err(broadcast::error::RecvError::Lagged(_)) => {}
                    Err(broadcast::error::RecvError::Closed) => return None,
                }
            }
        })
        .boxed()
    }
}

#[cfg(test)]
mod tests {
    use futures::FutureExt;
    use icedwright_protocol::{
        Bye, Done, Drive, ErrorCode, Focus, Generation, Hello, HoldTask, Input, Inspect, NextTask,
        PROTOCOL, Record, Release, ReleaseTask, RemoveRule, ResolveTask, Screenshot, Snapshot,
        SnapshotReply, TaskOutput, Welcome, WindowList, WindowOrdinal, Windows, WireRuleId,
        WireTaskId,
    };
    use tokio::sync::mpsc;

    use super::*;
    use crate::transport::MockTransport;

    /// A transport whose sends land in `sent` and whose receives come from `script`.
    fn scripted() -> (
        MockTransport,
        mpsc::UnboundedReceiver<WireFrame>,
        mpsc::UnboundedSender<io::Result<WireFrame>>,
    ) {
        let (sent_tx, sent_rx) = mpsc::unbounded_channel();
        let (script_tx, script_rx) = mpsc::unbounded_channel::<io::Result<WireFrame>>();
        let script_rx = Arc::new(tokio::sync::Mutex::new(script_rx));
        let mut transport = MockTransport::new();
        transport.expect_send().returning(move |frame| {
            let _ = sent_tx.send(frame);
            async { Ok(()) }.boxed()
        });
        transport.expect_recv().returning(move || {
            let script = Arc::clone(&script_rx);
            async move {
                script
                    .lock()
                    .await
                    .recv()
                    .await
                    .unwrap_or_else(|| Err(io::ErrorKind::UnexpectedEof.into()))
            }
            .boxed()
        });
        (transport, sent_rx, script_tx)
    }

    fn json_frame(value: &Value) -> io::Result<WireFrame> {
        Ok(WireFrame::json(
            serde_json::to_vec(value).unwrap_or_default(),
        ))
    }

    #[tokio::test]
    async fn replies_are_matched_to_ids_out_of_order() -> Result {
        let (transport, mut sent, script) = scripted();
        let connection = FramedConnection::new(Arc::new(transport));
        let first = connection.call_raw("windows", Value::Null);
        let second = connection.call_raw("windows", Value::Null);
        let (first, second) = (tokio::spawn(first), tokio::spawn(second));
        let mut ids = Vec::new();
        for _ in 0..2 {
            let frame = sent
                .recv()
                .await
                .ok_or_else(|| RemoteError::Refused("no send".into()))?;
            let call: Value = serde_json::from_slice(&frame.payload)?;
            assert_eq!(call["method"], "windows");
            ids.push(call["id"].as_u64().unwrap_or(0));
        }
        ids.sort_unstable();
        let _ = script.send(json_frame(&json!({ "id": ids[1], "result": "second" })));
        let _ = script.send(json_frame(
            &json!({ "event": "window_closed", "data": { "window": 0 } }),
        ));
        let _ = script.send(json_frame(&json!({ "id": ids[0], "result": "first" })));
        let first = first.await.map_err(RemoteError::other)??;
        let second = second.await.map_err(RemoteError::other)??;
        assert_eq!(first.result, json!("first"));
        assert_eq!(second.result, json!("second"));
        Ok(())
    }

    #[tokio::test]
    async fn notifications_fan_out_to_every_subscriber() -> Result {
        let (transport, _sent, script) = scripted();
        let connection = FramedConnection::new(Arc::new(transport));
        let mut a = connection.notifications();
        let mut b = connection.notifications();
        let event = json!({ "event": "generation", "data": { "generation": 3, "frame": 9 } });
        let _ = script.send(json_frame(&event));
        let expected = Notification::Generation {
            generation: Generation(3),
            frame: icedwright_protocol::FrameCount(9),
        };
        assert_eq!(a.next().await, Some(expected.clone()));
        assert_eq!(b.next().await, Some(expected));
        Ok(())
    }

    #[tokio::test]
    async fn an_attachment_follows_its_reply() -> Result {
        let (transport, mut sent, script) = scripted();
        let connection = FramedConnection::new(Arc::new(transport));
        let call = tokio::spawn(connection.call_raw("screenshot", json!({ "window": 0 })));
        let _ = sent.recv().await;
        let header = json!({ "id": 1, "result": { "w": 1 }, "attachment": { "bytes": 4, "media": "image/x-rgba" } });
        let _ = script.send(json_frame(&header));
        let _ = script.send(Ok(WireFrame::binary(vec![1, 2, 3, 4])));
        let reply = call.await.map_err(RemoteError::other)??;
        assert_eq!(reply.attachment, Some(vec![1, 2, 3, 4]));
        Ok(())
    }

    #[tokio::test]
    async fn a_closed_transport_fails_every_pending_call_and_later_ones() -> Result {
        let (transport, mut sent, script) = scripted();
        let connection = FramedConnection::new(Arc::new(transport));
        let call = tokio::spawn(connection.call_raw("windows", Value::Null));
        let _ = sent.recv().await;
        drop(script);
        let failed = call.await.map_err(RemoteError::other)?;
        assert!(
            matches!(failed, Err(RemoteError::Io(ref e)) if e.kind() == io::ErrorKind::UnexpectedEof)
        );
        let later = connection.call_raw("windows", Value::Null).await;
        assert!(matches!(later, Err(RemoteError::Io(_))));
        Ok(())
    }

    #[tokio::test]
    async fn an_error_reply_becomes_a_protocol_error() -> Result {
        let (transport, mut sent, script) = scripted();
        let connection = FramedConnection::new(Arc::new(transport));
        let call = tokio::spawn(connection.call_raw("input", Value::Null));
        let _ = sent.recv().await;
        let _ = script.send(json_frame(
            &json!({ "id": 1, "error": { "code": "stale", "message": "moved" } }),
        ));
        let reply = call.await.map_err(RemoteError::other)?;
        assert!(matches!(reply, Err(ref e) if e.code() == Some(ErrorCode::Stale)));
        Ok(())
    }

    fn answering(method: &'static str, reply: Value) -> MockConnection {
        let mut connection = MockConnection::new();
        connection
            .expect_call_raw()
            .withf(move |m, _| m == method)
            .times(1)
            .returning(move |_, _| {
                let reply = reply.clone();
                async move { Ok(RawReply::new(reply)) }.boxed()
            });
        connection
    }

    #[tokio::test]
    async fn every_request_type_sends_its_method_and_reads_its_response() -> Result {
        let done = Value::Null;
        let welcome = serde_json::to_value(Welcome {
            protocol: PROTOCOL,
            app: "a".into(),
            pid: 1,
            iced: "0.14".into(),
            semantics: true,
            windows: Vec::new(),
        })?;
        let hello = Hello {
            protocol: PROTOCOL,
            client: "t".into(),
            os_keyboard: false,
        };
        assert_eq!(answering("hello", welcome).call(hello).await?.app, "a");
        let snapshot = answering("snapshot", json!("unchanged"))
            .call(Snapshot::default())
            .await?;
        assert_eq!(snapshot, SnapshotReply::Unchanged);
        let delivered = json!({ "window": 0, "generation": 1, "statuses": [] });
        let input = Input {
            window: WindowOrdinal(0),
            events: Vec::new(),
            guard: None,
        };
        assert_eq!(
            answering("input", delivered).call(input).await?.generation,
            Generation(1)
        );
        let header = json!({ "window": 0, "width": 1, "height": 1, "scale_factor": 1.0 });
        let shot = Screenshot {
            window: WindowOrdinal(0),
        };
        assert_eq!(answering("screenshot", header).call(shot).await?.width, 1);
        let list = answering("windows", json!({ "windows": [] }))
            .call(Windows)
            .await?;
        assert_eq!(list, WindowList::default());
        let w = WindowOrdinal(0);
        assert_eq!(
            answering("focus", done.clone())
                .call(Focus { window: w })
                .await?,
            Done
        );
        let drive = Drive {
            window: w,
            exclusive_pointer: true,
        };
        assert_eq!(answering("drive", done.clone()).call(drive).await?, Done);
        assert_eq!(
            answering("release", done.clone())
                .call(Release { window: w })
                .await?,
            Done
        );
        let inspect = Inspect {
            window: w,
            on: true,
        };
        assert_eq!(
            answering("inspect", done.clone()).call(inspect).await?,
            Done
        );
        assert_eq!(
            answering("record", done.clone())
                .call(Record { on: true })
                .await?,
            Done
        );
        let hold = HoldTask { name: "n".into() };
        assert_eq!(
            answering("hold_task", json!(4)).call(hold).await?,
            WireRuleId(4)
        );
        let remove = RemoveRule {
            rule: WireRuleId(4),
        };
        assert_eq!(
            answering("remove_rule", done.clone()).call(remove).await?,
            Done
        );
        let next = NextTask {
            name: "n".into(),
            wait: None,
        };
        assert_eq!(
            answering("next_task", json!(2)).call(next).await?,
            WireTaskId(2)
        );
        let release = ReleaseTask {
            name: "n".into(),
            task: WireTaskId(2),
        };
        assert_eq!(
            answering("release_task", done.clone())
                .call(release)
                .await?,
            Done
        );
        let resolve = ResolveTask {
            name: "n".into(),
            task: WireTaskId(2),
            output: TaskOutput::Value("1".into()),
        };
        assert_eq!(
            answering("resolve_task", done.clone())
                .call(resolve)
                .await?,
            Done
        );
        assert_eq!(answering("bye", done).call(Bye).await?, Done);
        Ok(())
    }

    #[tokio::test]
    async fn a_reply_of_the_wrong_shape_is_malformed_and_names_the_method() {
        let reply = answering("windows", json!(17)).call(Windows).await;
        let Err(RemoteError::Protocol(ProtocolError::Malformed(message))) = reply else {
            panic!("expected a malformed reply, got {reply:?}");
        };
        assert!(message.contains("windows"), "{message}");
    }
}
