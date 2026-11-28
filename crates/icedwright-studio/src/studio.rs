//! Studio's state, messages and update.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use futures::FutureExt as _;
use iced::{Subscription, Task};
use iced_cube::layout::split_pane;
use iced_cube::navigation::sidebar;
use icedwright_semantics::NodeId;
use icedwright_trace::Step;
use icedwright_types::Point;

use crate::coverage::CoverageReport;
use crate::error::StudioError;
use crate::frame::FrameImage;
use crate::headed::{ConnectionId, HeadedEvent, HeadedReply};
use crate::inspect::{self, Inspection, Picked};
use crate::model::TraceModel;
use crate::recorder::{Assertion, CodeStyle, EmitOptions, Recorder, emit};
use crate::review::{Pending, ReviewEntry};
use crate::services::{LiveHandle, Observed, Services};

/// What studio opens with.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum StartMode {
    /// Nothing open yet.
    #[default]
    Empty,
    /// The trace viewer on this file.
    Trace(PathBuf),
    /// The inspector, attached to the app at this socket or the only running one.
    Attach {
        /// The app's socket.
        socket: Option<PathBuf>,
    },
    /// The headed view, waiting for tests to connect.
    Headed,
    /// Review of pending snapshots under this output directory, or the default one.
    Review(Option<PathBuf>),
    /// The coverage view on this file.
    Coverage(PathBuf),
}

/// The views the sidebar switches between.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Mode {
    /// The trace viewer.
    Trace,
    /// The inspector over a running app.
    Inspector,
    /// The recorder.
    Recorder,
    /// Pending snapshots.
    Review,
    /// Headed tests.
    Headed,
    /// Message and node coverage.
    Coverage,
}

impl Mode {
    /// Every mode, in sidebar order.
    pub const ALL: [Mode; 6] = [
        Mode::Trace,
        Mode::Inspector,
        Mode::Recorder,
        Mode::Review,
        Mode::Headed,
        Mode::Coverage,
    ];

    /// The sidebar label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Mode::Trace => "Trace",
            Mode::Inspector => "Inspector",
            Mode::Recorder => "Recorder",
            Mode::Review => "Review",
            Mode::Headed => "Headed",
            Mode::Coverage => "Coverage",
        }
    }
}

/// The trace viewer's detail tabs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DetailTab {
    /// The tree after the step, with its diff.
    Tree,
    /// The step's messages.
    Messages,
    /// The step's task changes.
    Tasks,
    /// The state diff.
    State,
    /// The attempts of an `expect`.
    Attempts,
    /// The test line.
    Source,
    /// Locators for the picked node.
    Locators,
}

impl DetailTab {
    /// Every tab, in order.
    pub const ALL: [DetailTab; 7] = [
        DetailTab::Tree,
        DetailTab::Messages,
        DetailTab::Tasks,
        DetailTab::State,
        DetailTab::Attempts,
        DetailTab::Source,
        DetailTab::Locators,
    ];

    /// The tab's label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            DetailTab::Tree => "Tree",
            DetailTab::Messages => "Messages",
            DetailTab::Tasks => "Tasks",
            DetailTab::State => "State",
            DetailTab::Attempts => "Attempts",
            DetailTab::Source => "Source",
            DetailTab::Locators => "Locators",
        }
    }
}

/// Everything studio reacts to.
#[derive(Debug, Clone)]
pub enum Message {
    /// The sidebar.
    Nav(sidebar::Event<Mode>),
    /// The split between the step list and the rest.
    Panes(split_pane::Event),
    /// The split between the frame and the details.
    Details(split_pane::Event),
    /// A trace finished loading.
    TraceLoaded(Result<Arc<TraceModel>, StudioError>),
    /// A step was chosen from the list or the timeline.
    SelectStep(usize),
    /// A detail tab was chosen.
    Tab(DetailTab),
    /// The pointer is over a tree row.
    TreeHovered(Option<NodeId>),
    /// A tree row was pressed.
    TreePicked(NodeId),
    /// The pointer moved over the trace frame.
    FrameHovered(Option<Point>),
    /// The trace frame was pressed.
    FramePressed(Point),
    /// The compare divider moved.
    Divider(f32),
    /// The socket field changed.
    SocketChanged(String),
    /// Attaches to a running app.
    Connect,
    /// The attach finished.
    Connected(Result<LiveHandle, StudioError>),
    /// Takes a fresh tree and frame.
    Refresh,
    /// A snapshot arrived.
    Snapshot(Result<Arc<Inspection>, StudioError>),
    /// The pointer moved over the live frame.
    LiveHovered(Option<Point>),
    /// The live frame was pressed, picking the node there.
    LivePressed(Point),
    /// The locator field changed.
    QueryChanged(String),
    /// Starts recording.
    StartRecording,
    /// Recording could not start.
    RecordingFailed(StudioError),
    /// An event the app saw while recording.
    Observed(Observed),
    /// The app stopped sending events.
    RecordingEnded,
    /// Stops recording.
    StopRecording,
    /// Switches between builder calls and `sel!`.
    Style(CodeStyle),
    /// Copies the emitted test.
    CopyCode,
    /// Adds `to_be_visible` on the picked node.
    ExpectVisible,
    /// Adds `to_have_text` on the picked node.
    ExpectText,
    /// Something from a headed test.
    Headed(HeadedEvent),
    /// A headed test's tab was chosen.
    HeadedTab(ConnectionId),
    /// Runs the paused test's next step.
    Continue,
    /// Runs the paused test to the end.
    Run,
    /// A reply to a headed test was sent, or failed.
    Replied(Result<(), StudioError>),
    /// The slow-motion delay passed.
    SlowMoTick,
    /// The output directory field changed.
    OutDirChanged(String),
    /// Reads the pending snapshots again.
    LoadPending,
    /// The pending snapshots arrived.
    PendingLoaded(Result<Arc<Pending>, StudioError>),
    /// A pending snapshot was chosen.
    SelectPending(usize),
    /// Accepts the chosen snapshot.
    Accept,
    /// Rejects the chosen snapshot.
    Reject,
    /// An accept or reject finished.
    Decided {
        /// The snapshot decided on.
        snapshot: String,
        /// Whether it was accepted.
        accepted: bool,
        /// How it went.
        result: Result<(), StudioError>,
    },
    /// The coverage file field changed.
    CoveragePathChanged(String),
    /// Opens the coverage file in the field.
    OpenCoverage,
    /// A coverage file finished loading.
    CoverageLoaded(Result<Arc<CoverageReport>, StudioError>),
}

/// The trace viewer.
#[derive(Debug, Clone)]
pub struct TraceView {
    /// The file, once one is open or opening.
    pub path: Option<PathBuf>,
    /// Whether it is still loading.
    pub loading: bool,
    /// The trace.
    pub model: Option<Arc<TraceModel>>,
    /// Why it could not be opened.
    pub error: Option<String>,
    /// The selected step.
    pub selected: usize,
    /// The detail tab.
    pub tab: DetailTab,
    /// The tree row under the pointer.
    pub hovered: Option<NodeId>,
    /// The node picked from the tree or the frame.
    pub picked: Option<Picked>,
    /// The compare divider, 0 to 1.
    pub divider: f32,
}

/// The inspector.
#[derive(Debug, Clone, Default)]
pub struct InspectorView {
    /// The socket field.
    pub socket: String,
    /// The attached app.
    pub live: Option<LiveHandle>,
    /// Whether an attach or snapshot is under way.
    pub busy: bool,
    /// The latest snapshot.
    pub inspection: Option<Arc<Inspection>>,
    /// The node under the pointer.
    pub hovered: Option<Picked>,
    /// The node picked by a press.
    pub picked: Option<Picked>,
    /// The locator field.
    pub query: String,
    /// What went wrong last.
    pub error: Option<String>,
}

/// The recorder.
#[derive(Debug, Clone, Default)]
pub struct RecorderView {
    /// Whether events are arriving.
    pub recording: bool,
    /// The gestures so far.
    pub recorder: Recorder,
    /// How the code is written.
    pub options: EmitOptions,
    /// The emitted test.
    pub code: String,
    /// What went wrong last.
    pub error: Option<String>,
}

/// One headed test.
#[derive(Debug, Clone)]
pub struct HeadedTest {
    /// Its path.
    pub test: String,
    /// The steps so far.
    pub steps: Vec<Step>,
    /// What the app showed at boot, the first step's frame before.
    pub boot_frame: Option<FrameImage>,
    /// Each step's frame after, beside `steps`. A step that drew nothing new keeps the frame
    /// before it, so every step can be looked at again once it has passed.
    pub frames: Vec<Option<FrameImage>>,
    /// Whether it waits before every step.
    pub step_mode: bool,
    /// Set while it waits, with its next step when known.
    pub paused: Option<Option<String>>,
    /// How long each frame stays up.
    pub slow_mo: Option<Duration>,
    /// Whether the latest frame waits for its acknowledgement.
    pub unacked: bool,
    /// Set when it ended: `None` for a pass, the failure otherwise.
    pub finished: Option<Option<String>>,
}

impl HeadedTest {
    /// A test that has just connected.
    #[must_use]
    pub fn new(
        test: String,
        step_mode: bool,
        slow_mo: Option<Duration>,
        boot_frame: Option<FrameImage>,
    ) -> Self {
        Self {
            test,
            steps: Vec::new(),
            boot_frame,
            frames: Vec::new(),
            step_mode,
            paused: None,
            slow_mo,
            unacked: false,
            finished: None,
        }
    }

    /// The latest frame: the last step's, or the boot frame before any step.
    #[must_use]
    pub fn live_frame(&self) -> Option<&FrameImage> {
        match self.frames.last() {
            Some(frame) => frame.as_ref(),
            None => self.boot_frame.as_ref(),
        }
    }

    /// The frame before step `index`.
    #[must_use]
    pub fn frame_before(&self, index: usize) -> Option<&FrameImage> {
        match index.checked_sub(1) {
            Some(previous) => self.frames.get(previous)?.as_ref(),
            None => self.boot_frame.as_ref(),
        }
    }

    /// The frame after step `index`.
    #[must_use]
    pub fn frame_after(&self, index: usize) -> Option<&FrameImage> {
        self.frames.get(index)?.as_ref()
    }

    /// Adds a finished step; without a frame of its own it keeps the latest one.
    pub fn push_step(&mut self, step: Step, frame: Option<FrameImage>) {
        let frame = frame.or_else(|| self.live_frame().cloned());
        self.steps.push(step);
        self.frames.push(frame);
    }
}

/// The headed view.
#[derive(Debug, Clone, Default)]
pub struct HeadedView {
    /// Every test that connected.
    pub tests: BTreeMap<ConnectionId, HeadedTest>,
    /// The test shown.
    pub active: Option<ConnectionId>,
    /// What went wrong last.
    pub error: Option<String>,
}

/// Review mode.
#[derive(Debug, Clone, Default)]
pub struct ReviewView {
    /// The output directory field.
    pub out_dir: String,
    /// Whether the list is being read.
    pub loading: bool,
    /// What is pending, once read.
    pub pending: Option<Arc<Pending>>,
    /// The chosen snapshot.
    pub selected: usize,
    /// Whether an accept or reject is under way.
    pub deciding: bool,
    /// What the last decision did.
    pub status: Option<String>,
    /// What went wrong last.
    pub error: Option<String>,
}

impl ReviewView {
    /// The chosen snapshot.
    #[must_use]
    pub fn chosen(&self) -> Option<&Arc<ReviewEntry>> {
        self.pending.as_ref()?.visual.get(self.selected)
    }
}

/// The coverage view.
#[derive(Debug, Clone, Default)]
pub struct CoverageView {
    /// The file field.
    pub path: String,
    /// Whether the file is being read.
    pub loading: bool,
    /// The report, once read.
    pub report: Option<Arc<CoverageReport>>,
    /// Why it could not be read.
    pub error: Option<String>,
}

/// The studio app.
#[derive(Debug)]
pub struct Studio {
    pub(crate) services: Services,
    pub(crate) mode: Mode,
    pub(crate) nav: sidebar::State<Mode>,
    pub(crate) panes: split_pane::State,
    pub(crate) details: split_pane::State,
    pub(crate) trace: TraceView,
    pub(crate) inspector: InspectorView,
    pub(crate) recorder: RecorderView,
    pub(crate) headed: HeadedView,
    pub(crate) review: ReviewView,
    pub(crate) coverage: CoverageView,
}

fn nav(mode: Mode) -> sidebar::State<Mode> {
    let items = Mode::ALL.map(|mode| sidebar::item(mode, mode.label()));
    sidebar::State::new([sidebar::group("Studio", items)]).with_active(mode)
}

impl Studio {
    /// Studio over `services`, opening as `start` says.
    pub fn new(services: Services, start: StartMode) -> (Self, Task<Message>) {
        let mode = match &start {
            StartMode::Empty | StartMode::Trace(_) => Mode::Trace,
            StartMode::Attach { .. } => Mode::Inspector,
            StartMode::Headed => Mode::Headed,
            StartMode::Review(_) => Mode::Review,
            StartMode::Coverage(_) => Mode::Coverage,
        };
        let out_dir = services.snapshots.default_out_dir();
        let mut studio = Self {
            services,
            mode,
            nav: nav(mode),
            panes: split_pane::State::new(0.25),
            details: split_pane::State::new(0.55),
            trace: TraceView {
                path: None,
                loading: false,
                model: None,
                error: None,
                selected: 0,
                tab: DetailTab::Tree,
                hovered: None,
                picked: None,
                divider: 0.5,
            },
            inspector: InspectorView::default(),
            recorder: RecorderView::default(),
            headed: HeadedView::default(),
            review: ReviewView {
                out_dir: out_dir.display().to_string(),
                ..ReviewView::default()
            },
            coverage: CoverageView::default(),
        };
        studio.recorder.code = studio.emit();
        let task = match start {
            StartMode::Empty => Task::none(),
            StartMode::Trace(path) => studio.open(path),
            StartMode::Attach { socket } => {
                studio.inspector.socket = socket
                    .as_ref()
                    .map(|s| s.display().to_string())
                    .unwrap_or_default();
                studio.connect(socket)
            }
            StartMode::Headed => {
                let events = studio.services.headed.listen();
                Task::run(events, Message::Headed)
            }
            StartMode::Review(out_dir) => {
                if let Some(out_dir) = out_dir {
                    studio.review.out_dir = out_dir.display().to_string();
                }
                studio.load_pending()
            }
            StartMode::Coverage(path) => {
                studio.coverage.path = path.display().to_string();
                studio.open_coverage(path)
            }
        };
        (studio, task)
    }

    /// The window title.
    #[must_use]
    pub fn title(&self) -> String {
        match &self.trace.model {
            Some(model) if self.mode == Mode::Trace => {
                format!("{} - icedwright studio", model.meta.test)
            }
            _ => "icedwright studio".to_owned(),
        }
    }

    /// The mode shown.
    #[must_use]
    pub fn mode(&self) -> Mode {
        self.mode
    }

    /// The trace viewer's state.
    #[must_use]
    pub fn trace(&self) -> &TraceView {
        &self.trace
    }

    /// The inspector's state.
    #[must_use]
    pub fn inspector(&self) -> &InspectorView {
        &self.inspector
    }

    /// The recorder's state.
    #[must_use]
    pub fn recorder(&self) -> &RecorderView {
        &self.recorder
    }

    /// The headed view's state.
    #[must_use]
    pub fn headed(&self) -> &HeadedView {
        &self.headed
    }

    /// Review mode's state.
    #[must_use]
    pub fn review(&self) -> &ReviewView {
        &self.review
    }

    /// The coverage view's state.
    #[must_use]
    pub fn coverage(&self) -> &CoverageView {
        &self.coverage
    }

    fn load_pending(&mut self) -> Task<Message> {
        self.review.loading = true;
        self.review.error = None;
        let out_dir = PathBuf::from(self.review.out_dir.trim());
        Task::future(
            self.services
                .snapshots
                .list(out_dir)
                .map(|pending| Message::PendingLoaded(pending.map(Arc::new))),
        )
    }

    fn decide(&mut self, accepted: bool) -> Task<Message> {
        if self.review.deciding {
            return Task::none();
        }
        let Some(entry) = self.review.chosen() else {
            return Task::none();
        };
        let snapshot = entry.snapshot.clone();
        let label = entry.label();
        self.review.deciding = true;
        self.review.error = None;
        let decision = if accepted {
            self.services.snapshots.accept(snapshot)
        } else {
            self.services.snapshots.reject(snapshot)
        };
        Task::future(decision.map(move |result| Message::Decided {
            snapshot: label,
            accepted,
            result,
        }))
    }

    fn open_coverage(&mut self, path: PathBuf) -> Task<Message> {
        self.coverage.loading = true;
        self.coverage.error = None;
        let read = self.services.coverage.read(&path);
        Task::future(read.map(|bytes| {
            Message::CoverageLoaded(
                bytes
                    .and_then(|bytes| CoverageReport::load(&bytes))
                    .map(Arc::new),
            )
        }))
    }

    fn open(&mut self, path: PathBuf) -> Task<Message> {
        self.trace.path = Some(path.clone());
        self.trace.loading = true;
        self.trace.error = None;
        let read = self.services.traces.read(&path);
        Task::future(
            read.map(|bytes| Message::TraceLoaded(bytes.and_then(TraceModel::load).map(Arc::new))),
        )
    }

    fn connect(&mut self, socket: Option<PathBuf>) -> Task<Message> {
        self.inspector.busy = true;
        self.inspector.error = None;
        Task::future(self.services.remote.connect(socket).map(Message::Connected))
    }

    fn refresh(&mut self) -> Task<Message> {
        let Some(live) = &self.inspector.live else {
            return Task::none();
        };
        self.inspector.busy = true;
        Task::future(live.0.snapshot().map(|snapshot| {
            Message::Snapshot(snapshot.map(|s| {
                Arc::new(Inspection {
                    frame: s.frame.as_ref().map(FrameImage::from_frame),
                    tree: Arc::new(s.tree),
                })
            }))
        }))
    }

    fn emit(&self) -> String {
        emit(&self.recorder.recorder.gestures(), &self.recorder.options)
            .unwrap_or_else(|error| format!("// the recording could not be written: {error}"))
    }

    fn reply(&self, connection: ConnectionId, reply: HeadedReply) -> Task<Message> {
        Task::future(
            self.services
                .headed
                .reply(connection, reply)
                .map(Message::Replied),
        )
    }

    fn select(&mut self, index: usize) {
        let Some(model) = &self.trace.model else {
            return;
        };
        self.trace.selected = index.min(model.steps.len().saturating_sub(1));
        self.trace.hovered = None;
        self.trace.picked = None;
    }

    /// Applies one message.
    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Nav(event) => {
                let Some(sidebar::Output::Activated(mode)) = self.nav.update(event) else {
                    return Task::none();
                };
                self.mode = mode;
                if mode == Mode::Review && self.review.pending.is_none() && !self.review.loading {
                    return self.load_pending();
                }
                Task::none()
            }
            Message::Panes(event) => {
                let _ = self.panes.update(event);
                Task::none()
            }
            Message::Details(event) => {
                let _ = self.details.update(event);
                Task::none()
            }
            Message::TraceLoaded(result) => {
                self.trace.loading = false;
                match result {
                    Ok(model) => {
                        self.trace.selected = model.first_failure().unwrap_or(0);
                        self.trace.model = Some(model);
                        self.trace.picked = None;
                    }
                    Err(error) => self.trace.error = Some(error.to_string()),
                }
                Task::none()
            }
            Message::SelectStep(index) => {
                self.select(index);
                Task::none()
            }
            Message::Tab(tab) => {
                self.trace.tab = tab;
                Task::none()
            }
            Message::TreeHovered(node) => {
                self.trace.hovered = node;
                Task::none()
            }
            Message::TreePicked(node) => {
                let tree = self.selected_tree();
                self.trace.picked = tree.and_then(|tree| inspect::picked(&tree, node));
                Task::none()
            }
            Message::FrameHovered(point) => {
                let tree = self.selected_tree();
                self.trace.hovered = point
                    .zip(tree)
                    .and_then(|(point, tree)| inspect::pick(&tree, point))
                    .map(|picked| picked.node);
                Task::none()
            }
            Message::FramePressed(point) => {
                let tree = self.selected_tree();
                self.trace.picked = tree.and_then(|tree| inspect::pick(&tree, point));
                if self.trace.picked.is_some() {
                    self.trace.tab = DetailTab::Locators;
                }
                Task::none()
            }
            Message::Divider(ratio) => {
                self.trace.divider = ratio.clamp(0.0, 1.0);
                Task::none()
            }
            Message::SocketChanged(socket) => {
                self.inspector.socket = socket;
                Task::none()
            }
            Message::Connect => {
                let socket = self.inspector.socket.trim();
                let socket = (!socket.is_empty()).then(|| PathBuf::from(socket));
                self.connect(socket)
            }
            Message::Connected(result) => {
                self.inspector.busy = false;
                match result {
                    Ok(live) => {
                        self.inspector.live = Some(live);
                        self.refresh()
                    }
                    Err(error) => {
                        self.inspector.error = Some(error.to_string());
                        Task::none()
                    }
                }
            }
            Message::Refresh => self.refresh(),
            Message::Snapshot(result) => {
                self.inspector.busy = false;
                match result {
                    Ok(inspection) => {
                        self.inspector.inspection = Some(inspection);
                        self.inspector.hovered = None;
                        self.inspector.picked = None;
                    }
                    Err(error) => self.inspector.error = Some(error.to_string()),
                }
                Task::none()
            }
            Message::LiveHovered(point) => {
                self.inspector.hovered = point
                    .zip(self.inspector.inspection.as_ref())
                    .and_then(|(point, inspection)| inspect::pick(&inspection.tree, point));
                Task::none()
            }
            Message::LivePressed(point) => {
                self.inspector.picked = self
                    .inspector
                    .inspection
                    .as_ref()
                    .and_then(|inspection| inspect::pick(&inspection.tree, point));
                Task::none()
            }
            Message::QueryChanged(query) => {
                self.inspector.query = query;
                Task::none()
            }
            Message::StartRecording => {
                let Some(live) = self.inspector.live.clone() else {
                    self.recorder.error =
                        Some("attach to an app in the inspector first".to_owned());
                    return Task::none();
                };
                self.recorder.recording = true;
                self.recorder.error = None;
                self.recorder.recorder = Recorder::new();
                self.recorder.code = self.emit();
                Task::future(live.0.record()).then(|result| match result {
                    Ok(events) => Task::run(events, Message::Observed)
                        .chain(Task::done(Message::RecordingEnded)),
                    Err(error) => Task::done(Message::RecordingFailed(error)),
                })
            }
            Message::RecordingFailed(error) => {
                self.recorder.recording = false;
                self.recorder.error = Some(error.to_string());
                Task::none()
            }
            Message::Observed(observed) => {
                if self.recorder.recording {
                    self.recorder.recorder.push(&observed);
                    self.recorder.code = self.emit();
                }
                Task::none()
            }
            Message::RecordingEnded | Message::StopRecording => {
                self.recorder.recording = false;
                self.recorder.code = self.emit();
                Task::none()
            }
            Message::Style(style) => {
                self.recorder.options.style = style;
                self.recorder.code = self.emit();
                Task::none()
            }
            Message::CopyCode => iced::clipboard::write(self.recorder.code.clone()),
            Message::ExpectVisible | Message::ExpectText => {
                let Some((inspection, picked)) = self
                    .inspector
                    .inspection
                    .clone()
                    .zip(self.inspector.picked.clone())
                else {
                    self.recorder.error = Some("pick a node in the inspector first".to_owned());
                    return Task::none();
                };
                let assertion = if matches!(message, Message::ExpectText) {
                    Assertion::Text(inspection.tree.text_content(picked.node).to_owned())
                } else {
                    Assertion::Visible
                };
                self.recorder
                    .recorder
                    .expect(Arc::clone(&inspection.tree), picked.node, assertion);
                self.recorder.code = self.emit();
                Task::none()
            }
            Message::Headed(event) => self.headed_event(event),
            Message::HeadedTab(connection) => {
                self.headed.active = Some(connection);
                Task::none()
            }
            Message::Continue | Message::Run => {
                let Some(connection) = self.headed.active else {
                    return Task::none();
                };
                let Some(test) = self.headed.tests.get_mut(&connection) else {
                    return Task::none();
                };
                if test.paused.take().is_none() {
                    return Task::none();
                }
                let reply = if matches!(message, Message::Run) {
                    test.step_mode = false;
                    HeadedReply::Run
                } else {
                    HeadedReply::Continue
                };
                self.reply(connection, reply)
            }
            Message::Replied(result) => {
                if let Err(error) = result {
                    self.headed.error = Some(error.to_string());
                }
                Task::none()
            }
            Message::SlowMoTick => {
                let waiting: Vec<ConnectionId> = self
                    .headed
                    .tests
                    .iter_mut()
                    .filter(|(_, test)| test.unacked)
                    .map(|(connection, test)| {
                        test.unacked = false;
                        *connection
                    })
                    .collect();
                Task::batch(
                    waiting
                        .into_iter()
                        .map(|connection| self.reply(connection, HeadedReply::Ack)),
                )
            }
            Message::OutDirChanged(out_dir) => {
                self.review.out_dir = out_dir;
                Task::none()
            }
            Message::LoadPending => self.load_pending(),
            Message::PendingLoaded(result) => {
                self.review.loading = false;
                match result {
                    Ok(pending) => {
                        let last = pending.visual.len().saturating_sub(1);
                        self.review.selected = self.review.selected.min(last);
                        self.review.pending = Some(pending);
                    }
                    Err(error) => self.review.error = Some(error.to_string()),
                }
                Task::none()
            }
            Message::SelectPending(index) => {
                self.review.selected = index;
                Task::none()
            }
            Message::Accept => self.decide(true),
            Message::Reject => self.decide(false),
            Message::Decided {
                snapshot,
                accepted,
                result,
            } => {
                self.review.deciding = false;
                match result {
                    Ok(()) => {
                        let verb = if accepted { "Accepted" } else { "Rejected" };
                        self.review.status = Some(format!("{verb} {snapshot}"));
                        self.load_pending()
                    }
                    Err(error) => {
                        self.review.status = None;
                        self.review.error = Some(error.to_string());
                        Task::none()
                    }
                }
            }
            Message::CoveragePathChanged(path) => {
                self.coverage.path = path;
                Task::none()
            }
            Message::OpenCoverage => {
                let path = self.coverage.path.trim();
                if path.is_empty() {
                    self.coverage.error = Some("type the path of a coverage file".to_owned());
                    return Task::none();
                }
                let path = PathBuf::from(path);
                self.open_coverage(path)
            }
            Message::CoverageLoaded(result) => {
                self.coverage.loading = false;
                match result {
                    Ok(report) => self.coverage.report = Some(report),
                    Err(error) => self.coverage.error = Some(error.to_string()),
                }
                Task::none()
            }
        }
    }

    fn headed_event(&mut self, event: HeadedEvent) -> Task<Message> {
        match event {
            HeadedEvent::Connected {
                connection,
                test,
                step_mode,
                slow_mo,
                frame,
            } => {
                self.headed
                    .tests
                    .insert(connection, HeadedTest::new(test, step_mode, slow_mo, frame));
                self.headed.active.get_or_insert(connection);
                Task::none()
            }
            HeadedEvent::Paused { connection, next } => {
                if let Some(test) = self.headed.tests.get_mut(&connection) {
                    test.paused = Some(next);
                }
                Task::none()
            }
            HeadedEvent::Step {
                connection,
                step,
                frame,
            } => {
                let Some(test) = self.headed.tests.get_mut(&connection) else {
                    return Task::none();
                };
                test.push_step(*step, frame);
                if test.slow_mo.is_some() {
                    test.unacked = true;
                    return Task::none();
                }
                self.reply(connection, HeadedReply::Ack)
            }
            HeadedEvent::Finished {
                connection,
                failure,
            } => {
                if let Some(test) = self.headed.tests.get_mut(&connection) {
                    test.finished = Some(failure);
                    test.paused = None;
                }
                Task::none()
            }
            HeadedEvent::Closed { connection } => {
                if let Some(test) = self.headed.tests.get_mut(&connection) {
                    test.paused = None;
                    test.unacked = false;
                    test.finished
                        .get_or_insert(Some("the test closed its connection".to_owned()));
                }
                Task::none()
            }
            HeadedEvent::Failed(error) => {
                self.headed.error = Some(error.to_string());
                Task::none()
            }
        }
    }

    /// The tree after the selected step.
    pub(crate) fn selected_tree(&self) -> Option<Arc<icedwright_semantics::SemanticTree>> {
        let model = self.trace.model.as_ref()?;
        let step = model.steps.get(self.trace.selected)?;
        Some(Arc::clone(&step.tree_after))
    }

    /// The slow-motion clock while a headed frame waits for its acknowledgement.
    pub fn subscription(&self) -> Subscription<Message> {
        let delay = self
            .headed
            .tests
            .values()
            .filter(|test| test.unacked)
            .filter_map(|test| test.slow_mo)
            .min();
        match delay {
            Some(delay) => iced::time::every(delay).map(|_| Message::SlowMoTick),
            None => Subscription::none(),
        }
    }
}

#[cfg(test)]
mod tests;
