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
use icedwright::units::Size;
use icedwright_semantics::SemanticTree;
use icedwright_studio::coverage::FsCoverage;
use icedwright_studio::headed::{ConnectionId, HeadedEvent, HeadedListener, HeadedReply};
use icedwright_studio::review::FsSnapshots;
use icedwright_studio::{
    LiveApp, LiveHandle, LiveSnapshot, Message, NoHeaded, Observed, RemoteConnector, Services,
    StartMode, Studio, StudioError, TraceSource,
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
    let target = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf))
        .filter(|deps| deps.ends_with("deps"))
        .and_then(|deps| deps.parent().and_then(Path::parent).map(Path::to_path_buf));
    let relative: Vec<PathBuf> = roots
        .iter()
        .filter_map(|root| root.strip_prefix("target").ok())
        .filter_map(|under| target.as_ref().map(|t| t.join(under)))
        .collect();
    roots.extend(relative);
    roots
}

/// A trace of a `todo` session: fill the new item, add it, tick it, and an `expect` that
/// fails. Written by the harness itself, so studio reads exactly what tests leave behind. The
/// trace is found wherever the environment sends it and removed once read, so it never
/// counts as one of the run's own traces.
pub fn todo_trace(name: &str) -> icedwright::Result<Vec<u8>> {
    let dir = std::env::temp_dir().join(format!("icedwright-studio-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let file = format!("fixture_{name}.iwtrace");
    let recorded = std::thread::Builder::new()
        .name(format!("studio_fixture::fixture_{name}"))
        .spawn({
            let dir = dir.clone();
            move || record_todo_session(&dir).map_err(|e| e.to_string())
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
    fn listen(&self) -> BoxStream<'static, HeadedEvent> {
        futures::stream::iter(self.events.clone()).boxed()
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

/// An app with nothing to say, for suites that do not attach.
pub fn no_app() -> FakeApp {
    FakeApp {
        tree: SemanticTree::default(),
        frame: None,
        session: Vec::new(),
    }
}

/// Services from these parts. Review mode reads an output directory that does not exist,
/// and coverage files come from disk.
pub fn services(traces: Vec<u8>, app: FakeApp, headed: Option<FakeHeaded>) -> Services {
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
    }
}

/// Studio in a harness at `size`.
pub fn studio(
    services: Services,
    start: StartMode,
    size: Size,
) -> icedwright::Result<Harness<impl TestProgram<State = Studio, Message = Message>>> {
    Harness::builder(icedwright_studio::program(services, start))
        .size(Logical(size))
        .build()
}

/// The desktop size studio's tests use unless they check another.
pub const DESKTOP: Size = Size::new(1280.0, 800.0);

/// A section of studio's sidebar. iced-cube's sidebar draws its items inside one widget, so
/// they are found by their text.
pub fn mode(name: &str) -> Locator {
    get_by_role(role::Navigation)
        .name("Modes")
        .get_by_text(name)
}
