//! What studio's own tests share: the `todo` example in a harness, a trace written from it,
//! and fakes for studio's services.

#![allow(dead_code, reason = "each suite uses its own subset of these helpers")]

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use futures::future::BoxFuture;
use futures::stream::BoxStream;
use futures::{FutureExt as _, StreamExt as _};
use icedwright::EnvOverrides;
use icedwright::prelude::*;
use icedwright::units::{Logical, Point, Rect, Size};
use icedwright_insight::out_dir::OutDirs;
use icedwright_semantics::SemanticTree;
use icedwright_studio::coverage::FsCoverage;
use icedwright_studio::headed::{ConnectionId, HeadedEvent, HeadedListener, HeadedReply};
use icedwright_studio::review::FsSnapshots;
use icedwright_studio::runner::{RunEvent, RunRequest, TestCase, TestRunner};
use icedwright_studio::viewer::StepTimes;
use icedwright_studio::{
    Appearance, Contents, Desktop, Exports, FoundTrace, LiveApp, LiveHandle, LiveSnapshot, Message,
    NoHeaded, Observed, RemoteConnector, SaveAnswer, Services, SourceWatcher, StartMode, Studio,
    StudioError, TraceSource,
};
use icedwright_trace::{TraceConfig, TraceMode};
use todo::store::MemoryStore;
use todo::{Annotations, Ids};

/// The annotated `todo` example with an empty list.
pub fn todo()
-> icedwright::Result<Harness<impl TestProgram<State = todo::Todo, Message = todo::Message>>> {
    Harness::builder(todo::program(
        Box::new(MemoryStore::new(Vec::new())),
        Annotations::On,
    ))
    .size((640.0, 480.0))
    .build()
}

fn traces_under(dir: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut dirs = vec![dir.to_path_buf()];
    while let Some(dir) = dirs.pop() {
        for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                dirs.push(path);
            } else if path.extension().is_some_and(|e| e == "iwtrace") {
                found.push(path);
            }
        }
    }
    found
}

fn other(message: String) -> icedwright::Error {
    icedwright::Error::other(std::io::Error::other(message))
}

/// The session the fixture trace records, run in a thread whose name the harness turns into
/// the trace's file name.
fn record_todo_session(dir: &Path) -> icedwright::Result<()> {
    let program = todo::program(Box::new(MemoryStore::new(Vec::new())), Annotations::On);
    let mut ui = Harness::builder(program)
        .size((640.0, 480.0))
        .trace(TraceConfig::new().mode(TraceMode::Always).out_dir(dir))
        .build()?;
    ui.get_by_test_id(Ids::NewItem)
        .into_role::<role::TextBox>()
        .fill("Buy milk")?;
    ui.get_by_role(role::Button).name("Add").click()?;
    ui.get_by_role(role::CheckBox).name("Buy milk").check()?;
    let missing = expect(ui.get_by_role(role::CheckBox).name("Water the beans"))
        .timeout(VirtualDuration::from_millis(100))
        .to_be_visible();
    if missing.is_ok() {
        return Err(other("the planted failure must fail".to_owned()));
    }
    Ok(())
}

/// Where the harness may have written a trace configured for `dir`: `ICEDWRIGHT_TRACE_DIR` and
/// `ICEDWRIGHT_OUT_DIR` win over the configured directory, and a relative directory under
/// `target/` is taken from the target directory the test binary was built into.
fn trace_roots(dir: &Path) -> Vec<PathBuf> {
    let env = EnvOverrides::from_env().ok();
    let mut roots = vec![dir.to_path_buf()];
    roots.extend(env.and_then(|e| e.trace_dir.clone()));
    roots.extend(env.and_then(|e| e.out_dir.clone()));
    let resolved: Vec<PathBuf> = roots
        .iter()
        .map(|root| icedwright::testing::resolve_out_dir(root))
        .filter(|resolved| !roots.contains(resolved))
        .collect();
    roots.extend(resolved);
    roots
}

/// A trace of a `todo` session: fill the new item, add it, tick it, and an `expect` that
/// fails. Written by the harness itself, so studio reads exactly what tests leave behind. The
/// trace is found wherever the environment sends it and removed once read, so it never
/// counts as one of the run's own traces.
pub fn todo_trace(name: &str) -> icedwright::Result<Vec<u8>> {
    record_trace(name, record_todo_session)
}

/// The trace `session` writes when it runs a harness traced into the directory it is given,
/// in a thread named so the trace's file name is fixed. The trace is found wherever the
/// environment sends it and removed once read.
///
/// A shared `ICEDWRIGHT_TRACE_DIR` sends every test process's fixture to the same file, so
/// recording, reading and removing it happen under a lock held across processes.
pub fn record_trace(
    name: &str,
    session: fn(&Path) -> icedwright::Result<()>,
) -> icedwright::Result<Vec<u8>> {
    let lock = std::fs::File::create(
        std::env::temp_dir().join(format!("icedwright-studio-fixture-{name}.lock")),
    )?;
    lock.lock()?;
    let recorded = record_locked(name, session);
    lock.unlock()?;
    recorded
}

fn record_locked(
    name: &str,
    session: fn(&Path) -> icedwright::Result<()>,
) -> icedwright::Result<Vec<u8>> {
    let dir = std::env::temp_dir().join(format!("icedwright-studio-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let file = format!("fixture_{name}.iwtrace");
    let recorded = std::thread::Builder::new()
        .name(format!("studio_fixture::fixture_{name}"))
        .spawn({
            let dir = dir.clone();
            move || session(&dir).map_err(|e| e.to_string())
        })?
        .join()
        .map_err(|_| other("the fixture session panicked".to_owned()))?;
    recorded.map_err(other)?;
    let roots = trace_roots(&dir);
    let found: Vec<PathBuf> = roots
        .iter()
        .flat_map(|root| traces_under(root))
        .filter(|path| path.file_name().is_some_and(|n| n == file.as_str()))
        .collect();
    let Some(path) = found.first() else {
        return Err(other(format!(
            "no {file} under {roots:?}; ICEDWRIGHT_TRACE must not turn tracing off for studio's tests"
        )));
    };
    let bytes = std::fs::read(path)?;
    let stem = format!("fixture_{name}.");
    for dir in found.iter().filter_map(|path| path.parent()) {
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let left = entry.path();
            if left
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with(&stem))
            {
                let _ = std::fs::remove_file(left);
            }
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
    Ok(bytes)
}

/// Serves one trace's bytes for any path.
#[derive(Debug, Clone)]
pub struct FakeTraces(pub Vec<u8>);

impl TraceSource for FakeTraces {
    fn read(&self, _: &Path) -> BoxFuture<'static, Result<Vec<u8>, StudioError>> {
        let bytes = self.0.clone();
        async move { Ok(bytes) }.boxed()
    }

    fn discover(&self, _: PathBuf) -> BoxFuture<'static, Result<Vec<FoundTrace>, StudioError>> {
        async { Ok(Vec::new()) }.boxed()
    }
}

/// Serves one trace's bytes for any path, and lists `found` as the traces on disk.
#[derive(Debug, Clone)]
pub struct ListedTraces {
    pub bytes: Vec<u8>,
    pub found: Vec<FoundTrace>,
}

impl TraceSource for ListedTraces {
    fn read(&self, path: &Path) -> BoxFuture<'static, Result<Vec<u8>, StudioError>> {
        let bytes = self.bytes.clone();
        let path = path.display().to_string();
        async move {
            if path.contains("damaged") {
                return Ok(b"PK\x03\x04 this is not a trace".to_vec());
            }
            Ok(bytes)
        }
        .boxed()
    }

    fn discover(&self, _: PathBuf) -> BoxFuture<'static, Result<Vec<FoundTrace>, StudioError>> {
        let found = self.found.clone();
        async move { Ok(found) }.boxed()
    }
}

/// A trace source whose read never finishes, so studio stays on its loading state.
#[derive(Debug, Clone, Copy)]
pub struct Forever;

impl TraceSource for Forever {
    fn read(&self, _: &Path) -> BoxFuture<'static, Result<Vec<u8>, StudioError>> {
        futures::future::pending().boxed()
    }

    fn discover(&self, _: PathBuf) -> BoxFuture<'static, Result<Vec<FoundTrace>, StudioError>> {
        async { Ok(Vec::new()) }.boxed()
    }
}

/// A desktop whose save dialog accepts the suggested path, whose open dialog picks
/// `picked`, and which records the folders it was asked to open.
#[derive(Debug, Clone, Default)]
pub struct FakeDesktop {
    pub picked: Option<PathBuf>,
    pub opened: Arc<Mutex<Vec<PathBuf>>>,
}

impl Desktop for FakeDesktop {
    fn pick_trace(&self, _: PathBuf) -> BoxFuture<'static, Result<Option<PathBuf>, StudioError>> {
        let picked = self.picked.clone();
        async move { Ok(picked) }.boxed()
    }

    fn pick_folder(&self, _: PathBuf) -> BoxFuture<'static, Result<Option<PathBuf>, StudioError>> {
        let picked = self.picked.clone();
        async move { Ok(picked) }.boxed()
    }

    fn save_as(&self, suggested: PathBuf) -> BoxFuture<'static, Result<SaveAnswer, StudioError>> {
        async move { Ok(SaveAnswer::Chosen(suggested)) }.boxed()
    }

    fn open_folder(&self, dir: PathBuf) -> BoxFuture<'static, Result<(), StudioError>> {
        if let Ok(mut opened) = self.opened.lock() {
            opened.push(dir);
        }
        async { Ok(()) }.boxed()
    }
}

/// A source watcher that never sees a change.
#[derive(Debug, Clone, Copy, Default)]
pub struct StillSources;

impl SourceWatcher for StillSources {
    fn watch(&self) -> BoxStream<'static, ()> {
        futures::stream::pending().boxed()
    }
}

/// A runner that lists `tests` and reports `events` for any run, recording each request.
#[derive(Debug, Clone, Default)]
pub struct FakeRunner {
    pub tests: Vec<TestCase>,
    pub events: Vec<RunEvent>,
    pub runs: Arc<Mutex<Vec<RunRequest>>>,
}

impl TestRunner for FakeRunner {
    fn list(&self) -> BoxFuture<'static, Result<Vec<TestCase>, StudioError>> {
        let tests = self.tests.clone();
        async move { Ok(tests) }.boxed()
    }

    fn run(&self, request: RunRequest) -> BoxStream<'static, RunEvent> {
        if let Ok(mut runs) = self.runs.lock() {
            runs.push(request);
        }
        futures::stream::iter(self.events.clone()).boxed()
    }
}

/// An app that answers with fixed snapshots and, when recording, a scripted session. It
/// stands in for `icedwright-remote`'s in-process `HarnessConnection`, which is not built.
#[derive(Debug, Clone)]
pub struct FakeApp {
    pub tree: SemanticTree,
    pub frame: Option<icedwright::Frame>,
    pub session: Vec<Observed>,
}

impl LiveApp for FakeApp {
    fn snapshot(&self) -> BoxFuture<'static, Result<LiveSnapshot, StudioError>> {
        let snapshot = LiveSnapshot {
            tree: self.tree.clone(),
            frame: self.frame.clone(),
        };
        async move { Ok(snapshot) }.boxed()
    }

    fn record(&self) -> BoxFuture<'static, Result<BoxStream<'static, Observed>, StudioError>> {
        let session = self.session.clone();
        async move { Ok(futures::stream::iter(session).boxed()) }.boxed()
    }
}

/// [`FakeApp`] whose recording stays open after its session, as a real app's does until the
/// person stops it.
#[derive(Debug, Clone)]
pub struct StillRecording(pub FakeApp);

impl LiveApp for StillRecording {
    fn snapshot(&self) -> BoxFuture<'static, Result<LiveSnapshot, StudioError>> {
        self.0.snapshot()
    }

    fn record(&self) -> BoxFuture<'static, Result<BoxStream<'static, Observed>, StudioError>> {
        let session = self.0.session.clone();
        async move {
            Ok(futures::stream::iter(session)
                .chain(futures::stream::pending())
                .boxed())
        }
        .boxed()
    }
}

impl RemoteConnector for StillRecording {
    fn connect(&self, _: Option<PathBuf>) -> BoxFuture<'static, Result<LiveHandle, StudioError>> {
        let app: Arc<dyn LiveApp> = Arc::new(self.clone());
        async move { Ok(LiveHandle(app)) }.boxed()
    }
}

impl RemoteConnector for FakeApp {
    fn connect(&self, _: Option<PathBuf>) -> BoxFuture<'static, Result<LiveHandle, StudioError>> {
        let app: Arc<dyn LiveApp> = Arc::new(self.clone());
        async move { Ok(LiveHandle(app)) }.boxed()
    }
}

/// A headed listener with a fixed list of events, which keeps every reply studio sends.
#[derive(Debug, Clone, Default)]
pub struct FakeHeaded {
    pub events: Vec<HeadedEvent>,
    pub replies: Arc<Mutex<Vec<(ConnectionId, HeadedReply)>>>,
}

impl FakeHeaded {
    pub fn replies(&self) -> Vec<(ConnectionId, HeadedReply)> {
        self.replies.lock().map(|r| r.clone()).unwrap_or_default()
    }
}

impl HeadedListener for FakeHeaded {
    /// Says it listens, as the socket listener does once bound, then sends the events; a
    /// script that starts with a failure stands for a socket that could not open.
    fn listen(&self) -> BoxStream<'static, HeadedEvent> {
        let refused = matches!(self.events.first(), Some(HeadedEvent::Failed(_)));
        let listening = (!refused).then(|| {
            HeadedEvent::Listening(PathBuf::from("/run/user/1000/icedwright/studio.sock"))
        });
        futures::stream::iter(listening.into_iter().chain(self.events.clone())).boxed()
    }

    fn reply(
        &self,
        connection: ConnectionId,
        reply: HeadedReply,
    ) -> BoxFuture<'static, Result<(), StudioError>> {
        if let Ok(mut replies) = self.replies.lock() {
            replies.push((connection, reply));
        }
        async { Ok(()) }.boxed()
    }
}

/// The todo app with two items, one ticked, as the inspector sees it.
pub fn todo_app() -> icedwright::Result<FakeApp> {
    let mut todo = todo()?;
    for title in ["Buy milk", "Water the beans"] {
        todo.get_by_test_id(Ids::NewItem)
            .into_role::<role::TextBox>()
            .fill(title)?;
        todo.get_by_role(role::Button).name("Add").click()?;
    }
    todo.get_by_role(role::CheckBox).name("Buy milk").check()?;
    let tree = todo.tree()?;
    let window = todo.main_window()?.id();
    let frame = todo.render(window)?;
    Ok(FakeApp {
        tree: (*tree).clone(),
        frame: Some(frame),
        session: Vec::new(),
    })
}

/// Where a point of a frame `frame` logical pixels big is drawn on screen inside the studio
/// image `image`: inset by the stage's gap, scaled to fit and centred, as studio's compare
/// view draws it.
pub fn on_image(
    image: icedwright::units::Rect,
    frame: Size,
    point: icedwright::units::Point,
) -> Logical<icedwright::units::Point> {
    const INSET: f32 = 12.0;
    let width = (image.width - 2.0 * INSET).max(0.0);
    let height = (image.height - 2.0 * INSET).max(0.0);
    let scale = (width / frame.width).min(height / frame.height);
    let left = INSET + (width - frame.width * scale) / 2.0;
    let top = INSET + (height - frame.height * scale) / 2.0;
    Logical(icedwright::units::Point::new(
        left + point.x * scale,
        top + point.y * scale,
    ))
}

/// An app with nothing to say, for suites that do not attach.
pub fn no_app() -> FakeApp {
    FakeApp {
        tree: SemanticTree::default(),
        frame: None,
        session: Vec::new(),
    }
}

/// One file studio exported: where it went and its bytes.
pub type Written = (PathBuf, Vec<u8>);

/// Keeps every file studio exports in memory instead of writing it.
#[derive(Debug, Clone, Default)]
pub struct FakeExports {
    pub written: Arc<Mutex<Vec<Written>>>,
}

impl FakeExports {
    pub fn written(&self) -> Vec<(PathBuf, Vec<u8>)> {
        self.written.lock().map(|w| w.clone()).unwrap_or_default()
    }
}

impl Exports for FakeExports {
    fn root(&self) -> PathBuf {
        PathBuf::from("out")
    }

    fn write(
        &self,
        path: PathBuf,
        contents: Contents,
    ) -> BoxFuture<'static, Result<PathBuf, StudioError>> {
        let written = Arc::clone(&self.written);
        async move {
            let bytes = contents.into_bytes()?;
            if let Ok(mut written) = written.lock() {
                written.push((path.clone(), bytes));
            }
            Ok(path)
        }
        .boxed()
    }
}

/// Services from these parts. Review mode reads an output directory that does not exist,
/// coverage files come from disk, and exports are kept in memory.
pub fn services(traces: Vec<u8>, app: FakeApp, headed: Option<FakeHeaded>) -> Services {
    services_with(traces, app, headed, FakeExports::default())
}

/// [`services`] with the exports kept where the test can read them.
pub fn services_with(
    traces: Vec<u8>,
    app: FakeApp,
    headed: Option<FakeHeaded>,
    exports: FakeExports,
) -> Services {
    let nowhere = std::env::temp_dir().join("icedwright-studio-no-output");
    Services {
        traces: Arc::new(FakeTraces(traces)),
        remote: Arc::new(app),
        headed: match headed {
            Some(headed) => Arc::new(headed),
            None => Arc::new(NoHeaded),
        },
        snapshots: Arc::new(FsSnapshots::new(nowhere.clone(), nowhere, false)),
        coverage: Arc::new(FsCoverage),
        exports: Arc::new(exports),
        desktop: Arc::new(FakeDesktop::default()),
        runner: Arc::new(FakeRunner::default()),
        watcher: Arc::new(StillSources),
        dirs: OutDirs {
            out: PathBuf::from("target/icedwright"),
            traces: PathBuf::from("target/icedwright/traces"),
        },
    }
}

/// Studio in a harness at `size`, in the light theme.
pub fn studio(
    services: Services,
    start: StartMode,
    size: Size,
) -> icedwright::Result<Harness<impl TestProgram<State = Studio, Message = Message>>> {
    studio_in(services, start, size, Appearance::Light)
}

/// Studio in a harness at `size`, in `appearance`.
pub fn studio_in(
    services: Services,
    start: StartMode,
    size: Size,
    appearance: Appearance,
) -> icedwright::Result<Harness<impl TestProgram<State = Studio, Message = Message>>> {
    Harness::builder(icedwright_studio::program(services, start, appearance))
        .size(Logical(size))
        .build()
}

/// The desktop size studio's tests use unless they check another.
pub const DESKTOP: Size = Size::new(1280.0, 800.0);

/// A narrow window, where the sidebar is a drawer and step pages show one pane at a time.
pub const NARROW: Size = Size::new(420.0, 860.0);

/// How far across the "Timeline" slider the tick at `place`, 0 to 1 along the track, sits.
/// iced-cube reports the slider from the first tick in `places` to the last.
pub fn tick_x(slider: Rect, places: &[f32], place: f32) -> f32 {
    let first = places.first().copied().unwrap_or_default();
    let span = places.last().copied().unwrap_or_default() - first;
    if span <= 0.0 {
        return slider.width / 2.0;
    }
    slider.width * (place - first) / span
}

/// Selects step `index` by clicking its tick on the timeline, at its place by virtual time,
/// for tests of what a press does. `set_value` selects a step with the keyboard instead.
pub fn click_step(
    ui: &mut Harness<impl TestProgram<State = Studio, Message = Message>>,
    index: usize,
) -> icedwright::Result {
    let places = StepTimes::of(ui.state().trace().steps(), false).places();
    let place = places
        .get(index)
        .copied()
        .ok_or_else(|| icedwright::Error::other(std::io::Error::other("no such step")))?;
    let slider = ui
        .get_by_role(role::Slider)
        .name("Timeline")
        .resolve()?
        .node()
        .map(|node| node.bounds)
        .ok_or_else(|| icedwright::Error::other(std::io::Error::other("no timeline")))?;
    let at = Point::new(
        tick_x(slider, &places, place).clamp(0.5, (slider.width - 0.5).max(0.5)),
        slider.height / 2.0,
    );
    ui.get_by_role(role::Slider)
        .name("Timeline")
        .click_with(Click::new().position(Logical(at)))?;
    Ok(())
}

/// A section of studio's sidebar, which iced-cube reports as a link.
pub fn mode(name: &str) -> Locator<role::Link> {
    get_by_role(role::Navigation)
        .name("Sidebar")
        .get_by_role(role::Link)
        .name(name)
}
