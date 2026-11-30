//! Studio's state, messages and update.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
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
use crate::runner::{RunEvent, RunRequest, TestCase, command_line};
use crate::services::{Contents, FoundTrace, LiveHandle, Observed, SaveAnswer, Services};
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
    /// The file it is about, such as an export just written, which the status bar offers to
    /// show in its folder or copy.
    pub path: Option<PathBuf>,
}

/// Whether studio is listening for headed tests.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Listener {
    /// Not yet: it starts when the headed view is first shown.
    #[default]
    Off,
    /// Opening the socket.
    Starting,
    /// Tests can connect at this socket.
    Listening(PathBuf),
    /// The socket could not be opened, and why.
    Failed(String),
}

/// How a workspace test went in its last run from studio.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TestResult {
    /// In a run that has not reported it yet.
    Running,
    /// Passed.
    Passed,
    /// Failed.
    Failed,
}

/// The workspace's tests, as Playwright's UI mode lists a project's.
#[derive(Debug, Clone, Default)]
pub struct WorkspaceTests {
    /// Whether `cargo nextest list` is running.
    pub listing: bool,
    /// The tests, once listed.
    pub tests: Option<Vec<TestCase>>,
    /// Only tests whose name contains this are listed.
    pub filter: String,
    /// How each test went in its last run.
    pub results: BTreeMap<TestCase, TestResult>,
    /// The command of the run under way, shown as it was run.
    pub running: Option<String>,
    /// The command of the last run, kept once it ends.
    pub last_command: Option<String>,
    /// Whether runs pause before each test's first step.
    pub step: bool,
    /// What went wrong listing or running.
    pub error: Option<String>,
    /// What the last run printed outside any test, such as compile errors.
    pub output: Vec<String>,
    /// What each test printed in the last run that ran it.
    pub test_output: BTreeMap<TestCase, Vec<String>>,
    /// The test whose output is shown.
    pub selected: Option<TestCase>,
    /// Binaries whose tests are folded away.
    pub folded: std::collections::BTreeSet<String>,
    /// Whether a change to the sources reruns the last run.
    pub watch: bool,
    /// Whether a change arrived during a run, so the run is repeated when it ends.
    pub rerun_pending: bool,
    /// The last run, for Rerun and watch mode.
    pub last_request: Option<RunRequest>,
    /// Stops the run under way; dropping it stops the run too.
    pub run_handle: Option<iced::task::Handle>,
    /// Stops watching the sources.
    pub watch_handle: Option<iced::task::Handle>,
}

/// The most lines of output studio keeps for one run or one test.
pub const OUTPUT_LINES: usize = 4000;

fn keep_line(lines: &mut Vec<String>, line: String) {
    if lines.len() >= OUTPUT_LINES {
        lines.remove(0);
    }
    lines.push(line);
}

impl WorkspaceTests {
    /// The tests the filter lets through.
    #[must_use]
    pub fn visible(&self) -> Vec<&TestCase> {
        let filter = self.filter.trim().to_lowercase();
        self.tests
            .iter()
            .flatten()
            .filter(|t| filter.is_empty() || t.id().to_lowercase().contains(&filter))
            .collect()
    }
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
    /// The slow-motion hold of one headed test's frame passed.
    SlowMoTick {
        /// The test.
        connection: ConnectionId,
        /// How many steps it had sent when the frame arrived.
        frame: usize,
    },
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
    /// Draws the diff over review's actual image, or stops.
    ToggleDiff,
    /// Asks for a trace to open.
    PickTrace,
    /// The file dialog closed, with the trace chosen.
    TracePicked(Result<Option<PathBuf>, StudioError>),
    /// A file was dropped on the window.
    FileDropped(PathBuf),
    /// Looks for traces under the output directory again.
    FindTraces,
    /// The traces under the output directory, newest first.
    TracesFound(Result<Vec<FoundTrace>, StudioError>),
    /// Opens this trace.
    OpenPath(PathBuf),
    /// The save dialog closed, with where to write `Contents`.
    SaveTo {
        /// How the dialog ended.
        answer: Result<SaveAnswer, StudioError>,
        /// What to write.
        contents: Contents,
        /// Where it goes when there is no dialog to ask with.
        suggested: PathBuf,
    },
    /// Opens a folder in the file manager.
    OpenFolder(PathBuf),
    /// Something done outside the window finished; an error goes to the status bar.
    Done(Result<(), StudioError>),
    /// Starts listening for headed tests again after a failure.
    Listen,
    /// Opens the shown headed test's steps in the trace viewer.
    OpenAsTrace,
    /// Lists the workspace's tests with `cargo nextest list`.
    ListTests,
    /// The workspace's tests arrived.
    TestsListed(Result<Vec<TestCase>, StudioError>),
    /// The tests filter changed.
    TestFilter(String),
    /// Runs one test headed, or every listed one when `None`.
    RunTests(Option<TestCase>),
    /// Whether runs pause before each test's first step.
    StepThrough(bool),
    /// A run reported.
    Ran(RunEvent),
    /// Stops the run under way.
    StopRun,
    /// Runs the tests that failed in the last run again.
    RerunFailed,
    /// Turns watch mode on or off.
    Watch(bool),
    /// A source file changed while watching.
    SourcesChanged,
    /// Shows a workspace test's output.
    SelectTest(TestCase),
    /// Folds or unfolds a binary's tests.
    ToggleBinary(String),
    /// Writes the shown headed test as a trace file.
    SaveTrace,
    /// Asks for review's output directory.
    ChooseOutDir,
    /// The folder dialog closed.
    OutDirChosen(Result<Option<PathBuf>, StudioError>),
    /// A node was picked from the inspector's tree.
    InspectorPick(icedwright_semantics::NodeId),
    /// Shows the run's output, or the shown test's steps.
    ShowOutput(bool),
    /// Shows the tests list, or the shown test, in a narrow window.
    NarrowTests(bool),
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
    /// Traces found under the output directory, newest first.
    pub recent: Vec<FoundTrace>,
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
    /// Whether tests can connect.
    pub listener: Listener,
    /// Whether the shown test's run output replaces its steps.
    pub show_output: bool,
    /// What a narrow window shows: the tests list or the shown test.
    pub narrow_tests: bool,
    /// The workspace's tests, to run headed from studio.
    pub workspace: WorkspaceTests,
}

impl Default for HeadedView {
    fn default() -> Self {
        Self {
            tests: BTreeMap::new(),
            active: None,
            error: None,
            viewer: Viewer::default(),
            follow: true,
            listener: Listener::Off,
            show_output: false,
            narrow_tests: true,
            workspace: WorkspaceTests::default(),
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
    /// Whether the diff is drawn over the actual image.
    pub show_diff: bool,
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
                show_diff: true,
                ..ReviewView::default()
            },
            coverage: CoverageView::default(),
        };
        studio.recorder.code = studio.emit();
        let task = match start {
            StartMode::Empty => studio.find_traces(),
            StartMode::Trace(path) => studio.open(path),
            StartMode::Attach { socket } => {
                studio.inspector.socket = socket
                    .as_ref()
                    .map(|s| s.display().to_string())
                    .unwrap_or_default();
                studio.connect(socket)
            }
            StartMode::Headed => studio.listen(),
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
            path: None,
        });
    }

    /// Where traces are written, which the trace page lists and the file dialog opens at.
    pub(crate) fn traces_dir(&self) -> &Path {
        &self.services.dirs.traces
    }

    fn find_traces(&mut self) -> Task<Message> {
        let found = self
            .services
            .traces
            .discover(self.traces_dir().to_path_buf());
        Task::future(found).map(Message::TracesFound)
    }

    /// Starts listening for headed tests, unless studio already is or is starting to.
    fn listen(&mut self) -> Task<Message> {
        if matches!(
            self.headed.listener,
            Listener::Starting | Listener::Listening(_)
        ) {
            return Task::none();
        }
        self.headed.listener = Listener::Starting;
        Task::run(self.services.headed.listen(), Message::Headed)
    }

    /// Asks where to save `contents`, suggesting `suggested`, and says so while it asks.
    fn save_as(&mut self, suggested: PathBuf, contents: Contents) -> Task<Message> {
        self.note(Tone::Info, "Choosing where to save...");
        let dialog = self.services.desktop.save_as(suggested.clone());
        Task::future(dialog).map(move |answer| Message::SaveTo {
            answer,
            contents: contents.clone(),
            suggested: suggested.clone(),
        })
    }

    /// The shown headed test as a trace file, with its frames and trees.
    fn headed_trace(&self) -> Option<(PathBuf, Contents)> {
        let test = self.headed.shown()?;
        let dir = export::for_headed(&self.services.exports.root(), &test.test);
        let name = format!("{}.iwtrace", export::file_stem(&test.test));
        Some((
            dir.join(name),
            Contents::Trace(Box::new(export::HeadedRun {
                test: test.test.clone(),
                failure: test.finished.clone().flatten(),
                boot_frame: test.boot_frame.clone(),
                boot_tree: Arc::clone(&test.boot_tree),
                steps: test.steps.clone(),
            })),
        ))
    }

    /// Starts `request`, which can be stopped through the handle it keeps.
    fn start_run(&mut self, request: RunRequest) -> Task<Message> {
        let workspace = &mut self.headed.workspace;
        let marked: Vec<TestCase> = if request.tests.is_empty() {
            workspace.tests.clone().unwrap_or_default()
        } else {
            request.tests.clone()
        };
        for test in marked {
            workspace.results.insert(test.clone(), TestResult::Running);
            workspace.test_output.remove(&test);
        }
        let command = command_line(&request);
        workspace.running = Some(command.clone());
        workspace.last_command = Some(command);
        workspace.last_request = Some(request.clone());
        workspace.output.clear();
        workspace.error = None;
        workspace.rerun_pending = false;
        let (run, handle) = Task::run(self.services.runner.run(request), Message::Ran).abortable();
        workspace.run_handle = Some(handle.abort_on_drop());
        let listening = self.listen();
        Task::batch([listening, run])
    }

    /// The headed test shown, as a trace the trace viewer can open.
    fn headed_as_trace(&self) -> Option<TraceModel> {
        let test = self.headed.shown()?;
        Some(TraceModel {
            meta: icedwright_trace::TraceMeta {
                test: test.test.clone(),
                failure: test.finished.clone().flatten(),
                ..icedwright_trace::TraceMeta::default()
            },
            written_by: "a headed run in studio".to_owned(),
            frames_dropped: 0,
            steps: test.steps.clone(),
            attachments: Vec::new(),
        })
    }

    fn run_tests(&mut self, only: Option<TestCase>) -> Task<Message> {
        let workspace = &mut self.headed.workspace;
        if workspace.running.is_some() {
            return Task::none();
        }
        let tests: Vec<TestCase> = match only {
            Some(test) => vec![test],
            None if workspace.filter.trim().is_empty() => Vec::new(),
            None => workspace.visible().into_iter().cloned().collect(),
        };
        let request = RunRequest {
            tests,
            step: workspace.step,
        };
        self.start_run(request)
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
        // While the list reloads after a decision it still holds the entry just decided.
        if self.review.deciding || self.review.loading {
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
                    .and_then(|bytes| CoverageReport::load(&bytes).map_err(StudioError::from))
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
                let dir = match &self.trace.path {
                    Some(path) => export::beside_trace(path),
                    None => export::for_headed(&self.services.exports.root(), &model.meta.test),
                };
                Some((dir, model.meta.test.clone()))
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
        self.save_as(dir.join(name), Contents::Frame(frame))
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
        self.save_as(dir.join("steps.md"), Contents::Bytes(list.into_bytes()))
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
        self.save_as(dir.join(name), bytes)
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
            Shortcut::OpenTrace => self.update(Message::PickTrace),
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
            // Past the last step is the step a paused test waits before: back to live.
            let pending =
                matches!(message, ViewerMessage::Select(i) if i >= self.headed.steps().len());
            if pending {
                return self.update(Message::Follow);
            }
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
        match mode {
            Mode::Review if self.review.pending.is_none() && !self.review.loading => {
                self.load_pending()
            }
            Mode::Headed if self.headed.listener == Listener::Off => self.listen(),
            _ => Task::none(),
        }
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
                    Err(error) => {
                        let path = self.trace.path.clone().unwrap_or_default();
                        self.trace.error = Some(crate::model::open_error(&path, &error));
                    }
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
                    Ok(path) => {
                        self.notice = Some(Notice {
                            tone: Tone::Success,
                            text: format!("Saved {}", path.display()),
                            path: Some(path),
                        });
                    }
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
            Message::SlowMoTick { connection, frame } => {
                let Some(test) = self
                    .headed
                    .tests
                    .get_mut(&connection)
                    .filter(|test| test.unacked && test.steps.len() == frame)
                else {
                    return Task::none();
                };
                test.unacked = false;
                let reply = test.acknowledgement();
                self.reply(connection, reply)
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
            Message::ToggleDiff => {
                self.review.show_diff = !self.review.show_diff;
                Task::none()
            }
            Message::PickTrace => {
                let dir = self
                    .trace
                    .path
                    .as_ref()
                    .and_then(|p| p.parent().map(PathBuf::from))
                    .unwrap_or_else(|| self.traces_dir().to_path_buf());
                Task::future(self.services.desktop.pick_trace(dir)).map(Message::TracePicked)
            }
            Message::TracePicked(Ok(Some(path))) | Message::OpenPath(path) => {
                let shown = self.show(Mode::Trace);
                Task::batch([shown, self.open(path)])
            }
            Message::TracePicked(Ok(None)) => Task::none(),
            Message::TracePicked(Err(error)) | Message::Done(Err(error)) => {
                self.note(Tone::Danger, error.to_string());
                Task::none()
            }
            Message::Done(Ok(())) => Task::none(),
            Message::FileDropped(path) => {
                if path.extension().is_none_or(|e| e != "iwtrace") {
                    self.note(
                        Tone::Warning,
                        format!(
                            "{} is not a trace; studio opens .iwtrace files",
                            path.display()
                        ),
                    );
                    return Task::none();
                }
                self.update(Message::OpenPath(path))
            }
            Message::FindTraces => self.find_traces(),
            Message::TracesFound(result) => {
                match result {
                    Ok(found) => self.trace.recent = found,
                    Err(error) => self.note(Tone::Warning, error.to_string()),
                }
                Task::none()
            }
            Message::SaveTo {
                answer,
                contents,
                suggested,
            } => {
                let path = match answer {
                    Ok(SaveAnswer::Chosen(path)) => path,
                    Ok(SaveAnswer::NoDialog) => suggested,
                    Ok(SaveAnswer::Cancelled) => {
                        self.note(Tone::Neutral, "Not saved");
                        return Task::none();
                    }
                    Err(error) => {
                        self.note(Tone::Danger, format!("Not saved: {error}"));
                        return Task::none();
                    }
                };
                self.note(Tone::Info, format!("Saving {}...", path.display()));
                Task::future(self.services.exports.write(path, contents)).map(Message::Saved)
            }
            Message::SaveTrace => {
                let Some((path, contents)) = self.headed_trace() else {
                    return Task::none();
                };
                self.save_as(path, contents)
            }
            Message::StopRun => {
                let workspace = &mut self.headed.workspace;
                let Some(handle) = workspace.run_handle.take() else {
                    return Task::none();
                };
                handle.abort();
                workspace.running = None;
                workspace.rerun_pending = false;
                workspace
                    .results
                    .retain(|_, result| *result != TestResult::Running);
                self.note(Tone::Neutral, "Stopped the run");
                Task::none()
            }
            Message::RerunFailed => {
                let workspace = &self.headed.workspace;
                let failed: Vec<TestCase> = workspace
                    .results
                    .iter()
                    .filter(|(_, result)| **result == TestResult::Failed)
                    .map(|(test, _)| test.clone())
                    .collect();
                if failed.is_empty() || workspace.running.is_some() {
                    return Task::none();
                }
                let step = workspace.step;
                self.start_run(RunRequest {
                    tests: failed,
                    step,
                })
            }
            Message::Watch(on) => {
                let workspace = &mut self.headed.workspace;
                workspace.watch = on;
                if !on {
                    workspace.watch_handle = None;
                    return Task::none();
                }
                let changes = self.services.watcher.watch();
                let (task, handle) = Task::run(changes, |()| Message::SourcesChanged).abortable();
                self.headed.workspace.watch_handle = Some(handle.abort_on_drop());
                task
            }
            Message::SourcesChanged => {
                let workspace = &mut self.headed.workspace;
                if !workspace.watch {
                    return Task::none();
                }
                if workspace.running.is_some() {
                    workspace.rerun_pending = true;
                    return Task::none();
                }
                let Some(request) = workspace.last_request.clone() else {
                    return Task::none();
                };
                self.start_run(request)
            }
            Message::SelectTest(test) => {
                let connection = self
                    .headed
                    .tests
                    .iter()
                    .rev()
                    .find(|(_, t)| test.is(&t.test))
                    .map(|(id, _)| *id);
                self.headed.workspace.selected = Some(test);
                self.headed.narrow_tests = false;
                match connection {
                    Some(connection) => {
                        self.headed.show_output = false;
                        self.update(Message::HeadedTab(connection))
                    }
                    None => {
                        self.headed.show_output = true;
                        Task::none()
                    }
                }
            }
            Message::ShowOutput(show) => {
                self.headed.show_output = show;
                Task::none()
            }
            Message::NarrowTests(show) => {
                self.headed.narrow_tests = show;
                Task::none()
            }
            Message::ToggleBinary(binary) => {
                let folded = &mut self.headed.workspace.folded;
                if !folded.remove(&binary) {
                    folded.insert(binary);
                }
                Task::none()
            }
            Message::ChooseOutDir => {
                let dir = PathBuf::from(self.review.out_dir.trim());
                Task::future(self.services.desktop.pick_folder(dir)).map(Message::OutDirChosen)
            }
            Message::OutDirChosen(Ok(Some(dir))) => {
                self.review.out_dir = dir.display().to_string();
                self.load_pending()
            }
            Message::OutDirChosen(Ok(None)) => Task::none(),
            Message::OutDirChosen(Err(error)) => {
                self.note(Tone::Warning, error.to_string());
                Task::none()
            }
            Message::InspectorPick(node) => {
                self.inspector.picked = self
                    .inspector
                    .inspection
                    .as_ref()
                    .and_then(|inspection| inspect::picked(&inspection.tree, node));
                Task::none()
            }
            Message::OpenFolder(dir) => {
                Task::future(self.services.desktop.open_folder(dir)).map(Message::Done)
            }
            Message::Listen => {
                if matches!(self.headed.listener, Listener::Failed(_)) {
                    self.headed.listener = Listener::Off;
                }
                self.listen()
            }
            Message::OpenAsTrace => {
                let Some(model) = self.headed_as_trace() else {
                    return Task::none();
                };
                let count = model.steps.len();
                let first = model.first_failure().unwrap_or(0);
                self.trace.viewer = Viewer::default();
                self.trace.viewer.select(first, count);
                self.trace.path = None;
                self.trace.error = None;
                self.trace.model = Some(Arc::new(model));
                self.show(Mode::Trace)
            }
            Message::ListTests => {
                let workspace = &mut self.headed.workspace;
                if workspace.listing {
                    return Task::none();
                }
                workspace.listing = true;
                workspace.error = None;
                Task::future(self.services.runner.list()).map(Message::TestsListed)
            }
            Message::TestsListed(result) => {
                let workspace = &mut self.headed.workspace;
                workspace.listing = false;
                match result {
                    Ok(tests) => workspace.tests = Some(tests),
                    Err(error) => workspace.error = Some(error.to_string()),
                }
                Task::none()
            }
            Message::TestFilter(filter) => {
                self.headed.workspace.filter = filter;
                Task::none()
            }
            Message::StepThrough(step) => {
                self.headed.workspace.step = step;
                Task::none()
            }
            Message::RunTests(only) => self.run_tests(only),
            Message::Ran(event) => {
                let workspace = &mut self.headed.workspace;
                match event {
                    RunEvent::Retrying { test, .. } => {
                        workspace.results.insert(test, TestResult::Running);
                    }
                    RunEvent::Ended { test, passed } => {
                        let result = if passed {
                            TestResult::Passed
                        } else {
                            TestResult::Failed
                        };
                        workspace.results.insert(test, result);
                    }
                    RunEvent::Output { test, line } => match test {
                        Some(test) => {
                            keep_line(workspace.test_output.entry(test).or_default(), line);
                        }
                        None => keep_line(&mut workspace.output, line),
                    },
                    RunEvent::Finished { success } => {
                        workspace.running = None;
                        workspace.run_handle = None;
                        // A test nextest never reported on did not run, as when the build
                        // failed; the run's output says why.
                        workspace
                            .results
                            .retain(|_, result| *result != TestResult::Running);
                        let (tone, line) = if success {
                            (Tone::Success, "The run passed")
                        } else {
                            (Tone::Danger, "The run failed")
                        };
                        let again = std::mem::take(&mut workspace.rerun_pending)
                            .then(|| workspace.last_request.clone())
                            .flatten();
                        self.note(tone, line);
                        if let Some(request) = again {
                            return self.start_run(request);
                        }
                    }
                    RunEvent::Failed(error) => {
                        workspace.running = None;
                        workspace.run_handle = None;
                        workspace
                            .results
                            .retain(|_, result| *result != TestResult::Running);
                        workspace.error = Some(error.to_string());
                    }
                }
                Task::none()
            }
        }
    }

    fn headed_event(&mut self, event: HeadedEvent) -> Task<Message> {
        match event {
            HeadedEvent::Listening(path) => {
                self.headed.listener = Listener::Listening(path);
                Task::none()
            }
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
                let shown_ended = self
                    .headed
                    .active
                    .and_then(|active| self.headed.tests.get(&active))
                    .is_none_or(|shown| shown.finished.is_some());
                if shown_ended {
                    self.headed.active = Some(connection);
                    self.headed.follow = true;
                    self.headed.narrow_tests = false;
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
                if self.headed.listener == Listener::Starting {
                    self.headed.listener = Listener::Failed(error.to_string());
                } else {
                    self.headed.error = Some(error.to_string());
                }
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
            (iced::Event::Window(iced::window::Event::FileDropped(path)), _) => {
                Some(Message::FileDropped(path))
            }
            _ => None,
        });
        // One timer per held frame, keyed by its test and step count, so each starts when its
        // frame arrives and runs for that test's own hold.
        let holds = self
            .headed
            .tests
            .iter()
            .filter(|(_, test)| test.unacked)
            .filter_map(|(connection, test)| {
                let hold = test.hold()?;
                Some(
                    iced::time::every(hold)
                        .with((*connection, test.steps.len()))
                        .map(|((connection, frame), _)| Message::SlowMoTick { connection, frame }),
                )
            });
        Subscription::batch(std::iter::once(keys).chain(holds))
    }
}

#[cfg(test)]
mod tests;
