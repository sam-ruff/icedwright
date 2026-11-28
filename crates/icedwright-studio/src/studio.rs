//! Studio's state, messages and update.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use futures::FutureExt as _;
use iced::keyboard::{Key, Modifiers};
use iced::{Subscription, Task, Theme};
use iced_cube::navigation::sidebar;
use icedwright_semantics::SemanticTree;
use icedwright_types::Point;

use crate::coverage::CoverageReport;
use crate::error::StudioError;
use crate::export;
use crate::frame::FrameImage;
use crate::headed::{ConnectionId, HeadedEvent, HeadedReply, PausedAt};
use crate::inspect::{self, Inspection, Picked};
use crate::keys::{self, Control, Shortcut};
use crate::model::{StepModel, TraceModel};
use crate::recorder::{Assertion, CodeStyle, EmitOptions, Recorder, emit};
use crate::review::{Pending, ReviewEntry};
use crate::services::{Contents, LiveHandle, Observed, Services};
use crate::style::Tone;
use crate::viewer::{Viewer, ViewerMessage};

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

/// Light or dark.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Appearance {
    /// iced-cube's light theme.
    #[default]
    Light,
    /// iced-cube's dark theme.
    Dark,
}

impl Appearance {
    /// The other one.
    #[must_use]
    pub const fn toggled(self) -> Self {
        match self {
            Appearance::Light => Appearance::Dark,
            Appearance::Dark => Appearance::Light,
        }
    }

    /// Reads `light` or `dark`, as `ICEDWRIGHT_STUDIO_THEME` takes them.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "light" => Some(Appearance::Light),
            "dark" => Some(Appearance::Dark),
            _ => None,
        }
    }
}

/// The views the sidebar switches between.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Mode {
    /// The trace viewer.
    Trace,
    /// Headed tests.
    Headed,
    /// The inspector over a running app.
    Inspector,
    /// The recorder.
    Recorder,
    /// Pending snapshots.
    Review,
    /// Message and node coverage.
    Coverage,
}

impl Mode {
    /// Every mode, in sidebar order, which is also the order of their Ctrl+number keys.
    pub const ALL: [Mode; 6] = [
        Mode::Trace,
        Mode::Headed,
        Mode::Inspector,
        Mode::Recorder,
        Mode::Review,
        Mode::Coverage,
    ];

    /// The sidebar label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Mode::Trace => "Trace",
            Mode::Headed => "Headed",
            Mode::Inspector => "Inspector",
            Mode::Recorder => "Recorder",
            Mode::Review => "Review",
            Mode::Coverage => "Coverage",
        }
    }

    /// What the mode is for, in a few words, under its page title.
    #[must_use]
    pub const fn purpose(self) -> &'static str {
        match self {
            Mode::Trace => "Step through a recorded test",
            Mode::Headed => "Watch, pause and step running tests",
            Mode::Inspector => "Find locators in a running app",
            Mode::Recorder => "Record a session as a test",
            Mode::Review => "Accept or reject changed snapshots",
            Mode::Coverage => "What the tests reached",
        }
    }
}

/// A short note in the status bar about what just happened, until the next one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notice {
    /// Its tone.
    pub tone: Tone,
    /// What happened.
    pub text: String,
}

/// Everything studio reacts to.
#[derive(Debug, Clone)]
pub enum Message {
    /// The sidebar.
    Nav(sidebar::Event<Mode>),
    /// A key no widget took.
    Key(Key, Modifiers),
    /// Switches between light and dark.
    ToggleTheme,
    /// Shows or hides the shortcuts panel.
    ToggleShortcuts,
    /// Clears the status bar's notice.
    Dismiss,
    /// The trace path field changed.
    TracePathChanged(String),
    /// Opens the trace in the path field.
    OpenTrace,
    /// A trace finished loading.
    TraceLoaded(Result<Arc<TraceModel>, StudioError>),
    /// The trace viewer.
    Trace(ViewerMessage),
    /// Copies the picked locator or the selected step's.
    Copy,
    /// Copies this text.
    CopyText(String),
    /// Saves the shown snapshot as a PNG.
    SaveFrame,
    /// Writes the step list as Markdown.
    ExportSteps,
    /// Saves an attachment by name.
    SaveAttachment(String),
    /// An export finished.
    Saved(Result<PathBuf, StudioError>),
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
    /// A headed test was chosen from the list.
    HeadedTab(ConnectionId),
    /// The headed view's step viewer.
    HeadedViewer(ViewerMessage),
    /// A headed control.
    Control(Control),
    /// Goes back to following the live frame.
    Follow,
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
#[derive(Debug, Clone, Default)]
pub struct TraceView {
    /// The path field on the empty page.
    pub path_field: String,
    /// The file, once one is open or opening.
    pub path: Option<PathBuf>,
    /// Whether it is still loading.
    pub loading: bool,
    /// The trace.
    pub model: Option<Arc<TraceModel>>,
    /// Why it could not be opened.
    pub error: Option<String>,
    /// The step viewer.
    pub viewer: Viewer,
}

impl TraceView {
    /// The trace's steps, or none.
    #[must_use]
    pub fn steps(&self) -> &[StepModel] {
        self.model
            .as_ref()
            .map_or(&[], |model| model.steps.as_slice())
    }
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

/// Where a headed test is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeadedStatus {
    /// Running steps.
    Running,
    /// Waiting before a step.
    Paused,
    /// Ended and passed.
    Passed,
    /// Ended and failed, or went away.
    Failed,
}

impl HeadedStatus {
    /// The word for it.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            HeadedStatus::Running => "Running",
            HeadedStatus::Paused => "Paused",
            HeadedStatus::Passed => "Passed",
            HeadedStatus::Failed => "Failed",
        }
    }

    /// Its tone.
    #[must_use]
    pub const fn tone(self) -> Tone {
        match self {
            HeadedStatus::Running => Tone::Info,
            HeadedStatus::Paused => Tone::Warning,
            HeadedStatus::Passed => Tone::Success,
            HeadedStatus::Failed => Tone::Danger,
        }
    }
}

/// One headed test.
#[derive(Debug, Clone)]
pub struct HeadedTest {
    /// Its path.
    pub test: String,
    /// Every step so far, each with its own frames and trees, kept once the test moves on.
    pub steps: Vec<StepModel>,
    /// What the app showed at boot.
    pub boot_frame: Option<FrameImage>,
    /// The tree at boot.
    pub boot_tree: Arc<SemanticTree>,
    /// Whether it waits before every step.
    pub step_mode: bool,
    /// Set while it waits.
    pub paused: Option<PausedAt>,
    /// How long each frame stays up.
    pub slow_mo: Option<Duration>,
    /// Whether the latest frame waits for its acknowledgement.
    pub unacked: bool,
    /// Whether the next acknowledgement asks the test to pause.
    pub pause_requested: bool,
    /// Whether Run to end turned slow motion off.
    pub fast: bool,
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
        boot: (Option<FrameImage>, Arc<SemanticTree>),
    ) -> Self {
        Self {
            test,
            steps: Vec::new(),
            boot_frame: boot.0,
            boot_tree: boot.1,
            step_mode,
            paused: None,
            slow_mo,
            unacked: false,
            pause_requested: false,
            fast: false,
            finished: None,
        }
    }

    /// The latest frame: the last step's after, or the boot frame before any step.
    #[must_use]
    pub fn live_frame(&self) -> Option<&FrameImage> {
        match self.steps.last() {
            Some(step) => step.frame_after.as_ref(),
            None => self.boot_frame.as_ref(),
        }
    }

    /// The latest tree.
    #[must_use]
    pub fn live_tree(&self) -> &Arc<SemanticTree> {
        self.steps
            .last()
            .map_or(&self.boot_tree, |step| &step.tree_after)
    }

    /// Where it is.
    #[must_use]
    pub fn status(&self) -> HeadedStatus {
        match (&self.finished, &self.paused) {
            (Some(None), _) => HeadedStatus::Passed,
            (Some(Some(_)), _) => HeadedStatus::Failed,
            (None, Some(_)) => HeadedStatus::Paused,
            (None, None) => HeadedStatus::Running,
        }
    }

    /// The slow-motion hold, unless Run to end turned it off.
    #[must_use]
    pub fn hold(&self) -> Option<Duration> {
        self.slow_mo.filter(|_| !self.fast)
    }

    /// The answer to the step just shown: `pause` when one was asked for, `ack` otherwise.
    fn acknowledgement(&mut self) -> HeadedReply {
        if std::mem::take(&mut self.pause_requested) {
            self.step_mode = true;
            return HeadedReply::Pause;
        }
        HeadedReply::Ack
    }
}

/// The headed view.
#[derive(Debug, Clone)]
pub struct HeadedView {
    /// Every test that connected.
    pub tests: BTreeMap<ConnectionId, HeadedTest>,
    /// The test shown.
    pub active: Option<ConnectionId>,
    /// What went wrong last.
    pub error: Option<String>,
    /// The step viewer over the shown test.
    pub viewer: Viewer,
    /// Whether the viewer follows each new step and shows the live frame.
    pub follow: bool,
}

impl Default for HeadedView {
    fn default() -> Self {
        Self {
            tests: BTreeMap::new(),
            active: None,
            error: None,
            viewer: Viewer::default(),
            follow: true,
        }
    }
}

impl HeadedView {
    /// The test shown.
    #[must_use]
    pub fn shown(&self) -> Option<&HeadedTest> {
        self.tests.get(&self.active?)
    }

    /// The shown test's steps, or none.
    #[must_use]
    pub fn steps(&self) -> &[StepModel] {
        self.shown().map_or(&[], |test| test.steps.as_slice())
    }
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
    pub(crate) appearance: Appearance,
    pub(crate) shortcuts: bool,
    pub(crate) notice: Option<Notice>,
    pub(crate) trace: TraceView,
    pub(crate) inspector: InspectorView,
    pub(crate) recorder: RecorderView,
    pub(crate) headed: HeadedView,
    pub(crate) review: ReviewView,
    pub(crate) coverage: CoverageView,
}

fn nav(mode: Mode) -> sidebar::State<Mode> {
    use iced_cube::lucide;
    let icon = |mode: Mode| match mode {
        Mode::Trace => lucide!(Film),
        Mode::Headed => lucide!(MonitorPlay),
        Mode::Inspector => lucide!(ScanSearch),
        Mode::Recorder => lucide!(CircleDot),
        Mode::Review => lucide!(Columns2),
        Mode::Coverage => lucide!(ChartNoAxesColumn),
    };
    let item = |mode: Mode| sidebar::item(mode, mode.label()).icon(icon(mode));
    let debug = [Mode::Trace, Mode::Headed].map(item);
    let author = [Mode::Inspector, Mode::Recorder].map(item);
    let check = [Mode::Review, Mode::Coverage].map(item);
    sidebar::State::new([
        sidebar::group("Debug", debug),
        sidebar::group("Author", author),
        sidebar::group("Check", check),
    ])
    .with_active(mode)
}

impl Studio {
    /// Studio over `services`, opening as `start` says, in `appearance`.
    pub fn new(
        services: Services,
        start: StartMode,
        appearance: Appearance,
    ) -> (Self, Task<Message>) {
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
            appearance,
            shortcuts: false,
            notice: None,
            trace: TraceView::default(),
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
        let subject = match self.mode {
            Mode::Trace => self.trace.model.as_ref().map(|m| m.meta.test.clone()),
            Mode::Headed => self.headed.shown().map(|t| t.test.clone()),
            _ => None,
        };
        match subject {
            Some(subject) => format!("{subject} - icedwright studio"),
            None => format!("{} - icedwright studio", self.mode.label()),
        }
    }

    /// The theme for the window.
    #[must_use]
    pub fn theme(&self) -> Theme {
        match self.appearance {
            Appearance::Light => crate::style::light(),
            Appearance::Dark => crate::style::dark(),
        }
    }

    /// The mode shown.
    #[must_use]
    pub fn mode(&self) -> Mode {
        self.mode
    }

    /// Light or dark.
    #[must_use]
    pub fn appearance(&self) -> Appearance {
        self.appearance
    }

    /// Whether the shortcuts panel is open.
    #[must_use]
    pub fn shows_shortcuts(&self) -> bool {
        self.shortcuts
    }

    /// The status bar's notice.
    #[must_use]
    pub fn notice(&self) -> Option<&Notice> {
        self.notice.as_ref()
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

    fn note(&mut self, tone: Tone, text: impl Into<String>) {
        self.notice = Some(Notice {
            tone,
            text: text.into(),
        });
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
        self.trace.path_field = path.display().to_string();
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

    /// The viewer and steps of the mode shown, when it shows steps.
    fn steps_viewer(&mut self) -> Option<(&mut Viewer, &[StepModel])> {
        match self.mode {
            Mode::Trace => {
                let steps = self.trace.model.as_ref().map_or(&[][..], |m| &m.steps);
                Some((&mut self.trace.viewer, steps))
            }
            Mode::Headed => {
                let steps = self
                    .headed
                    .active
                    .and_then(|c| self.headed.tests.get(&c))
                    .map_or(&[][..], |t| t.steps.as_slice());
                Some((&mut self.headed.viewer, steps))
            }
            _ => None,
        }
    }

    /// What Copy puts on the clipboard in the mode shown.
    fn copy_text(&self) -> Option<String> {
        match self.mode {
            Mode::Trace => self.trace.viewer.copy_text(self.trace.steps()),
            Mode::Headed => self.headed.viewer.copy_text(self.headed.steps()),
            Mode::Inspector => self.inspector.picked.as_ref().and_then(Picked::recommended),
            Mode::Recorder => Some(self.recorder.code.clone()),
            Mode::Review | Mode::Coverage => None,
        }
    }

    /// Where exports of the mode shown go, and the name of what they are of.
    fn export_target(&self) -> Option<(PathBuf, String)> {
        match self.mode {
            Mode::Trace => {
                let model = self.trace.model.as_ref()?;
                let path = self.trace.path.as_ref()?;
                Some((export::beside_trace(path), model.meta.test.clone()))
            }
            Mode::Headed => {
                let test = self.headed.shown()?;
                Some((
                    export::for_headed(&self.services.exports.root(), &test.test),
                    test.test.clone(),
                ))
            }
            _ => None,
        }
    }

    fn save_frame(&mut self) -> Task<Message> {
        let (viewer, steps) = match self.mode {
            Mode::Trace => (&self.trace.viewer, self.trace.steps()),
            Mode::Headed => (&self.headed.viewer, self.headed.steps()),
            _ => return Task::none(),
        };
        let shown = viewer.shown(steps);
        let Some(frame) = shown.after.or(shown.before).cloned() else {
            self.note(Tone::Warning, "This step has no frame to save");
            return Task::none();
        };
        let Some((dir, _)) = self.export_target() else {
            return Task::none();
        };
        let name = export::snapshot_name(viewer.shown_index(), viewer.snapshot.label());
        Task::future(
            self.services
                .exports
                .write(dir.join(name), Contents::Frame(frame)),
        )
        .map(Message::Saved)
    }

    fn export_steps(&mut self) -> Task<Message> {
        let steps = match self.mode {
            Mode::Trace => self.trace.steps(),
            Mode::Headed => self.headed.steps(),
            _ => return Task::none(),
        };
        let Some((dir, test)) = self.export_target() else {
            return Task::none();
        };
        let list = export::step_list(&test, steps);
        Task::future(
            self.services
                .exports
                .write(dir.join("steps.md"), Contents::Bytes(list.into_bytes())),
        )
        .map(Message::Saved)
    }

    fn save_attachment(&mut self, name: &str) -> Task<Message> {
        let Some(model) = &self.trace.model else {
            return Task::none();
        };
        let Some(attachment) = model.attachments.iter().find(|a| a.name == name) else {
            return Task::none();
        };
        let Some((dir, _)) = self.export_target() else {
            return Task::none();
        };
        let bytes = Contents::Bytes(attachment.bytes.to_vec());
        Task::future(self.services.exports.write(dir.join(name), bytes)).map(Message::Saved)
    }

    fn shortcut(&mut self, key: &Key, modifiers: Modifiers) -> Task<Message> {
        if self.shortcuts && matches!(key, Key::Named(iced::keyboard::key::Named::Escape)) {
            self.shortcuts = false;
            return Task::none();
        }
        let Some(shortcut) = keys::shortcut(self.mode, key, modifiers) else {
            return Task::none();
        };
        match shortcut {
            Shortcut::Viewer(message) => self.viewer_message(message),
            Shortcut::Copy => self.update(Message::Copy),
            Shortcut::SaveFrame => self.save_frame(),
            Shortcut::ExportSteps => self.export_steps(),
            Shortcut::Headed(control) => self.control(control),
            Shortcut::ToggleShortcuts => {
                self.shortcuts = !self.shortcuts;
                Task::none()
            }
            Shortcut::ToggleTheme => {
                self.appearance = self.appearance.toggled();
                Task::none()
            }
            Shortcut::Mode(mode) => self.show(mode),
        }
    }

    fn viewer_message(&mut self, message: ViewerMessage) -> Task<Message> {
        let following = matches!(
            message,
            ViewerMessage::Select(_)
                | ViewerMessage::Previous
                | ViewerMessage::Next
                | ViewerMessage::First
                | ViewerMessage::NextFailure
        );
        if self.mode == Mode::Headed && following {
            self.headed.follow = false;
        }
        let Some((viewer, steps)) = self.steps_viewer() else {
            return Task::none();
        };
        viewer.update(message, steps);
        Task::none()
    }

    fn show(&mut self, mode: Mode) -> Task<Message> {
        self.mode = mode;
        self.nav = nav(mode);
        if mode == Mode::Review && self.review.pending.is_none() && !self.review.loading {
            return self.load_pending();
        }
        Task::none()
    }

    fn control(&mut self, control: Control) -> Task<Message> {
        let Some(connection) = self.headed.active else {
            return Task::none();
        };
        let Some(test) = self.headed.tests.get_mut(&connection) else {
            return Task::none();
        };
        if test.finished.is_some() {
            return Task::none();
        }
        let paused = test.paused.is_some();
        let reply = match (control, paused) {
            (Control::ResumeOrPause, true) => {
                test.step_mode = false;
                Some(HeadedReply::Run)
            }
            (Control::ResumeOrPause, false) => {
                test.pause_requested = true;
                None
            }
            (Control::StepOver, true) => Some(HeadedReply::Continue),
            (Control::StepInto, true) => Some(HeadedReply::StepInto),
            (Control::StepOver | Control::StepInto, false) => {
                test.pause_requested = true;
                None
            }
            (Control::RunToEnd, _) => {
                test.fast = true;
                test.step_mode = false;
                test.pause_requested = false;
                paused.then_some(HeadedReply::Run)
            }
        };
        let mut tasks = Vec::new();
        if let Some(reply) = reply {
            // Answering a pause settles what to do next, so an earlier request to pause
            // must not turn the next acknowledgement into another pause.
            test.pause_requested = false;
            test.paused = None;
            self.headed.follow = true;
            tasks.push(self.reply(connection, reply));
        }
        let waiting = self
            .headed
            .tests
            .get_mut(&connection)
            .filter(|test| test.unacked && test.hold().is_none());
        if let Some(test) = waiting {
            test.unacked = false;
            let ack = test.acknowledgement();
            tasks.push(self.reply(connection, ack));
        }
        Task::batch(tasks)
    }

    /// Applies one message.
    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Nav(event) => {
                let Some(sidebar::Output::Activated(mode)) = self.nav.update(event) else {
                    return Task::none();
                };
                self.show(mode)
            }
            Message::Key(key, modifiers) => self.shortcut(&key, modifiers),
            Message::ToggleTheme => {
                self.appearance = self.appearance.toggled();
                Task::none()
            }
            Message::ToggleShortcuts => {
                self.shortcuts = !self.shortcuts;
                Task::none()
            }
            Message::Dismiss => {
                self.notice = None;
                Task::none()
            }
            Message::TracePathChanged(path) => {
                self.trace.path_field = path;
                Task::none()
            }
            Message::OpenTrace => {
                let path = self.trace.path_field.trim();
                if path.is_empty() {
                    self.trace.error = Some("Type the path of an .iwtrace file".to_owned());
                    return Task::none();
                }
                self.open(PathBuf::from(path))
            }
            Message::TraceLoaded(result) => {
                self.trace.loading = false;
                match result {
                    Ok(model) => {
                        let count = model.steps.len();
                        let first = model.first_failure().unwrap_or(0);
                        self.trace.viewer = Viewer::default();
                        self.trace.viewer.select(first, count);
                        self.trace.model = Some(model);
                    }
                    Err(error) => self.trace.error = Some(error.to_string()),
                }
                Task::none()
            }
            Message::Trace(message) => {
                let steps = self.trace.model.as_ref().map_or(&[][..], |m| &m.steps);
                self.trace.viewer.update(message, steps);
                Task::none()
            }
            Message::Copy => {
                let Some(text) = self.copy_text() else {
                    self.note(
                        Tone::Warning,
                        "Nothing to copy: pick a node or select a step",
                    );
                    return Task::none();
                };
                self.update(Message::CopyText(text))
            }
            Message::CopyText(text) => {
                self.note(Tone::Success, format!("Copied {text}"));
                iced::clipboard::write(text)
            }
            Message::SaveFrame => self.save_frame(),
            Message::ExportSteps => self.export_steps(),
            Message::SaveAttachment(name) => self.save_attachment(&name),
            Message::Saved(result) => {
                match result {
                    Ok(path) => self.note(Tone::Success, format!("Saved {}", path.display())),
                    Err(error) => self.note(Tone::Danger, error.to_string()),
                }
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
                        self.inspector.error = None;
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
                        Some("Attach to an app in the inspector first".to_owned());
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
            Message::CopyCode => self.update(Message::CopyText(self.recorder.code.clone())),
            Message::ExpectVisible | Message::ExpectText => {
                let Some((inspection, picked)) = self
                    .inspector
                    .inspection
                    .clone()
                    .zip(self.inspector.picked.clone())
                else {
                    self.recorder.error = Some("Pick a node in the inspector first".to_owned());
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
                self.headed.follow = true;
                let count = self.headed.steps().len();
                self.headed.viewer = Viewer::default();
                self.headed.viewer.select(count.saturating_sub(1), count);
                Task::none()
            }
            Message::HeadedViewer(message) => {
                let previous = self.mode;
                self.mode = Mode::Headed;
                let task = self.viewer_message(message);
                self.mode = previous;
                task
            }
            Message::Control(control) => self.control(control),
            Message::Follow => {
                self.headed.follow = true;
                let count = self.headed.steps().len();
                self.headed.viewer.select(count.saturating_sub(1), count);
                Task::none()
            }
            Message::Replied(result) => {
                if let Err(error) = result {
                    self.headed.error = Some(error.to_string());
                }
                Task::none()
            }
            Message::SlowMoTick => {
                let waiting: Vec<(ConnectionId, HeadedReply)> = self
                    .headed
                    .tests
                    .iter_mut()
                    .filter(|(_, test)| test.unacked)
                    .map(|(connection, test)| {
                        test.unacked = false;
                        (*connection, test.acknowledgement())
                    })
                    .collect();
                Task::batch(
                    waiting
                        .into_iter()
                        .map(|(connection, reply)| self.reply(connection, reply)),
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
                        self.review.error = None;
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
                    self.coverage.error = Some("Type the path of a coverage file".to_owned());
                    return Task::none();
                }
                let path = PathBuf::from(path);
                self.open_coverage(path)
            }
            Message::CoverageLoaded(result) => {
                self.coverage.loading = false;
                match result {
                    Ok(report) => {
                        self.coverage.report = Some(report);
                        self.coverage.error = None;
                    }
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
                tree,
            } => {
                self.headed.tests.insert(
                    connection,
                    HeadedTest::new(test, step_mode, slow_mo, (frame, tree)),
                );
                if self.headed.active.is_none() {
                    self.headed.active = Some(connection);
                    self.headed.follow = true;
                }
                Task::none()
            }
            HeadedEvent::Paused { connection, at } => {
                if let Some(test) = self.headed.tests.get_mut(&connection) {
                    test.paused = Some(at);
                    test.step_mode = true;
                    test.pause_requested = false;
                }
                Task::none()
            }
            HeadedEvent::Step { connection, step } => {
                let Some(test) = self.headed.tests.get_mut(&connection) else {
                    return Task::none();
                };
                test.steps.push(*step);
                let count = test.steps.len();
                let hold = test.hold();
                if hold.is_some() {
                    test.unacked = true;
                }
                let reply = hold.is_none().then(|| test.acknowledgement());
                if self.headed.active == Some(connection) && self.headed.follow {
                    self.headed.viewer.select(count - 1, count);
                }
                match reply {
                    Some(reply) => self.reply(connection, reply),
                    None => Task::none(),
                }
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

    /// Key presses no widget took, and the slow-motion clock while a headed frame waits for
    /// its acknowledgement.
    pub fn subscription(&self) -> Subscription<Message> {
        let keys = iced::event::listen_with(|event, status, _window| match (event, status) {
            (
                iced::Event::Keyboard(iced::keyboard::Event::KeyPressed {
                    key,
                    modified_key,
                    modifiers,
                    ..
                }),
                iced::event::Status::Ignored,
            ) => {
                // With Control held the plain key names the shortcut, so Ctrl+Shift+D is
                // still D; without it the shifted key does, so Shift+/ is ?.
                let key = if modifiers.control() || modifiers.logo() {
                    key
                } else {
                    modified_key
                };
                Some(Message::Key(key, modifiers))
            }
            _ => None,
        });
        let delay = self
            .headed
            .tests
            .values()
            .filter(|test| test.unacked)
            .filter_map(HeadedTest::hold)
            .min();
        let slow = match delay {
            Some(delay) => iced::time::every(delay).map(|_| Message::SlowMoTick),
            None => Subscription::none(),
        };
        Subscription::batch([keys, slow])
    }
}

#[cfg(test)]
mod tests;
