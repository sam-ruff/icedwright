//! The orchestration: one connection, the latest tree, and every multi-step exchange with the
//! probe as an async function over `&dyn Connection`, tested against `MockConnection`.

use std::collections::BTreeMap;
use std::num::NonZeroU16;
use std::sync::Arc;
use std::time::Duration;

use iced_core::event::Status;
use iced_core::mouse::Button;
use icedwright_check::actionability::{self, ActionKind, ActionRequest, Frames, LayerCursors};
use icedwright_check::input::{Gesture, gesture_events};
use icedwright_check::scroll::{ScrollAlign, ScrollStep, scroll_into_view};
use icedwright_check::slider::{self, KeyWalk, Range, Walk};
use icedwright_check::{ActionReport, CheckError, ClickCount};
use icedwright_locator::{Locator, Scope, TextMatch, get_by_role_dyn};
use icedwright_protocol::{
    Bye, Delivered, Drive, ErrorCode, FrameCount, Generation, Guard, Hello, HoldTask, Input,
    Inspect, NextTask, PROTOCOL, ProtocolError, RawNode, RawTree, RawWindowInfo, Record,
    ReleaseTask, RemoveRule, ResolveTask, ScreenshotHeader, Snapshot, SnapshotReply, TaskOutput,
    WaitIdle, Welcome, WindowOrdinal, WireDuration, WireEvent, WireRuleId, WireScrollDelta,
    WireStatus, WireTaskId, accepts,
};
use icedwright_semantics::{Node, NodePath, SemanticTree, infer};
use icedwright_types::input::{Chord, Keystroke, NamedKey};
use icedwright_types::role::Capabilities;
use icedwright_types::{Checked, Frame, Logical, ModifierSet, Physical, Point, Rect, Role, Size};
use serde_json::json;
use tokio::time::Instant;

use crate::config::RemoteConfig;
use crate::connection::{Connection, ConnectionExt};
use crate::convert::to_wire;
use crate::error::{RemoteError, Result};

/// What an action targets: a locator, resolved afresh, or a node from an earlier snapshot.
#[derive(Debug, Clone, PartialEq)]
pub enum Target {
    /// Resolved against each new tree.
    Locator(Locator),
    /// The node at `path` in the snapshot taken at `generation`. Input to it is guarded, so
    /// it fails with `stale` if the app changed since.
    Node {
        /// The node's path.
        path: NodePath,
        /// The snapshot it came from.
        generation: Generation,
    },
}

impl From<Locator> for Target {
    fn from(locator: Locator) -> Self {
        Target::Locator(locator)
    }
}

/// An action a remote client can take, as a value, for `RemoteClient` and the MCP server.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum RemoteAction {
    /// Press and release a button.
    Click {
        /// The button.
        button: Button,
        /// Modifiers held throughout.
        modifiers: ModifierSet,
    },
    /// Move the pointer over the target.
    Hover,
    /// Focus a text box by clicking it.
    Focus,
    /// Replace a text box's text.
    Fill(String),
    /// Check (`true`) or uncheck (`false`); nothing is sent when it already is.
    Check(bool),
    /// Open a combo box and pick the option with this name.
    SelectOption(TextMatch),
    /// Expand (`true`) or collapse (`false`); nothing is sent when it already is.
    Expand(bool),
    /// Move a slider to this value: click its track at the point the value maps to evenly,
    /// then, when it is focusable, walk it the rest of the way with the arrow keys.
    SetValue(f64),
    /// Drag the target onto another node.
    DragTo(Locator),
}

impl RemoteAction {
    /// A plain left click.
    #[must_use]
    pub fn click() -> Self {
        RemoteAction::Click {
            button: Button::Left,
            modifiers: ModifierSet::NONE,
        }
    }

    fn kind(&self) -> ActionKind {
        match self {
            RemoteAction::Click {
                button: Button::Right,
                ..
            } => ActionKind::RightClick,
            RemoteAction::Click { .. } => ActionKind::Click,
            RemoteAction::Hover => ActionKind::Hover,
            RemoteAction::Focus => ActionKind::Focus,
            RemoteAction::Fill(_) => ActionKind::Fill,
            RemoteAction::Check(_) | RemoteAction::Expand(_) => ActionKind::Toggle,
            RemoteAction::SelectOption(_) => ActionKind::SelectOption,
            RemoteAction::SetValue(_) => ActionKind::SetValue,
            RemoteAction::DragTo(_) => ActionKind::DragSource,
        }
    }
}

/// What the client knows about the app between calls.
#[derive(Debug, Default)]
pub(crate) struct View {
    pub tree: Option<SemanticTree>,
    pub previous: Option<SemanticTree>,
    pub raw: Option<RawTree>,
    pub generation: Generation,
    pub frame: FrameCount,
    pub cursors: LayerCursors,
    pub pointer: BTreeMap<WindowOrdinal, Point>,
    pub windows: Vec<RawWindowInfo>,
}

/// Why an action could not be planned on this tree.
#[derive(Debug)]
enum Blocked {
    /// Wait for the app to change, then try again.
    Retry(RemoteError),
    /// Take another snapshot at once: the bounds moved between the last two.
    Unstable(RemoteError),
    /// Give up now.
    Fatal(RemoteError),
}

#[derive(Debug)]
enum Plan {
    /// Nothing to send: the target already is as asked.
    Done(ActionReport),
    /// Input for one window, then perhaps another action.
    Send {
        window: WindowOrdinal,
        batches: Vec<Vec<WireEvent>>,
        guard: Option<Guard>,
        report: ActionReport,
        then: Option<(Target, RemoteAction)>,
    },
}

/// One connection and everything learnt through it.
pub(crate) struct Session {
    pub connection: Arc<dyn Connection>,
    pub config: RemoteConfig,
    pub view: View,
}

impl std::fmt::Debug for Session {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Session")
            .field("generation", &self.view.generation)
            .finish_non_exhaustive()
    }
}

fn check(error: impl Into<CheckError>) -> RemoteError {
    RemoteError::Check(error.into())
}

fn window_of(node: &Node) -> WindowOrdinal {
    WindowOrdinal(u32::try_from(node.window.0).unwrap_or(u32::MAX))
}

/// The bounds the probe recorded for `node`, before scrolling, which is what it compares a
/// guard against.
fn raw_bounds(raw: Option<&RawTree>, node: &Node) -> Rect {
    let found = raw.and_then(|raw| {
        let (window, path) = node.raw.split_first()?;
        let mut at: &RawNode = &raw.windows.get(usize::try_from(*window).ok()?)?.root;
        for index in path {
            at = at.children.get(usize::try_from(*index).ok()?)?;
        }
        Some(at.bounds)
    });
    found.unwrap_or(node.bounds)
}

fn statuses(wire: &[WireStatus]) -> Vec<Status> {
    wire.iter()
        .map(|status| match status {
            WireStatus::Captured => Status::Captured,
            WireStatus::Ignored => Status::Ignored,
        })
        .collect()
}

fn batches(
    gestures: &[Gesture],
    from: Option<Point>,
    config: &RemoteConfig,
) -> std::result::Result<Vec<Vec<WireEvent>>, RemoteError> {
    let mut pointer = from.map(Logical);
    let mut out = Vec::new();
    for gesture in gestures {
        // The remote client has no way to hold a key between calls, so nothing is held.
        for batch in gesture_events(gesture, pointer, ModifierSet::NONE, &config.layout) {
            let mut wire = Vec::with_capacity(batch.len());
            for event in &batch {
                let Some(converted) = to_wire(event) else {
                    return Err(RemoteError::Refused(format!(
                        "{gesture:?} needs an event the remote protocol does not carry ({event:?}); \
                         type only characters the keyboard layout has keys for"
                    )));
                };
                if let WireEvent::CursorMoved { position } = &converted {
                    pointer = Some(Logical(*position));
                }
                if converted == WireEvent::CursorLeft {
                    pointer = None;
                }
                wire.push(converted);
            }
            if !wire.is_empty() {
                out.push(wire);
            }
        }
    }
    Ok(out)
}

const ONE_STEP: NonZeroU16 = NonZeroU16::MIN;

impl Session {
    pub fn new(connection: Arc<dyn Connection>, config: RemoteConfig) -> Self {
        Self {
            connection,
            config,
            view: View::default(),
        }
    }

    /// The handshake. A probe of another major version is refused with both versions named.
    pub async fn hello(&mut self) -> Result<Welcome> {
        let hello = Hello {
            protocol: PROTOCOL,
            client: concat!("icedwright-remote ", env!("CARGO_PKG_VERSION")).to_owned(),
            os_keyboard: self.config.os_keyboard,
        };
        let reply = self
            .within(self.config.timeout, self.connection.call(hello))
            .await;
        let welcome = match reply {
            Err(RemoteError::Protocol(ProtocolError::Reply {
                code: ErrorCode::ProtocolMismatch,
                message,
            })) => {
                return Err(RemoteError::Protocol(ProtocolError::Malformed(message)));
            }
            other => other?,
        };
        accepts(welcome.protocol).map_err(ProtocolError::from)?;
        self.view.windows = welcome.windows.clone();
        if !self.config.exclusive_pointer {
            for window in &welcome.windows {
                let drive = Drive {
                    window: WindowOrdinal(u32::try_from(window.id.0).unwrap_or(u32::MAX)),
                    exclusive_pointer: false,
                };
                self.within(self.config.timeout, self.connection.call(drive))
                    .await?;
            }
        }
        Ok(welcome)
    }

    /// Runs `call`, failing with "no progress" when it gets no answer within `limit`.
    async fn within<T>(&self, limit: Duration, call: impl Future<Output = Result<T>>) -> Result<T> {
        match tokio::time::timeout(limit, call).await {
            Ok(result) => result,
            Err(_) => Err(RemoteError::NoProgress {
                idle: limit,
                generation: self.view.generation,
            }),
        }
    }

    fn take_tree(&mut self, generation: Generation, frame: FrameCount, raw: RawTree) {
        let tree = infer(&raw);
        self.view.previous = self.view.tree.replace(tree);
        self.view.raw = Some(raw);
        self.view.generation = generation;
        self.view.frame = frame;
    }

    /// A fresh tree. The probe answers from its event loop, so an answer that does not come
    /// within the per-call timeout means the loop is blocked.
    pub async fn refresh(&mut self) -> Result<()> {
        let reply = self
            .within(
                self.config.timeout,
                self.connection.call(Snapshot::default()),
            )
            .await?;
        match reply {
            SnapshotReply::Tree {
                generation,
                frame,
                tree,
            } => {
                self.take_tree(generation, frame, tree);
                Ok(())
            }
            SnapshotReply::Unchanged => Err(RemoteError::Protocol(ProtocolError::Malformed(
                "the probe answered a plain snapshot with `unchanged`".to_owned(),
            ))),
        }
    }

    /// Waits until the generation rises past the one seen or `until` passes. True when it
    /// rose, and the tree is then the new one.
    pub async fn wait_change(&mut self, until: Instant) -> Result<bool> {
        let remaining = until.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Ok(false);
        }
        let poll = Snapshot {
            after: Some(self.view.generation),
            wait: Some(WireDuration::from(remaining)),
        };
        match tokio::time::timeout_at(until, self.connection.call(poll)).await {
            Err(_) | Ok(Ok(SnapshotReply::Unchanged)) => Ok(false),
            Ok(Ok(SnapshotReply::Tree {
                generation,
                frame,
                tree,
            })) => {
                self.take_tree(generation, frame, tree);
                Ok(true)
            }
            Ok(Err(error)) => Err(error),
        }
    }

    fn resolve<'t>(
        tree: &'t SemanticTree,
        target: &Target,
        generation: Generation,
    ) -> std::result::Result<&'t Node, Blocked> {
        match target {
            Target::Locator(locator) => {
                let id = icedwright_locator::resolve(tree, locator).map_err(|error| {
                    let error = CheckError::Resolve(error);
                    if error.is_refusal() {
                        Blocked::Fatal(RemoteError::Check(error))
                    } else {
                        Blocked::Retry(RemoteError::Check(error))
                    }
                })?;
                tree.get(id).ok_or_else(|| {
                    Blocked::Fatal(RemoteError::Refused("the resolved node is missing".into()))
                })
            }
            Target::Node {
                path,
                generation: taken,
            } => tree.node_at(path).ok_or_else(|| {
                if *taken == generation {
                    Blocked::Fatal(RemoteError::Refused(format!("there is no node {path}")))
                } else {
                    Blocked::Fatal(RemoteError::Refused(format!(
                        "{path} is gone: the app changed since snapshot generation {}; take a new \
                         snapshot",
                        taken.0
                    )))
                }
            }),
        }
    }

    /// Decides what to send for `action` on the current tree.
    fn plan(&self, target: &Target, action: &RemoteAction) -> std::result::Result<Plan, Blocked> {
        let fatal = |e: RemoteError| Blocked::Fatal(e);
        let Some(tree) = self.view.tree.as_ref() else {
            return Err(Blocked::Unstable(RemoteError::NotReady {
                reason: "no tree has been taken yet".into(),
            }));
        };
        let previous = self.view.previous.as_ref().unwrap_or(tree);
        let node = Self::resolve(tree, target, self.view.generation)?;

        match action {
            RemoteAction::Check(on) => {
                let want = if *on { Checked::True } else { Checked::False };
                if node.states.checked == Some(want) {
                    return Ok(Plan::Done(ActionReport::default()));
                }
            }
            RemoteAction::Expand(on) => {
                if node.states.expanded == Some(*on) {
                    return Ok(Plan::Done(ActionReport::default()));
                }
            }
            RemoteAction::Focus if !node.role.capabilities().contains(Capabilities::EDITABLE) => {
                return Err(fatal(RemoteError::Refused(format!(
                    "focus works remotely only on text boxes, by clicking them; {} is a {}",
                    node.path, node.role
                ))));
            }
            _ => {}
        }

        let frames = Frames {
            current: tree,
            previous,
            cursors: &self.view.cursors,
        };
        let mut request = ActionRequest::new(action.kind());
        if let RemoteAction::SetValue(value) = action {
            let range = admitted_range(node, *value).map_err(fatal)?;
            if slider::reads(range.now, *value) {
                return Ok(Plan::Done(ActionReport::default()));
            }
            request = request.at(Logical(track_offset(node.bounds, &range, *value)));
        }
        let ready = actionability::check(frames, &node.path, &request).map_err(|error| {
            if matches!(error, actionability::NotActionable::NotStable { .. }) {
                Blocked::Unstable(check(error))
            } else {
                Blocked::Retry(check(error))
            }
        })?;
        let at = ready.point;
        let window = window_of(node);
        let click = |button| Gesture::Click {
            at,
            button,
            count: ClickCount::Single,
            modifiers: ModifierSet::NONE,
        };
        let mut then = None;
        let gestures = match action {
            RemoteAction::Click { button, modifiers } => vec![Gesture::Click {
                at,
                button: *button,
                count: ClickCount::Single,
                modifiers: *modifiers,
            }],
            RemoteAction::Hover => vec![Gesture::Move {
                to: at,
                steps: ONE_STEP,
            }],
            RemoteAction::Focus
            | RemoteAction::Check(_)
            | RemoteAction::Expand(_)
            | RemoteAction::SetValue(_) => vec![click(Button::Left)],
            RemoteAction::Fill(text) => {
                let select_all = "ControlOrMeta+a"
                    .parse::<Chord>()
                    .map_err(|e| fatal(RemoteError::other(e)))?;
                let clear = "Backspace"
                    .parse::<Chord>()
                    .map_err(|e| fatal(RemoteError::other(e)))?;
                let mut steps = vec![
                    click(Button::Left),
                    Gesture::Chord(select_all),
                    Gesture::Chord(clear),
                ];
                if !text.is_empty() {
                    steps.push(Gesture::Type(text.clone()));
                }
                steps
            }
            RemoteAction::SelectOption(option) => {
                let pick = get_by_role_dyn(Role::ListOption).name(option.clone());
                then = Some((Target::Locator(pick), RemoteAction::click()));
                vec![click(Button::Left)]
            }
            RemoteAction::DragTo(onto) => {
                let goal =
                    Self::resolve(tree, &Target::Locator(onto.clone()), self.view.generation)?;
                let drop_frames = Frames {
                    current: tree,
                    previous,
                    cursors: &self.view.cursors,
                };
                let target_ready = actionability::check(
                    drop_frames,
                    &goal.path,
                    &ActionRequest::new(ActionKind::DragTarget),
                )
                .map_err(|e| Blocked::Retry(check(e)))?;
                vec![Gesture::Drag {
                    from: at,
                    to: target_ready.point,
                    steps: NonZeroU16::new(4).unwrap_or(ONE_STEP),
                    modifiers: ModifierSet::NONE,
                }]
            }
        };
        let from = self.view.pointer.get(&window).copied();
        let batches = batches(&gestures, from, &self.config).map_err(fatal)?;
        let guard_generation = match target {
            Target::Node { generation, .. } => *generation,
            Target::Locator(_) => self.view.generation,
        };
        let guard = Guard {
            generation: guard_generation,
            path: node.path.to_string(),
            bounds: raw_bounds(self.view.raw.as_ref(), node),
        };
        let report = ActionReport {
            point: Some(at),
            ..ActionReport::default()
        };
        Ok(Plan::Send {
            window,
            batches,
            guard: Some(guard),
            report,
            then,
        })
    }

    /// Sends each batch as one input and waits for its delivery.
    async fn send(
        &mut self,
        window: WindowOrdinal,
        batches: Vec<Vec<WireEvent>>,
        mut guard: Option<Guard>,
    ) -> Result<Vec<Status>> {
        let mut all = Vec::new();
        for events in batches {
            let mut pointer = self.view.pointer.get(&window).copied();
            for event in &events {
                match event {
                    WireEvent::CursorMoved { position } => pointer = Some(*position),
                    WireEvent::CursorLeft => pointer = None,
                    _ => {}
                }
            }
            let input = Input {
                window,
                events,
                guard: guard.take(),
            };
            let delivered: Delivered = self
                .within(self.config.timeout, self.connection.call(input))
                .await
                .map_err(|error| match error {
                    RemoteError::Protocol(reply) => RemoteError::from_reply(reply, window),
                    other => other,
                })?;
            match pointer {
                Some(point) => self.view.pointer.insert(window, point),
                None => self.view.pointer.remove(&window),
            };
            self.view.generation = self.view.generation.max(delivered.generation);
            self.view.cursors = delivered
                .cursors
                .iter()
                .map(|reading| (LayerCursors::layer_at_depth(reading.layer), reading.seen))
                .collect();
            all.extend(statuses(&delivered.statuses));
        }
        Ok(all)
    }

    /// Scrolls every scrollable around the target until it is in view, by wheeling the
    /// pointer over each one, and takes a fresh tree after each. Returns the scrolls made.
    async fn scroll_into_view(&mut self, target: &Target) -> Result<Vec<ScrollStep>> {
        let mut made = Vec::new();
        for _ in 0..MAX_SCROLL_ROUNDS {
            let Some(tree) = self.view.tree.as_ref() else {
                break;
            };
            let Ok(node) = Self::resolve(tree, target, self.view.generation) else {
                break;
            };
            let window = window_of(node);
            let wheels = scroll_wheels(node);
            if wheels.is_empty() {
                break;
            }
            for (step, events) in wheels {
                let _ = self.send(window, vec![events], None).await?;
                made.push(step);
            }
            self.refresh().await?;
        }
        Ok(made)
    }

    /// Takes `action` on `target` once it is actionable, retrying on new trees until the
    /// per-call timeout. A guarded input the probe calls stale is planned again.
    pub async fn act(&mut self, target: &Target, action: &RemoteAction) -> Result<ActionReport> {
        match action {
            RemoteAction::SetValue(value) => self.set_value(target, *value).await,
            _ => self.act_once(target, action).await,
        }
    }

    /// Moves a slider to `value`. Its track is clicked at the point the value maps to evenly,
    /// which also gives a focusable slider the keys. When the steps are placed unevenly the
    /// click lands on another step, so a focusable slider is then walked with the arrows,
    /// read back after each press. Keys that cannot reach the value end with the track
    /// clicked again and a warning in the report.
    async fn set_value(&mut self, target: &Target, value: f64) -> Result<ActionReport> {
        let click = RemoteAction::SetValue(value);
        let mut report = self.act_once(target, &click).await?;
        self.refresh().await?;
        let Some((window, start)) = self.focusable_range(target) else {
            return Ok(report);
        };
        let mut walk = KeyWalk::new(&start, value);
        let mut now = start.now;
        loop {
            let key = match walk.next(now) {
                Walk::Reached => return Ok(report),
                Walk::Stuck => break,
                Walk::Press(key) => key,
            };
            let pressed = self.keys(window, key_press(key)).await?;
            let taken = self.config.os_keyboard || pressed.statuses.contains(&Status::Captured);
            report.statuses.extend(pressed.statuses);
            let Some(read) = self.read_after_press(target, now, taken).await? else {
                break;
            };
            now = read;
        }
        report.warnings.push(format!(
            "the keyboard stopped at {now} on the way to {value}, so the track was clicked \
             at the value's point"
        ));
        let clicked = self.act_once(target, &click).await?;
        report.statuses.extend(clicked.statuses);
        report.point = clicked.point.or(report.point);
        Ok(report)
    }

    /// The window and range of `target` in the latest tree, when it takes keyboard focus and
    /// is not edited as text, since the arrows in a spin button move its caret.
    fn focusable_range(&self, target: &Target) -> Option<(WindowOrdinal, Range)> {
        let tree = self.view.tree.as_ref()?;
        let node = Self::resolve(tree, target, self.view.generation).ok()?;
        node.focusable_ordinal?;
        if node.role.capabilities().contains(Capabilities::EDITABLE) {
            return None;
        }
        Some((window_of(node), Range::of(node)?))
    }

    /// What `target` reads after a key press that read `before`. A press the app took, or one
    /// sent through the OS keyboard, which arrives after the reply, is waited on until the
    /// value moves or the per-call timeout passes. `None` when the target is gone or reports
    /// no range.
    async fn read_after_press(
        &mut self,
        target: &Target,
        before: f64,
        taken: bool,
    ) -> Result<Option<f64>> {
        self.refresh().await?;
        let deadline = Instant::now() + self.config.timeout;
        loop {
            let Some((_, range)) = self.focusable_range(target) else {
                return Ok(None);
            };
            if !taken || !slider::reads(range.now, before) {
                return Ok(Some(range.now));
            }
            if !self.wait_change(deadline).await? {
                return Ok(Some(range.now));
            }
        }
    }

    /// Plans and sends `action` once the target is actionable.
    async fn act_once(&mut self, target: &Target, action: &RemoteAction) -> Result<ActionReport> {
        let deadline = Instant::now() + self.config.timeout;
        self.refresh().await?;
        let mut stale = 0_u32;
        let mut waited = 0_u32;
        let mut scrolls = Vec::new();
        let mut last: RemoteError;
        loop {
            scrolls.extend(self.scroll_into_view(target).await?);
            match self.plan(target, action) {
                Ok(Plan::Done(report)) => return Ok(report),
                Ok(Plan::Send {
                    window,
                    batches,
                    guard,
                    mut report,
                    then,
                }) => match self.send(window, batches, guard).await {
                    Ok(statuses) => {
                        report.statuses = statuses;
                        report.frames_waited = waited;
                        report.scrolls = std::mem::take(&mut scrolls);
                        if let Some((next, action)) = then {
                            let followed = Box::pin(self.act(&next, &action)).await?;
                            report.statuses.extend(followed.statuses);
                        }
                        return Ok(report);
                    }
                    Err(error) if error.code() == Some(ErrorCode::Stale) => {
                        if matches!(target, Target::Node { .. }) {
                            return Err(RemoteError::Refused(
                                "the app changed, take a new snapshot".to_owned(),
                            ));
                        }
                        stale += 1;
                        last = error;
                        self.refresh().await?;
                    }
                    Err(error) => return Err(error),
                },
                Err(Blocked::Fatal(error)) => return Err(error),
                Err(Blocked::Unstable(error)) => {
                    last = error;
                    if Instant::now() >= deadline {
                        break;
                    }
                    waited += 1;
                    self.refresh().await?;
                }
                Err(Blocked::Retry(error)) => {
                    last = error;
                    waited += 1;
                    if !self.wait_change(deadline).await? {
                        break;
                    }
                }
            }
            if Instant::now() >= deadline {
                break;
            }
        }
        if stale > 0 && last.code() == Some(ErrorCode::Stale) {
            return Err(RemoteError::Protocol(ProtocolError::Reply {
                code: ErrorCode::Stale,
                message: format!(
                    "the target moved every time: {stale} stale retries before the {:?} timeout",
                    self.config.timeout
                ),
            }));
        }
        Err(last)
    }

    /// Sends key or text gestures to a window without a target.
    pub async fn keys(&mut self, window: WindowOrdinal, gesture: Gesture) -> Result<ActionReport> {
        let from = self.view.pointer.get(&window).copied();
        let batches = batches(&[gesture], from, &self.config)?;
        let statuses = self.send(window, batches, None).await?;
        Ok(ActionReport {
            statuses,
            ..ActionReport::default()
        })
    }

    /// A window's pixels.
    pub async fn screenshot(&mut self, window: WindowOrdinal) -> Result<Frame> {
        let params = json!({ "window": window });
        let reply = self
            .within(
                self.config.timeout,
                self.connection.call_raw("screenshot", params),
            )
            .await
            .map_err(|error| match error {
                RemoteError::Protocol(reply) => RemoteError::from_reply(reply, window),
                other => other,
            })?;
        let header: ScreenshotHeader = serde_json::from_value(reply.result)?;
        let rgba = reply.attachment.ok_or_else(|| {
            RemoteError::Protocol(ProtocolError::Malformed(
                "the screenshot reply had no pixels".to_owned(),
            ))
        })?;
        let size = Physical::new(Size::new(header.width, header.height));
        Frame::new(rgba, size, header.scale_factor).map_err(RemoteError::other)
    }

    /// A window's pixels, or one node's part of them.
    pub async fn render(&mut self, target: Option<&Target>) -> Result<Frame> {
        let Some(target) = target else {
            return self.screenshot(WindowOrdinal(0)).await;
        };
        self.refresh().await?;
        let (window, bounds) = {
            let Some(tree) = self.view.tree.as_ref() else {
                return Err(RemoteError::NotReady {
                    reason: "no tree".into(),
                });
            };
            let node = Self::resolve(tree, target, self.view.generation).map_err(|b| match b {
                Blocked::Retry(e) | Blocked::Unstable(e) | Blocked::Fatal(e) => e,
            })?;
            (window_of(node), node.visible_bounds.unwrap_or(node.bounds))
        };
        let frame = self.screenshot(window).await?;
        frame.crop(Logical(bounds)).map_err(RemoteError::other)
    }

    /// Holds every task of `name` from now on.
    pub async fn hold(&mut self, name: &str) -> Result<WireRuleId> {
        let hold = HoldTask {
            name: name.to_owned(),
        };
        self.within(self.config.timeout, self.connection.call(hold))
            .await
    }

    /// Removes a rule.
    pub async fn remove_rule(&mut self, rule: WireRuleId) -> Result<()> {
        let remove = RemoveRule { rule };
        self.within(self.config.timeout, self.connection.call(remove))
            .await
            .map(|_| ())
    }

    /// Waits for the next task of `name`.
    pub async fn next_task(&mut self, name: &str) -> Result<WireTaskId> {
        let next = NextTask {
            name: name.to_owned(),
            wait: Some(WireDuration::from(self.config.timeout)),
        };
        match tokio::time::timeout(self.config.timeout, self.connection.call(next)).await {
            Ok(result) => result,
            Err(_) => Err(RemoteError::Refused(format!(
                "no task {name} started within {:?}",
                self.config.timeout
            ))),
        }
    }

    /// Lets a held task run.
    pub async fn release_task(&mut self, name: &str, task: WireTaskId) -> Result<()> {
        let release = ReleaseTask {
            name: name.to_owned(),
            task,
        };
        self.within(self.config.timeout, self.connection.call(release))
            .await
            .map(|_| ())
    }

    /// Completes a task with `output`.
    pub async fn resolve_task(
        &mut self,
        name: &str,
        task: WireTaskId,
        output: TaskOutput,
    ) -> Result<()> {
        let resolve = ResolveTask {
            name: name.to_owned(),
            task,
            output,
        };
        self.within(self.config.timeout, self.connection.call(resolve))
            .await
            .map(|_| ())
    }

    /// Waits until no named task is in flight and the probe has nothing outstanding. A task's
    /// own message may still be on its way to `update` when this returns, so an `expect`
    /// afterwards is what waits for its effect.
    pub async fn wait_idle(&mut self) -> Result<()> {
        let timeout = self.config.timeout;
        let wait = WaitIdle {
            wait: Some(WireDuration::from(timeout)),
        };
        match tokio::time::timeout(timeout, self.connection.call(wait)).await {
            Ok(result) => result.map(|_| ()),
            Err(_) => Err(RemoteError::Refused(format!(
                "the app was not idle within {timeout:?}: a named task is still in flight or \
                 input is still queued"
            ))),
        }
    }

    /// Turns pick mode on or off for a window; picks arrive as `Hovered` notifications.
    pub async fn inspect(&mut self, window: WindowOrdinal, on: bool) -> Result<()> {
        let inspect = Inspect { window, on };
        self.within(self.config.timeout, self.connection.call(inspect))
            .await
            .map(|_| ())
    }

    /// Turns recording of real events on or off; they arrive as `Observed` notifications.
    pub async fn record(&mut self, on: bool) -> Result<()> {
        self.within(self.config.timeout, self.connection.call(Record { on }))
            .await
            .map(|_| ())
    }

    /// Ends the session.
    pub async fn bye(&mut self) -> Result<()> {
        self.within(self.config.timeout, self.connection.call(Bye))
            .await
            .map(|_| ())
    }
}

/// Rounds of scrolling an action makes before it checks the target anyway, as the harness.
const MAX_SCROLL_ROUNDS: usize = 3;

/// The wheel input that brings `node` into view: for each scrollable that must move, the
/// pointer over the middle of its viewport and a pixel delta of the distance. A scrollable
/// moves its content by the negated delta, so the delta is the distance negated.
fn scroll_wheels(node: &Node) -> Vec<(ScrollStep, Vec<WireEvent>)> {
    scroll_into_view(node, ScrollAlign::Nearest)
        .into_iter()
        .filter_map(|step| {
            let ancestor = node
                .scroll_ancestors
                .iter()
                .find(|ancestor| ancestor.ordinal == step.ordinal)?;
            let moved = step.offset - ancestor.translation;
            let viewport = ancestor.bounds;
            let centre = Point::new(
                viewport.x + viewport.width / 2.0,
                viewport.y + viewport.height / 2.0,
            );
            let events = vec![
                WireEvent::CursorMoved { position: centre },
                WireEvent::WheelScrolled {
                    delta: WireScrollDelta::Pixels {
                        x: -moved.x,
                        y: -moved.y,
                    },
                },
            ];
            Some((step, events))
        })
        .collect()
}

/// The range `node` reports, when `value` lies inside it and on its step.
fn admitted_range(node: &Node, value: f64) -> std::result::Result<Range, RemoteError> {
    let Some(range) = Range::of(node) else {
        return Err(RemoteError::Refused(format!(
            "{} reports no range, so set_value cannot find the point for {value}",
            node.path
        )));
    };
    if range.max <= range.min || !range.admits(value) {
        let step = range
            .step
            .map(|step| format!(" in steps of {step}"))
            .unwrap_or_default();
        return Err(RemoteError::Refused(format!(
            "{value} is outside {}'s range {} to {}{step}",
            node.path, range.min, range.max
        )));
    }
    Ok(range)
}

/// The offset inside a slider's bounds for `value`, mapped evenly along the range.
fn track_offset(bounds: Rect, range: &Range, value: f64) -> Point {
    // Half a pixel in from either end, so the point stays inside the bounds.
    let x = (bounds.width * range.fraction(value)).clamp(0.5, (bounds.width - 0.5).max(0.5));
    Point::new(x, bounds.height / 2.0)
}

/// The arrow, Home or End press a key walk asks for.
fn key_press(key: NamedKey) -> Gesture {
    Gesture::Chord(Chord::new(ModifierSet::NONE, Keystroke::Named(key)))
}

#[cfg(test)]
pub(crate) mod tests;
