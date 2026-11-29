//! Everything studio does outside its own window, behind traits that are injected through
//! [`Services`], so studio's tests swap them for fakes and mocks.

use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use futures::future::BoxFuture;
use futures::stream::BoxStream;
use futures::{FutureExt as _, StreamExt as _};
use icedwright_protocol::WireEvent;
use icedwright_remote::{AsyncRemoteApp, RemoteConfig};
use icedwright_semantics::SemanticTree;
use icedwright_types::Frame;
use tokio::sync::Mutex;

use crate::coverage::{CoverageSource, FsCoverage};
use crate::error::StudioError;
use crate::frame::FrameImage;
use crate::headed::{ConnectionId, HeadedListener};
use crate::headed::{HeadedEvent, HeadedReply, SocketHeadedListener};
use crate::review::{FsSnapshots, PendingSnapshots};
use crate::runner::{NextestRunner, TestRunner};

/// Reads trace files.
#[cfg_attr(test, mockall::automock)]
pub trait TraceSource: Send + Sync {
    /// The bytes of the trace at `path`.
    fn read(&self, path: &Path) -> BoxFuture<'static, Result<Vec<u8>, StudioError>>;
    /// The newest traces under `root`, newest first, at most [`RECENT`] of them.
    fn discover(&self, root: PathBuf) -> BoxFuture<'static, Result<Vec<FoundTrace>, StudioError>>;
}

/// How a save dialog ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SaveAnswer {
    /// The person chose this path.
    Chosen(PathBuf),
    /// The person closed the dialog without choosing.
    Cancelled,
    /// There is no dialog to ask with, so studio saves at the suggested path.
    NoDialog,
}

/// The desktop around studio: its file dialogs and file manager.
#[cfg_attr(test, mockall::automock)]
pub trait Desktop: Send + Sync {
    /// Asks for a trace to open, starting in `dir`; `None` when the person cancels.
    fn pick_trace(&self, dir: PathBuf) -> BoxFuture<'static, Result<Option<PathBuf>, StudioError>>;
    /// Asks for a directory, starting in `dir`; `None` when the person cancels.
    fn pick_folder(&self, dir: PathBuf)
    -> BoxFuture<'static, Result<Option<PathBuf>, StudioError>>;
    /// Asks where to save, suggesting `suggested`.
    fn save_as(&self, suggested: PathBuf) -> BoxFuture<'static, Result<SaveAnswer, StudioError>>;
    /// Opens `dir` in the file manager.
    fn open_folder(&self, dir: PathBuf) -> BoxFuture<'static, Result<(), StudioError>>;
}

/// The desktop's own dialogs through the XDG portal, and `xdg-open` for folders. Without a
/// portal on the session bus there is no dialog: opening says so, and saving falls back to
/// the suggested path.
#[derive(Debug, Clone, Copy, Default)]
pub struct PortalDesktop;

/// The portal's name on the session bus.
const PORTAL: &str = "org.freedesktop.portal.Desktop";

/// Whether a desktop portal answers on the session bus.
async fn portal_running() -> bool {
    let Ok(connection) = zbus::Connection::session().await else {
        return false;
    };
    let Ok(bus) = zbus::fdo::DBusProxy::new(&connection).await else {
        return false;
    };
    let Ok(name) = zbus::names::BusName::try_from(PORTAL) else {
        return false;
    };
    bus.name_has_owner(name).await.unwrap_or(false)
}

fn no_portal() -> StudioError {
    StudioError::Desktop(
        "No file dialog: the desktop portal is not running. Type the trace's path instead."
            .to_owned(),
    )
}

impl Desktop for PortalDesktop {
    fn pick_trace(&self, dir: PathBuf) -> BoxFuture<'static, Result<Option<PathBuf>, StudioError>> {
        async move {
            if !portal_running().await {
                return Err(no_portal());
            }
            let picked = rfd::AsyncFileDialog::new()
                .set_title("Open a trace")
                .add_filter("icedwright trace", &["iwtrace"])
                .set_directory(dir)
                .pick_file()
                .await;
            Ok(picked.map(|file| file.path().to_path_buf()))
        }
        .boxed()
    }

    fn pick_folder(
        &self,
        dir: PathBuf,
    ) -> BoxFuture<'static, Result<Option<PathBuf>, StudioError>> {
        async move {
            if !portal_running().await {
                return Err(StudioError::Desktop(
                    "No folder dialog: the desktop portal is not running. Type the path instead."
                        .to_owned(),
                ));
            }
            let picked = rfd::AsyncFileDialog::new()
                .set_title("Choose the output directory")
                .set_directory(dir)
                .pick_folder()
                .await;
            Ok(picked.map(|folder| folder.path().to_path_buf()))
        }
        .boxed()
    }

    fn save_as(&self, suggested: PathBuf) -> BoxFuture<'static, Result<SaveAnswer, StudioError>> {
        async move {
            if !portal_running().await {
                return Ok(SaveAnswer::NoDialog);
            }
            let mut dialog = rfd::AsyncFileDialog::new().set_title("Save");
            if let Some(dir) = suggested.parent() {
                let _ = tokio::fs::create_dir_all(dir).await;
                dialog = dialog.set_directory(dir);
            }
            if let Some(name) = suggested.file_name() {
                dialog = dialog.set_file_name(name.to_string_lossy());
            }
            Ok(match dialog.save_file().await {
                Some(file) => SaveAnswer::Chosen(file.path().to_path_buf()),
                None => SaveAnswer::Cancelled,
            })
        }
        .boxed()
    }

    fn open_folder(&self, dir: PathBuf) -> BoxFuture<'static, Result<(), StudioError>> {
        async move {
            let status = tokio::process::Command::new("xdg-open")
                .arg(&dir)
                .status()
                .await
                .map_err(|e| StudioError::Desktop(format!("xdg-open could not start: {e}")))?;
            if status.success() {
                Ok(())
            } else {
                Err(StudioError::Desktop(format!(
                    "xdg-open could not open {}",
                    dir.display()
                )))
            }
        }
        .boxed()
    }
}

/// What an export holds.
#[derive(Debug, Clone)]
pub enum Contents {
    /// Bytes written as they are.
    Bytes(Vec<u8>),
    /// A frame, encoded as PNG when it is written.
    Frame(FrameImage),
    /// A headed run, written as a trace file when it is written.
    Trace(Box<crate::export::HeadedRun>),
}

impl Contents {
    /// The bytes to write, encoding a frame or a trace.
    pub fn into_bytes(self) -> Result<Vec<u8>, StudioError> {
        match self {
            Contents::Bytes(bytes) => Ok(bytes),
            Contents::Frame(frame) => crate::export::png(&frame),
            Contents::Trace(run) => crate::export::headed_trace(&run),
        }
    }
}

/// Writes what studio exports: snapshots, step lists and attachments.
#[cfg_attr(test, mockall::automock)]
pub trait Exports: Send + Sync {
    /// Where exports of things that have no file of their own go, such as a headed test's.
    fn root(&self) -> PathBuf;
    /// Writes `contents` to `path`, making its directory, and returns the path written.
    fn write(
        &self,
        path: PathBuf,
        contents: Contents,
    ) -> BoxFuture<'static, Result<PathBuf, StudioError>>;
}

/// Writes exports to disk.
#[derive(Debug, Clone)]
pub struct FsExports {
    root: PathBuf,
}

impl FsExports {
    /// Exports with no file of their own go under `root`.
    #[must_use]
    pub fn new(root: PathBuf) -> Self {
        Self { root }
    }
}

impl Exports for FsExports {
    fn root(&self) -> PathBuf {
        self.root.clone()
    }

    fn write(
        &self,
        path: PathBuf,
        contents: Contents,
    ) -> BoxFuture<'static, Result<PathBuf, StudioError>> {
        async move {
            let bytes = contents.into_bytes()?;
            let io = |e: std::io::Error| StudioError::Io {
                path: path.display().to_string(),
                reason: e.to_string(),
            };
            if let Some(parent) = path.parent() {
                tokio::fs::create_dir_all(parent).await.map_err(io)?;
            }
            tokio::fs::write(&path, bytes).await.map_err(io)?;
            Ok(path)
        }
        .boxed()
    }
}

/// Tells studio when the workspace's sources change, for watch mode.
#[cfg_attr(test, mockall::automock)]
pub trait SourceWatcher: Send + Sync {
    /// One item per change to a Rust source or manifest, until the stream is dropped.
    fn watch(&self) -> BoxStream<'static, ()>;
}

/// Whether a change to `path` is one a rerun should follow: Rust sources and manifests.
#[must_use]
pub fn is_source(path: &Path) -> bool {
    let generated = path.components().any(|c| c.as_os_str() == "target");
    let rust = path.extension().is_some_and(|e| e == "rs");
    let manifest = path.file_name().is_some_and(|n| n == "Cargo.toml");
    !generated && (rust || manifest)
}

/// Watches the workspace's directory tree with the operating system's file events.
#[derive(Debug, Clone)]
pub struct NotifyWatcher {
    root: PathBuf,
}

impl NotifyWatcher {
    /// A watcher over everything under `root`.
    #[must_use]
    pub fn new(root: PathBuf) -> Self {
        Self { root }
    }
}

impl SourceWatcher for NotifyWatcher {
    fn watch(&self) -> BoxStream<'static, ()> {
        use notify::Watcher as _;
        let (sender, receiver) = futures::channel::mpsc::unbounded();
        let watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
            let Ok(event) = event else {
                return;
            };
            let changed = matches!(
                event.kind,
                notify::EventKind::Create(_)
                    | notify::EventKind::Modify(_)
                    | notify::EventKind::Remove(_)
            );
            if changed && event.paths.iter().any(|p| is_source(p)) {
                let _ = sender.unbounded_send(());
            }
        });
        let Ok(mut watcher) = watcher else {
            return futures::stream::empty().boxed();
        };
        if watcher
            .watch(&self.root, notify::RecursiveMode::Recursive)
            .is_err()
        {
            return futures::stream::empty().boxed();
        }
        // The watcher lives as long as the stream does.
        futures::stream::unfold((receiver, watcher), |(mut receiver, watcher)| async move {
            receiver.next().await?;
            Some(((), (receiver, watcher)))
        })
        .boxed()
    }
}

/// Reaches a running app for the inspector and the recorder.
#[cfg_attr(test, mockall::automock)]
pub trait RemoteConnector: Send + Sync {
    /// Connects to the app listening at `socket`, or the only running app when `None`.
    fn connect(
        &self,
        socket: Option<PathBuf>,
    ) -> BoxFuture<'static, Result<LiveHandle, StudioError>>;
}

/// What the inspector sees of a running app at one moment.
#[derive(Debug, Clone)]
pub struct LiveSnapshot {
    /// The tree of every window.
    pub tree: SemanticTree,
    /// The focused window as it is drawn.
    pub frame: Option<Frame>,
}

/// One real input event the app saw while recording, with the tree it was delivered against.
#[derive(Debug, Clone)]
pub struct Observed {
    /// The tree generation the event arrived at.
    pub generation: u64,
    /// The event.
    pub event: WireEvent,
    /// The tree of that generation.
    pub tree: Arc<SemanticTree>,
}

/// A connected app.
#[cfg_attr(test, mockall::automock)]
pub trait LiveApp: Send + Sync {
    /// A fresh tree and frame.
    fn snapshot(&self) -> BoxFuture<'static, Result<LiveSnapshot, StudioError>>;
    /// Turns recording on and yields every real input event until the app stops.
    fn record(&self) -> BoxFuture<'static, Result<BoxStream<'static, Observed>, StudioError>>;
}

/// A connected app, shared between messages.
#[must_use]
#[derive(Clone)]
pub struct LiveHandle(pub Arc<dyn LiveApp>);

impl fmt::Debug for LiveHandle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("LiveHandle")
    }
}

/// Everything studio reaches outside its window. Clipboard writes go through iced's own
/// clipboard task, which the harness fakes.
#[derive(Clone)]
pub struct Services {
    /// Trace files.
    pub traces: Arc<dyn TraceSource>,
    /// Running apps.
    pub remote: Arc<dyn RemoteConnector>,
    /// Headed tests.
    pub headed: Arc<dyn HeadedListener>,
    /// Pending snapshots for review mode.
    pub snapshots: Arc<dyn PendingSnapshots>,
    /// Coverage files.
    pub coverage: Arc<dyn CoverageSource>,
    /// Where exports are written.
    pub exports: Arc<dyn Exports>,
    /// File dialogs and the file manager.
    pub desktop: Arc<dyn Desktop>,
    /// The workspace's tests.
    pub runner: Arc<dyn TestRunner>,
    /// Changes to the workspace's sources, for watch mode.
    pub watcher: Arc<dyn SourceWatcher>,
}

impl fmt::Debug for Services {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Services").finish_non_exhaustive()
    }
}

impl Services {
    /// The real file system, the probe's socket endpoint, the headed socket under
    /// `$XDG_RUNTIME_DIR/icedwright/`, and pending snapshots under the harness's output
    /// directory.
    #[must_use]
    pub fn real(runtime_dir: Option<PathBuf>) -> Self {
        let dir = runtime_dir.clone().map(|d| d.join("icedwright"));
        let workspace = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        Self {
            desktop: Arc::new(PortalDesktop),
            runner: Arc::new(NextestRunner::new(workspace.clone(), runtime_dir)),
            watcher: Arc::new(NotifyWatcher::new(workspace)),
            traces: Arc::new(FsTraces),
            remote: Arc::new(SocketConnector {
                dir: dir.clone(),
                config: RemoteConfig::from_env(),
            }),
            headed: Arc::new(SocketHeadedListener::new(
                dir.map(|d| d.join(crate::headed::SOCKET)),
            )),
            snapshots: Arc::new(FsSnapshots::from_env()),
            coverage: Arc::new(FsCoverage),
            exports: Arc::new(FsExports::new(out_dir(|name| std::env::var_os(name)))),
        }
    }
}

/// Where tests write: `ICEDWRIGHT_OUT_DIR`, else `icedwright` under `CARGO_TARGET_DIR`, else
/// `target/icedwright`, as `cargo icedwright` reads it. Empty variables count as unset.
fn out_dir(var: impl Fn(&str) -> Option<std::ffi::OsString>) -> PathBuf {
    let set = |name: &str| var(name).filter(|value| !value.is_empty());
    if let Some(dir) = set("ICEDWRIGHT_OUT_DIR") {
        return PathBuf::from(dir);
    }
    set("CARGO_TARGET_DIR")
        .map_or_else(|| PathBuf::from("target"), PathBuf::from)
        .join("icedwright")
}

/// Reads traces from disk.
#[derive(Debug, Clone, Copy, Default)]
pub struct FsTraces;

impl TraceSource for FsTraces {
    fn read(&self, path: &Path) -> BoxFuture<'static, Result<Vec<u8>, StudioError>> {
        let path = path.to_path_buf();
        async move {
            tokio::fs::read(&path).await.map_err(|e| StudioError::Io {
                path: path.display().to_string(),
                reason: e.to_string(),
            })
        }
        .boxed()
    }

    fn discover(&self, root: PathBuf) -> BoxFuture<'static, Result<Vec<FoundTrace>, StudioError>> {
        async move {
            let mut found = Vec::new();
            let mut dirs = vec![root];
            while let Some(dir) = dirs.pop() {
                let Ok(mut entries) = tokio::fs::read_dir(&dir).await else {
                    continue;
                };
                while let Ok(Some(entry)) = entries.next_entry().await {
                    let path = entry.path();
                    let Ok(meta) = entry.metadata().await else {
                        continue;
                    };
                    if meta.is_dir() {
                        dirs.push(path);
                    } else if path.extension().is_some_and(|e| e == "iwtrace") {
                        found.push((meta.modified().ok(), path));
                    }
                }
            }
            let mut listed = Vec::new();
            for (written, path) in newest_first(found).into_iter().take(RECENT) {
                let reading = path.clone();
                let failed = tokio::task::spawn_blocking(move || {
                    icedwright_trace::TraceReader::open(&reading)
                        .ok()
                        .map(|reader| reader.meta().failure.is_some())
                })
                .await
                .ok()
                .flatten();
                listed.push(FoundTrace {
                    path,
                    written,
                    failed,
                });
            }
            Ok(listed)
        }
        .boxed()
    }
}

/// How many traces the trace page lists.
pub const RECENT: usize = 12;

/// A trace found on disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoundTrace {
    /// Where it is.
    pub path: PathBuf,
    /// When it was written, when the file system says.
    pub written: Option<std::time::SystemTime>,
    /// Whether its test failed, when the trace could be read.
    pub failed: Option<bool>,
}

/// Paths by when they changed, newest first, then by name.
fn newest_first(
    mut found: Vec<(Option<std::time::SystemTime>, PathBuf)>,
) -> Vec<(Option<std::time::SystemTime>, PathBuf)> {
    found.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    found
}

/// The one socket in `candidates` that belongs to a running app. Studio's own headed socket
/// is not one.
pub fn pick_socket(candidates: Vec<PathBuf>) -> Result<PathBuf, StudioError> {
    let mut sockets: Vec<PathBuf> = candidates
        .into_iter()
        .filter(|path| path.extension().is_some_and(|e| e == "sock"))
        .filter(|path| path.file_name().is_none_or(|n| n != crate::headed::SOCKET))
        .collect();
    sockets.sort();
    match sockets.len() {
        0 => Err(StudioError::Remote(
            "no running app has a remote endpoint open; start one with the probe's remote feature"
                .to_owned(),
        )),
        1 => sockets
            .pop()
            .ok_or_else(|| StudioError::Remote("no socket".to_owned())),
        _ => Err(StudioError::Remote(format!(
            "several apps are running; pass --socket with one of {}",
            sockets
                .iter()
                .map(|p| p.display().to_string())
                .collect::<Vec<_>>()
                .join(", ")
        ))),
    }
}

/// Connects through `icedwright-remote`'s socket client. Recording needs the probe's `record`
/// request, which it refuses until studio's recorder is wired to it.
#[derive(Debug, Clone)]
pub struct SocketConnector {
    dir: Option<PathBuf>,
    config: RemoteConfig,
}

impl RemoteConnector for SocketConnector {
    fn connect(
        &self,
        socket: Option<PathBuf>,
    ) -> BoxFuture<'static, Result<LiveHandle, StudioError>> {
        let dir = self.dir.clone();
        let config = self.config.clone();
        async move {
            let socket = match socket {
                Some(socket) => socket,
                None => {
                    let dir = dir.ok_or_else(|| {
                        StudioError::Remote("XDG_RUNTIME_DIR is not set; pass --socket".to_owned())
                    })?;
                    let mut entries =
                        tokio::fs::read_dir(&dir)
                            .await
                            .map_err(|e| StudioError::Io {
                                path: dir.display().to_string(),
                                reason: e.to_string(),
                            })?;
                    let mut found = Vec::new();
                    while let Ok(Some(entry)) = entries.next_entry().await {
                        found.push(entry.path());
                    }
                    pick_socket(found)?
                }
            };
            let app = AsyncRemoteApp::connect(&socket, config).await?;
            let live: Arc<dyn LiveApp> = Arc::new(SocketApp {
                app: Arc::new(Mutex::new(app)),
            });
            Ok(LiveHandle(live))
        }
        .boxed()
    }
}

struct SocketApp {
    app: Arc<Mutex<AsyncRemoteApp>>,
}

impl LiveApp for SocketApp {
    fn snapshot(&self) -> BoxFuture<'static, Result<LiveSnapshot, StudioError>> {
        let app = Arc::clone(&self.app);
        async move {
            let mut app = app.lock().await;
            let tree = app.snapshot().await?.clone();
            let frame = app.render(None).await.ok();
            Ok(LiveSnapshot { tree, frame })
        }
        .boxed()
    }

    fn record(&self) -> BoxFuture<'static, Result<BoxStream<'static, Observed>, StudioError>> {
        async {
            Err(StudioError::NotBuilt(
                "the probe refuses `record` until it pushes observed input; record against a harnessed app instead",
            ))
        }
        .boxed()
    }
}

/// A headed listener that never hears from a test, for studio started in another mode.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoHeaded;

impl HeadedListener for NoHeaded {
    fn listen(&self) -> BoxStream<'static, HeadedEvent> {
        let socket = PathBuf::from("$XDG_RUNTIME_DIR/icedwright").join(crate::headed::SOCKET);
        futures::stream::once(async { HeadedEvent::Listening(socket) })
            .chain(futures::stream::pending())
            .boxed()
    }

    fn reply(
        &self,
        _: ConnectionId,
        _: HeadedReply,
    ) -> BoxFuture<'static, Result<(), StudioError>> {
        async { Ok(()) }.boxed()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_output_directory_follows_the_order_cargo_icedwright_uses() {
        let env = |vars: &'static [(&'static str, &'static str)]| {
            move |name: &str| {
                vars.iter()
                    .find(|(k, _)| *k == name)
                    .map(|(_, v)| std::ffi::OsString::from(v))
            }
        };
        assert_eq!(out_dir(env(&[])), PathBuf::from("target/icedwright"));
        assert_eq!(
            out_dir(env(&[("CARGO_TARGET_DIR", "/build")])),
            PathBuf::from("/build/icedwright")
        );
        assert_eq!(
            out_dir(env(&[
                ("CARGO_TARGET_DIR", "/build"),
                ("ICEDWRIGHT_OUT_DIR", "/out")
            ])),
            PathBuf::from("/out")
        );
        assert_eq!(
            out_dir(env(&[("ICEDWRIGHT_OUT_DIR", "")])),
            PathBuf::from("target/icedwright")
        );
    }

    #[test]
    fn the_only_app_socket_is_picked() -> Result<(), StudioError> {
        let picked = pick_socket(vec![
            PathBuf::from("/run/user/1/icedwright/studio.sock"),
            PathBuf::from("/run/user/1/icedwright/todo-42.sock"),
            PathBuf::from("/run/user/1/icedwright/notes.txt"),
        ])?;
        assert_eq!(picked, PathBuf::from("/run/user/1/icedwright/todo-42.sock"));
        Ok(())
    }

    #[test]
    fn watch_mode_follows_sources_and_manifests_but_not_build_output() {
        assert!(is_source(Path::new("/w/examples/todo/src/lib.rs")));
        assert!(is_source(Path::new("/w/Cargo.toml")));
        assert!(!is_source(Path::new("/w/target/debug/build/x/out/gen.rs")));
        assert!(!is_source(Path::new("/w/README.md")));
    }

    #[test]
    fn discovered_traces_come_newest_first() {
        let at = |s| Some(std::time::UNIX_EPOCH + std::time::Duration::from_secs(s));
        let found = vec![
            (at(10), PathBuf::from("old.iwtrace")),
            (at(30), PathBuf::from("new.iwtrace")),
            (None, PathBuf::from("unknown.iwtrace")),
            (at(30), PathBuf::from("also-new.iwtrace")),
        ];
        assert_eq!(
            newest_first(found)
                .into_iter()
                .map(|(_, path)| path)
                .collect::<Vec<_>>(),
            ["also-new", "new", "old", "unknown"]
                .map(|n| PathBuf::from(format!("{n}.iwtrace")))
                .to_vec()
        );
    }

    #[test]
    fn no_app_or_several_apps_are_explained() {
        let none = pick_socket(vec![PathBuf::from("/run/icedwright/studio.sock")]);
        assert!(none.is_err_and(|e| e.to_string().contains("no running app")));
        let several = pick_socket(vec![
            PathBuf::from("/r/a-1.sock"),
            PathBuf::from("/r/b-2.sock"),
        ]);
        assert!(several.is_err_and(|e| {
            e.to_string()
                .contains("--socket with one of /r/a-1.sock, /r/b-2.sock")
        }));
    }
}
