//! [`HarnessConnection`]: the remote protocol answered by an in-process [`Harness`] on virtual
//! time, so code written against [`Connection`], such as studio's inspector and the MCP
//! server, can be tested without a display.
//!
//! The harness runs on a thread of its own, since it is not `Send`. Each call is answered
//! there by [`answer`], a pure mapping from one request to calls on a [`HarnessTarget`],
//! which is unit-tested against `MockHarnessTarget`. A long poll advances virtual time to
//! each wake-up in turn until the generation rises, and answers `unchanged` when nothing is
//! left to wake, so it never waits on the real clock.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::mpsc;
use std::thread;

use futures::future::BoxFuture;
use futures::stream::{BoxStream, StreamExt};
use icedwright::{Harness, TaskName, TestProgram, UntypedTaskId};
use icedwright_check::actionability::LayerCursors;
use icedwright_protocol::{
    AnyRequest, CursorReading, Delivered, Done, ErrorBody, ErrorCode, FrameCount, Generation,
    Notification, PROTOCOL, RawTree, RawWindowInfo, ScreenshotHeader, SnapshotReply, TaskOutput,
    Welcome, WindowId, WindowList, WindowOrdinal, WireEvent, WireRuleId, WireStatus, WireTaskId,
    accepts,
};
use serde::de::DeserializeOwned;
use serde_json::Value;
use tokio::sync::{broadcast, oneshot};

use crate::connection::{Connection, RawReply};
use crate::error::{RemoteError, Result};

/// How many wake-ups a long poll, `next_task` or `wait_idle` advances through before it
/// gives up. Each is one virtual frame or timer, so this is minutes of virtual time.
const ADVANCE_LIMIT: usize = 10_000;

/// Everything [`answer`] asks of a harness. Errors carry the protocol code to answer with.
#[cfg_attr(test, mockall::automock)]
pub trait HarnessTarget {
    /// The app's name.
    fn app(&self) -> String;
    /// The harness's generation.
    fn generation(&self) -> u64;
    /// What the probe records in every window.
    fn raw_tree(&mut self) -> std::result::Result<RawTree, ErrorBody>;
    /// Delivers events to a window and settles.
    fn input(
        &mut self,
        window: WindowOrdinal,
        events: Vec<WireEvent>,
    ) -> std::result::Result<(Vec<WireStatus>, Vec<CursorReading>), ErrorBody>;
    /// A window's pixels as RGBA.
    fn screenshot(
        &mut self,
        window: WindowOrdinal,
    ) -> std::result::Result<(ScreenshotHeader, Vec<u8>), ErrorBody>;
    /// Focuses a window.
    fn focus(&mut self, window: WindowOrdinal) -> std::result::Result<(), ErrorBody>;
    /// Advances virtual time to the next wake-up. False when nothing is left to wake.
    fn advance(&mut self) -> std::result::Result<bool, ErrorBody>;
    /// Holds every task with this name; returns the rule's number.
    fn hold(&mut self, name: &str) -> u64;
    /// Removes a rule. False when there is no such rule.
    fn remove_rule(&mut self, rule: u64) -> bool;
    /// Every named task the app started, oldest first, as its number and name.
    fn started(&mut self) -> Vec<(u64, String)>;
    /// How many named tasks are still running or held.
    fn pending(&mut self) -> usize;
    /// Lets a held task run.
    fn release(&mut self, name: &str, task: u64) -> std::result::Result<(), ErrorBody>;
    /// Completes a task with a value the client sent.
    fn resolve(
        &mut self,
        name: &str,
        task: u64,
        output: &TaskOutput,
    ) -> std::result::Result<(), ErrorBody>;
}

/// What a connection remembers between requests.
#[derive(Debug, Default)]
pub struct Served {
    returned: BTreeSet<u64>,
}

fn reply(value: &impl serde::Serialize) -> Result<RawReply> {
    Ok(RawReply::new(serde_json::to_value(value)?))
}

fn refuse(code: ErrorCode, message: impl Into<String>) -> RemoteError {
    RemoteError::Protocol(ErrorBody::new(code, message).into())
}

fn infos(tree: &RawTree) -> Vec<RawWindowInfo> {
    tree.windows
        .iter()
        .filter_map(|window| window.info.clone())
        .collect()
}

fn tree_reply(target: &mut dyn HarnessTarget) -> Result<RawReply> {
    let tree = target
        .raw_tree()
        .map_err(|body| RemoteError::Protocol(body.into()))?;
    let generation = target.generation();
    reply(&SnapshotReply::Tree {
        generation: Generation(generation),
        frame: FrameCount(generation),
        tree,
    })
}

fn advance(target: &mut dyn HarnessTarget) -> Result<bool> {
    target
        .advance()
        .map_err(|body| RemoteError::Protocol(body.into()))
}

/// Answers one request from `target`.
pub fn answer(
    target: &mut dyn HarnessTarget,
    served: &mut Served,
    method: &str,
    params: Value,
) -> Result<RawReply> {
    let protocol = |body: ErrorBody| RemoteError::Protocol(body.into());
    let request = match AnyRequest::from_params(method, params) {
        Ok(Some(request)) => request,
        Ok(None) => {
            return Err(refuse(
                ErrorCode::BadRequest,
                format!("there is no method `{method}`"),
            ));
        }
        Err(error) => return Err(refuse(ErrorCode::BadRequest, format!("{method}: {error}"))),
    };
    match request {
        AnyRequest::Hello(hello) => {
            if let Err(mismatch) = accepts(hello.protocol) {
                return Err(refuse(ErrorCode::ProtocolMismatch, mismatch.to_string()));
            }
            if hello.os_keyboard {
                return Err(refuse(
                    ErrorCode::Refused,
                    "a harness delivers keys to subscriptions itself and has no OS keyboard",
                ));
            }
            let tree = target.raw_tree().map_err(protocol)?;
            reply(&Welcome {
                protocol: PROTOCOL,
                app: target.app(),
                pid: std::process::id(),
                iced: "0.14".to_owned(),
                semantics: true,
                windows: infos(&tree),
            })
        }
        AnyRequest::Snapshot(snapshot) => {
            let Some(after) = snapshot.after else {
                return tree_reply(target);
            };
            for _ in 0..ADVANCE_LIMIT {
                if target.generation() > after.0 {
                    return tree_reply(target);
                }
                if !advance(target)? {
                    break;
                }
            }
            if target.generation() > after.0 {
                return tree_reply(target);
            }
            reply(&SnapshotReply::Unchanged)
        }
        AnyRequest::Input(input) => {
            let (statuses, cursors) = target.input(input.window, input.events).map_err(protocol)?;
            reply(&Delivered {
                window: input.window,
                generation: Generation(target.generation()),
                statuses,
                cursors,
            })
        }
        AnyRequest::Screenshot(screenshot) => {
            let (header, rgba) = target.screenshot(screenshot.window).map_err(protocol)?;
            let mut raw = reply(&header)?;
            raw.attachment = Some(rgba);
            Ok(raw)
        }
        AnyRequest::Windows(_) => {
            let tree = target.raw_tree().map_err(protocol)?;
            reply(&WindowList {
                windows: infos(&tree),
            })
        }
        AnyRequest::Focus(focus) => {
            target.focus(focus.window).map_err(protocol)?;
            reply(&Done)
        }
        AnyRequest::Drive(_) | AnyRequest::Release(_) | AnyRequest::Bye(_) => reply(&Done),
        AnyRequest::Inspect(_) | AnyRequest::Record(_) => Err(refuse(
            ErrorCode::Refused,
            format!(
                "`{method}` needs the real pointer of a live window; a harness has none, so \
                 drive it and read its trees instead"
            ),
        )),
        AnyRequest::HoldTask(hold) => reply(&WireRuleId(target.hold(&hold.name))),
        AnyRequest::RemoveRule(remove) => {
            if !target.remove_rule(remove.rule.0) {
                return Err(refuse(
                    ErrorCode::BadRequest,
                    format!("there is no rule {}", remove.rule.0),
                ));
            }
            reply(&Done)
        }
        AnyRequest::NextTask(next) => {
            for _ in 0..ADVANCE_LIMIT {
                let found = target
                    .started()
                    .into_iter()
                    .find(|(task, name)| *name == next.name && !served.returned.contains(task));
                if let Some((task, _)) = found {
                    served.returned.insert(task);
                    return reply(&WireTaskId(task));
                }
                if !advance(target)? {
                    break;
                }
            }
            Err(refuse(
                ErrorCode::Refused,
                format!(
                    "no task {} started before the app had nothing left to do",
                    next.name
                ),
            ))
        }
        AnyRequest::ReleaseTask(release) => {
            target
                .release(&release.name, release.task.0)
                .map_err(protocol)?;
            reply(&Done)
        }
        AnyRequest::ResolveTask(resolve) => {
            target
                .resolve(&resolve.name, resolve.task.0, &resolve.output)
                .map_err(protocol)?;
            reply(&Done)
        }
        AnyRequest::WaitIdle(_) => {
            for _ in 0..ADVANCE_LIMIT {
                if target.pending() == 0 {
                    return reply(&Done);
                }
                if !advance(target)? {
                    break;
                }
            }
            if target.pending() == 0 {
                return reply(&Done);
            }
            Err(refuse(
                ErrorCode::Refused,
                "the app was not idle: a task is held or waits on something outside the harness",
            ))
        }
        _ => Err(refuse(
            ErrorCode::BadRequest,
            format!("`{method}` is not handled by a harness connection"),
        )),
    }
}

type Release<P> = fn(&mut Harness<P>, UntypedTaskId) -> icedwright::Result;
type Resolve<P> =
    fn(&mut Harness<P>, UntypedTaskId, &TaskOutput) -> std::result::Result<(), String>;

/// What a connection can do with the tasks of one name.
struct TaskOps<P: TestProgram> {
    release: Release<P>,
    resolve: Option<Resolve<P>>,
}

fn release_as<P: TestProgram, N: TaskName>(
    harness: &mut Harness<P>,
    id: UntypedTaskId,
) -> icedwright::Result {
    let mut tasks = harness.tasks();
    let typed = tasks.typed::<N>(id)?;
    tasks.release_task(typed)
}

fn resolve_as<P: TestProgram, N: TaskName>(
    harness: &mut Harness<P>,
    id: UntypedTaskId,
    output: &TaskOutput,
) -> std::result::Result<(), String>
where
    N::Output: DeserializeOwned,
{
    let parsed = match output {
        TaskOutput::Value(json) => serde_json::from_str::<N::Output>(json),
        TaskOutput::Error(json) => {
            serde_json::from_str::<N::Output>(&format!("{{\"Err\":{json}}}"))
        }
    };
    let value = parsed.map_err(|error| format!("{} cannot take this output: {error}", N::NAME))?;
    let mut tasks = harness.tasks();
    let typed = tasks.typed::<N>(id).map_err(|e| e.to_string())?;
    tasks.resolve_task(typed, value).map_err(|e| e.to_string())
}

/// A [`HarnessTarget`] over a real harness.
struct Driver<P: TestProgram> {
    harness: Harness<P>,
    app: String,
    ops: BTreeMap<&'static str, TaskOps<P>>,
    rules: BTreeMap<u64, icedwright::RuleId>,
    next_rule: u64,
}

fn internal(error: impl std::fmt::Display) -> ErrorBody {
    ErrorBody::new(ErrorCode::Internal, error.to_string())
}

impl<P: TestProgram> Driver<P> {
    /// Windows in the order they opened, which is what ordinals count, as the probe's do.
    fn window(
        &self,
        ordinal: WindowOrdinal,
    ) -> std::result::Result<iced_core::window::Id, ErrorBody> {
        usize::try_from(ordinal.0)
            .ok()
            .and_then(|index| self.harness.windows().get(index).copied())
            .ok_or_else(|| {
                ErrorBody::new(
                    ErrorCode::NoSuchWindow,
                    format!("no window {} is open", ordinal.0),
                )
            })
    }

    /// The harness's tree window ids, each with the ordinal clients use for it.
    fn ordinals(&self) -> BTreeMap<WindowId, WindowId> {
        self.harness
            .windows()
            .into_iter()
            .zip(0_u64..)
            .filter_map(|(id, ordinal)| {
                let tree = self.harness.tree_window(id).ok()?;
                Some((tree, WindowId(ordinal)))
            })
            .collect()
    }

    fn untyped(&mut self, task: u64) -> std::result::Result<UntypedTaskId, ErrorBody> {
        self.harness
            .tasks()
            .all()
            .map(icedwright::TaskInfo::id)
            .find(|id| id.get() == task)
            .ok_or_else(|| {
                ErrorBody::new(ErrorCode::BadRequest, format!("no task {task} is running"))
            })
    }

    fn ops(&self, name: &str) -> std::result::Result<&TaskOps<P>, ErrorBody> {
        self.ops.get(name).ok_or_else(|| {
            ErrorBody::new(
                ErrorCode::BadRequest,
                format!(
                    "{name} is not registered with this connection; register it with \
                     HarnessConnection::builder(..).task::<N>() or .resolvable::<N>()"
                ),
            )
        })
    }
}

fn cursor_readings(cursors: &LayerCursors) -> Vec<CursorReading> {
    // Overlays nest a few deep at most; the base layer is depth 0.
    (0..16)
        .filter_map(|depth| {
            cursors
                .get(LayerCursors::layer_at_depth(depth))
                .map(|seen| CursorReading { layer: depth, seen })
        })
        .collect()
}

impl<P: TestProgram> HarnessTarget for Driver<P> {
    fn app(&self) -> String {
        self.app.clone()
    }

    fn generation(&self) -> u64 {
        self.harness.generation()
    }

    fn raw_tree(&mut self) -> std::result::Result<RawTree, ErrorBody> {
        let mut tree = self.harness.raw_tree().map_err(internal)?;
        let ordinals = self.ordinals();
        for window in &mut tree.windows {
            let ordinal = window.id.and_then(|id| ordinals.get(&id)).copied();
            window.id = ordinal;
            if let (Some(info), Some(ordinal)) = (window.info.as_mut(), ordinal) {
                info.id = ordinal;
            }
        }
        tree.windows.sort_by_key(|window| window.id);
        Ok(tree)
    }

    fn input(
        &mut self,
        window: WindowOrdinal,
        events: Vec<WireEvent>,
    ) -> std::result::Result<(Vec<WireStatus>, Vec<CursorReading>), ErrorBody> {
        let id = self.window(window)?;
        let events: Vec<_> = events.iter().map(icedwright_probe::wire::to_iced).collect();
        let probed = self.harness.send_probed(id, &events).map_err(internal)?;
        let statuses = probed
            .statuses
            .iter()
            .map(|status| match status {
                iced_core::event::Status::Captured => WireStatus::Captured,
                iced_core::event::Status::Ignored => WireStatus::Ignored,
            })
            .collect();
        Ok((statuses, cursor_readings(&probed.cursors)))
    }

    fn screenshot(
        &mut self,
        window: WindowOrdinal,
    ) -> std::result::Result<(ScreenshotHeader, Vec<u8>), ErrorBody> {
        let id = self.window(window)?;
        let frame = self.harness.render(id).map_err(internal)?;
        let size = frame.size().get();
        let header = ScreenshotHeader {
            window,
            width: size.width,
            height: size.height,
            scale_factor: frame.scale(),
        };
        Ok((header, frame.into_rgba()))
    }

    fn focus(&mut self, window: WindowOrdinal) -> std::result::Result<(), ErrorBody> {
        let id = self.window(window)?;
        self.harness
            .window(id)
            .and_then(icedwright::WindowRef::focus)
            .map_err(internal)
    }

    fn advance(&mut self) -> std::result::Result<bool, ErrorBody> {
        let Some(wake) = self.harness.next_wake_up() else {
            return Ok(false);
        };
        self.harness.advance_to(wake.at).map_err(internal)?;
        Ok(true)
    }

    fn hold(&mut self, name: &str) -> u64 {
        let rule = self.harness.tasks().rules().hold_matching(name);
        self.next_rule += 1;
        self.rules.insert(self.next_rule, rule);
        self.next_rule
    }

    fn remove_rule(&mut self, rule: u64) -> bool {
        let Some(rule) = self.rules.remove(&rule) else {
            return false;
        };
        self.harness.tasks().rules().remove(rule);
        true
    }

    fn started(&mut self) -> Vec<(u64, String)> {
        self.harness
            .tasks()
            .all()
            .filter_map(|info| info.name().map(|name| (info.id().get(), name.to_owned())))
            .collect()
    }

    fn pending(&mut self) -> usize {
        self.harness
            .tasks()
            .pending()
            .filter(|info| info.name().is_some())
            .count()
    }

    fn release(&mut self, name: &str, task: u64) -> std::result::Result<(), ErrorBody> {
        let release = self.ops(name)?.release;
        let id = self.untyped(task)?;
        release(&mut self.harness, id)
            .map_err(|e| ErrorBody::new(ErrorCode::BadRequest, e.to_string()))
    }

    fn resolve(
        &mut self,
        name: &str,
        task: u64,
        output: &TaskOutput,
    ) -> std::result::Result<(), ErrorBody> {
        let Some(resolve) = self.ops(name)?.resolve else {
            return Err(ErrorBody::new(
                ErrorCode::BadRequest,
                format!("{name} is registered without a resolver; use .resolvable::<N>()"),
            ));
        };
        let id = self.untyped(task)?;
        resolve(&mut self.harness, id, output).map_err(|e| ErrorBody::new(ErrorCode::BadRequest, e))
    }
}

type Job = (&'static str, Value, oneshot::Sender<Result<RawReply>>);

type Build<P> = Box<dyn FnOnce() -> icedwright::Result<Harness<P>> + Send>;

/// Builds a [`HarnessConnection`]: the harness to run, and the task names clients may
/// release or resolve by name.
#[must_use = "a builder does nothing until it is spawned"]
pub struct HarnessConnectionBuilder<P: TestProgram> {
    build: Build<P>,
    app: String,
    ops: Vec<(&'static str, TaskOps<P>)>,
}

impl<P: TestProgram> std::fmt::Debug for HarnessConnectionBuilder<P> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HarnessConnectionBuilder")
            .field("app", &self.app)
            .finish_non_exhaustive()
    }
}

impl<P: TestProgram> HarnessConnectionBuilder<P> {
    /// Lets clients release tasks named `N`.
    pub fn task<N: TaskName>(mut self) -> Self {
        self.ops.push((
            N::NAME,
            TaskOps {
                release: release_as::<P, N>,
                resolve: None,
            },
        ));
        self
    }

    /// Lets clients release tasks named `N` and resolve them with a value they send.
    pub fn resolvable<N: TaskName>(mut self) -> Self
    where
        N::Output: DeserializeOwned,
    {
        self.ops.push((
            N::NAME,
            TaskOps {
                release: release_as::<P, N>,
                resolve: Some(resolve_as::<P, N>),
            },
        ));
        self
    }

    /// Starts the harness on a thread of its own. Fails if the harness could not be built.
    pub fn spawn(self) -> Result<HarnessConnection> {
        let (jobs, inbox) = mpsc::channel::<Job>();
        let (notifications, _) = broadcast::channel(256);
        let (ready, started) = mpsc::channel();
        let pushed = notifications.clone();
        let Self { build, app, ops } = self;
        thread::Builder::new()
            .name("icedwright-harness-connection".to_owned())
            .spawn(move || {
                let harness = match build() {
                    Ok(harness) => harness,
                    Err(error) => {
                        let _ = ready.send(Err(error.to_string()));
                        return;
                    }
                };
                let _ = ready.send(Ok(()));
                let mut driver = Driver {
                    harness,
                    app,
                    ops: ops.into_iter().collect(),
                    rules: BTreeMap::new(),
                    next_rule: 0,
                };
                serve(&mut driver, &inbox, &pushed);
            })?;
        match started.recv() {
            Ok(Ok(())) => Ok(HarnessConnection {
                jobs: std::sync::Mutex::new(jobs),
                notifications,
            }),
            Ok(Err(message)) => Err(RemoteError::Refused(format!(
                "the harness could not be built: {message}"
            ))),
            Err(_) => Err(RemoteError::Refused(
                "the harness thread stopped before it started".to_owned(),
            )),
        }
    }
}

/// Answers jobs until every sender is gone, pushing a `generation` notification whenever a
/// request moved the app on.
fn serve(
    target: &mut dyn HarnessTarget,
    inbox: &mpsc::Receiver<Job>,
    notifications: &broadcast::Sender<Notification>,
) {
    let mut served = Served::default();
    while let Ok((method, params, sender)) = inbox.recv() {
        let before = target.generation();
        let result = answer(target, &mut served, method, params);
        let after = target.generation();
        let _ = sender.send(result);
        if after != before {
            let _ = notifications.send(Notification::Generation {
                generation: Generation(after),
                frame: FrameCount(after),
            });
        }
    }
}

/// A [`Connection`] answered by an in-process harness on virtual time.
pub struct HarnessConnection {
    jobs: std::sync::Mutex<mpsc::Sender<Job>>,
    notifications: broadcast::Sender<Notification>,
}

impl std::fmt::Debug for HarnessConnection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HarnessConnection").finish_non_exhaustive()
    }
}

impl HarnessConnection {
    /// A builder for a connection to the harness `build` makes. The harness is built on the
    /// connection's own thread, because it is not `Send`.
    pub fn builder<P: TestProgram>(
        app: impl Into<String>,
        build: impl FnOnce() -> icedwright::Result<Harness<P>> + Send + 'static,
    ) -> HarnessConnectionBuilder<P> {
        HarnessConnectionBuilder {
            build: Box::new(build),
            app: app.into(),
            ops: Vec::new(),
        }
    }
}

impl Connection for HarnessConnection {
    fn call_raw(
        &self,
        method: &'static str,
        params: Value,
    ) -> BoxFuture<'static, Result<RawReply>> {
        let (sender, receiver) = oneshot::channel();
        let sent = self
            .jobs
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .send((method, params, sender))
            .is_ok();
        Box::pin(async move {
            if !sent {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::BrokenPipe,
                    "the harness thread has stopped",
                )
                .into());
            }
            receiver.await.unwrap_or_else(|_| {
                Err(std::io::Error::new(
                    std::io::ErrorKind::BrokenPipe,
                    "the harness thread stopped during the call",
                )
                .into())
            })
        })
    }

    fn notifications(&self) -> BoxStream<'static, Notification> {
        let receiver = self.notifications.subscribe();
        futures::stream::unfold(receiver, |mut receiver| async move {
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
mod tests;
