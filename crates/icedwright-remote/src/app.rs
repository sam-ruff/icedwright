//! `RemoteApp`, the synchronous client tests use, and `AsyncRemoteApp`, the async core for
//! tools that already run in a runtime.

use std::path::Path;
use std::process::{Command, ExitStatus};
use std::sync::Arc;
use std::time::Duration;

use futures::stream::BoxStream;
use icedwright_check::input::Gesture;
use icedwright_check::{ActionReport, Assertion};
use icedwright_locator::{
    AnyRole, IntoLocator, IntoTestId, Locator, RoleKind, RoleType, TextMatch, get_by_label,
    get_by_placeholder, get_by_role, get_by_test_id, get_by_text, get_by_tooltip,
};
use icedwright_protocol::{
    Generation, Notification, RawWindowInfo, Welcome, WindowList, WindowOrdinal, Windows,
};
use icedwright_semantics::SemanticTree;
use icedwright_types::Frame;
use icedwright_types::input::Chord;
use tokio::runtime::{Builder, Handle, Runtime};

use crate::config::RemoteConfig;
use crate::connection::{Connection, ConnectionExt};
use crate::driver::{Block, Expectation, multi_thread_handle, run_expect};
use crate::error::{RemoteError, Result};
use crate::handle::{RemoteHandle, RemoteKeyboard, RemoteTasks};
use crate::launch::{self, Launched};
use crate::session::{RemoteAction, Session, Target};

#[cfg(unix)]
fn connect_session(socket: &Path, config: RemoteConfig) -> impl Future<Output = Result<Session>> {
    let socket = socket.to_path_buf();
    async move {
        let transport = crate::transport::UnixTransport::connect(&socket).await?;
        let framed = crate::connection::FramedConnection::new(Arc::new(transport));
        let connection: Arc<dyn Connection> = Arc::new(framed);
        Ok(Session::new(connection, config))
    }
}

#[cfg(not(unix))]
fn connect_session(_: &Path, _: RemoteConfig) -> impl Future<Output = Result<Session>> {
    std::future::ready(Err(RemoteError::Unsupported {
        what: "connecting to an app",
    }))
}

/// The async client: one connection, the latest tree, and the child process when it was
/// launched. `expect` needs a multi-thread runtime.
#[derive(Debug)]
pub struct AsyncRemoteApp {
    session: Session,
    welcome: Welcome,
    launched: Option<Launched>,
}

impl AsyncRemoteApp {
    /// Says hello over `connection`.
    pub async fn with_connection(
        connection: Arc<dyn Connection>,
        config: RemoteConfig,
    ) -> Result<Self> {
        let mut session = Session::new(connection, config);
        let welcome = session.hello().await?;
        Ok(Self {
            session,
            welcome,
            launched: None,
        })
    }

    /// Connects to an app already listening at `socket`.
    pub async fn connect(socket: &Path, config: RemoteConfig) -> Result<Self> {
        let mut session = connect_session(socket, config).await?;
        let welcome = session.hello().await?;
        Ok(Self {
            session,
            welcome,
            launched: None,
        })
    }

    /// Starts `command` with the endpoint on, and connects once it listens.
    pub async fn launch(command: Command, config: RemoteConfig) -> Result<Self> {
        let spawn_config = config.clone();
        let launched = tokio::task::spawn_blocking(move || launch::spawn(command, &spawn_config))
            .await
            .map_err(RemoteError::other)??;
        let mut session = connect_session(&launched.socket, config).await?;
        let welcome = session.hello().await?;
        Ok(Self {
            session,
            welcome,
            launched: Some(launched),
        })
    }

    /// What the probe said in the handshake.
    #[must_use]
    pub fn welcome(&self) -> &Welcome {
        &self.welcome
    }

    /// The generation of the latest tree.
    #[must_use]
    pub fn generation(&self) -> Generation {
        self.session.view.generation
    }

    fn fold(&mut self, error: RemoteError) -> RemoteError {
        fold_exit(self.launched.as_mut(), error)
    }

    /// A fresh tree.
    pub async fn snapshot(&mut self) -> Result<&SemanticTree> {
        if let Err(error) = self.session.refresh().await {
            return Err(self.fold(error));
        }
        self.session
            .view
            .tree
            .as_ref()
            .ok_or_else(|| RemoteError::NotReady {
                reason: "no tree".to_owned(),
            })
    }

    /// Takes `action` on `target` once it is actionable.
    pub async fn act(&mut self, target: &Target, action: &RemoteAction) -> Result<ActionReport> {
        let result = self.session.act(target, action).await;
        result.map_err(|e| self.fold(e))
    }

    /// Presses a chord in the first window.
    pub async fn press(&mut self, chord: Chord) -> Result<ActionReport> {
        let result = self
            .session
            .keys(WindowOrdinal(0), Gesture::Chord(chord))
            .await;
        result.map_err(|e| self.fold(e))
    }

    /// Types text key by key in the first window.
    pub async fn type_text(&mut self, text: &str) -> Result<ActionReport> {
        let gesture = Gesture::Type(text.to_owned());
        let result = self.session.keys(WindowOrdinal(0), gesture).await;
        result.map_err(|e| self.fold(e))
    }

    /// A window's pixels, or one node's part of them.
    pub async fn render(&mut self, target: Option<&Target>) -> Result<Frame> {
        let result = self.session.render(target).await;
        result.map_err(|e| self.fold(e))
    }

    /// Retries `assertion` on `locator` until it holds. Needs a multi-thread runtime, since
    /// the retry loop blocks a worker with `block_in_place`.
    pub async fn expect(
        &mut self,
        locator: &Locator,
        assertion: &Assertion,
        negated: bool,
        timeout: Option<Duration>,
    ) -> Result<()> {
        let handle = multi_thread_handle()?;
        let expectation = Expectation {
            locator,
            assertion,
            negated,
            timeout,
        };
        let session = &mut self.session;
        let result = tokio::task::block_in_place(|| {
            run_expect(&Block::Handle(handle), session, &expectation)
        });
        result.map_err(|e| self.fold(e))
    }

    /// Waits until no named task is in flight and no input is queued. Apps without named
    /// tasks get a weaker idle: unnamed tasks are invisible to the probe.
    pub async fn wait_for_idle(&mut self) -> Result<()> {
        let result = self.session.wait_idle().await;
        result.map_err(|e| self.fold(e))
    }

    /// Turns the probe's pick mode on or off for a window. While on, the window outlines the
    /// node under the real pointer, swallows the click that picks it, and each move and pick
    /// arrives on [`notifications`](Self::notifications) as `Hovered`.
    pub async fn inspect(&mut self, window: WindowOrdinal, on: bool) -> Result<()> {
        let result = self.session.inspect(window, on).await;
        result.map_err(|e| self.fold(e))
    }

    /// Turns recording of real input on or off; each event arrives on
    /// [`notifications`](Self::notifications) as `Observed`.
    pub async fn record(&mut self, on: bool) -> Result<()> {
        let result = self.session.record(on).await;
        result.map_err(|e| self.fold(e))
    }

    /// Everything the probe pushes from now on.
    #[must_use = "notifications only arrive while the stream is kept and polled"]
    pub fn notifications(&self) -> BoxStream<'static, Notification> {
        self.session.connection.notifications()
    }

    /// Says goodbye and, for a launched app, waits for it to exit.
    pub async fn close(mut self) -> Result<Option<ExitStatus>> {
        let bye = self.session.bye().await;
        let Some(launched) = self.launched.take() else {
            return bye.map(|()| None);
        };
        let limit = self.session.config.hang_after;
        tokio::task::spawn_blocking(move || launch::wait_exit(launched, limit))
            .await
            .map_err(RemoteError::other)?
            .map(Some)
    }
}

/// A launched app that exited turns a connection error into `AppExited`.
pub(crate) fn fold_exit(launched: Option<&mut Launched>, error: RemoteError) -> RemoteError {
    if !matches!(error, RemoteError::Io(_) | RemoteError::NoProgress { .. }) {
        return error;
    }
    let Some(launched) = launched else {
        return error;
    };
    match launched.child.try_wait() {
        Ok(Some(status)) => RemoteError::AppExited {
            status,
            stderr_tail: launch::tail(&launched.stderr),
        },
        _ => error,
    }
}

impl Drop for AsyncRemoteApp {
    fn drop(&mut self) {
        if let Some(launched) = self.launched.as_mut() {
            launch::kill(&mut launched.child);
        }
    }
}

/// Synchronous, like `Harness`: each call blocks on the client's own current-thread tokio
/// runtime, and building one inside a runtime is refused.
#[derive(Debug)]
pub struct RemoteApp {
    block: Block,
    session: Session,
    welcome: Welcome,
    launched: Option<Launched>,
}

fn own_runtime() -> Result<Arc<Runtime>> {
    if Handle::try_current().is_ok() {
        return Err(RemoteError::Refused(
            "RemoteApp blocks on its own runtime, so it cannot be built inside a tokio runtime; \
             use AsyncRemoteApp there"
                .to_owned(),
        ));
    }
    Ok(Arc::new(
        Builder::new_current_thread().enable_all().build()?,
    ))
}

impl RemoteApp {
    /// Starts `command` with `ICEDWRIGHT_REMOTE` set to a fresh socket path and returns once
    /// the endpoint accepts.
    pub fn launch(command: Command, config: RemoteConfig) -> Result<Self> {
        let runtime = own_runtime()?;
        let mut launched = launch::spawn(command, &config)?;
        let block = Block::Runtime(runtime);
        let connected = block.block_on(async {
            let mut session = connect_session(&launched.socket, config).await?;
            let welcome = session.hello().await?;
            Ok::<_, RemoteError>((session, welcome))
        });
        let (session, welcome) = connected.map_err(|e| fold_exit(Some(&mut launched), e))?;
        Ok(Self {
            block,
            session,
            welcome,
            launched: Some(launched),
        })
    }

    /// Connects to an app already listening at `socket`.
    pub fn connect(socket: &Path, config: RemoteConfig) -> Result<Self> {
        let block = Block::Runtime(own_runtime()?);
        let (session, welcome) = block.block_on(async {
            let mut session = connect_session(socket, config).await?;
            let welcome = session.hello().await?;
            Ok::<_, RemoteError>((session, welcome))
        })?;
        Ok(Self {
            block,
            session,
            welcome,
            launched: None,
        })
    }

    /// Says hello over `connection`. A connection whose reader needs a runtime, such as a
    /// [`FramedConnection`](crate::FramedConnection), comes from [`RemoteApp::connect`] instead.
    pub fn with_connection(connection: Arc<dyn Connection>, config: RemoteConfig) -> Result<Self> {
        Self::on_runtime(own_runtime()?, connection, config)
    }

    pub(crate) fn on_runtime(
        runtime: Arc<Runtime>,
        connection: Arc<dyn Connection>,
        config: RemoteConfig,
    ) -> Result<Self> {
        let block = Block::Runtime(runtime);
        let (session, welcome) = block.block_on(async {
            let mut session = Session::new(connection, config);
            let welcome = session.hello().await?;
            Ok::<_, RemoteError>((session, welcome))
        })?;
        Ok(Self {
            block,
            session,
            welcome,
            launched: None,
        })
    }

    /// What the probe said in the handshake.
    #[must_use]
    pub fn welcome(&self) -> &Welcome {
        &self.welcome
    }

    fn fold(&mut self, error: RemoteError) -> RemoteError {
        fold_exit(self.launched.as_mut(), error)
    }

    pub(crate) fn act(&mut self, target: Target, action: &RemoteAction) -> Result<ActionReport> {
        let result = self.block.block_on(self.session.act(&target, action));
        result.map_err(|e| self.fold(e))
    }

    pub(crate) fn keys(&mut self, gesture: Gesture) -> Result<ActionReport> {
        let result = self
            .block
            .block_on(self.session.keys(WindowOrdinal(0), gesture));
        result.map_err(|e| self.fold(e))
    }

    pub(crate) fn expectation(&mut self, expectation: &Expectation<'_>) -> Result<()> {
        let result = run_expect(&self.block, &mut self.session, expectation);
        result.map_err(|e| self.fold(e))
    }

    pub(crate) fn render_target(&mut self, target: Option<Target>) -> Result<Frame> {
        let result = self.block.block_on(self.session.render(target.as_ref()));
        result.map_err(|e| self.fold(e))
    }

    pub(crate) fn split(&mut self) -> (&Block, &mut Session) {
        (&self.block, &mut self.session)
    }

    /// A handle on whatever `locator` matches.
    pub fn locate<R: RoleKind>(&mut self, locator: impl IntoLocator<R>) -> RemoteHandle<'_, R> {
        RemoteHandle::new(self, locator.into_locator())
    }

    /// Nodes with this role.
    pub fn get_by_role<R: RoleType>(&mut self, role: R) -> RemoteHandle<'_, R> {
        self.locate(get_by_role(role))
    }

    /// Nodes whose text is this.
    pub fn get_by_text(&mut self, text: impl Into<TextMatch>) -> RemoteHandle<'_, AnyRole> {
        self.locate(get_by_text(text))
    }

    /// Nodes labelled this.
    pub fn get_by_label(&mut self, label: impl Into<TextMatch>) -> RemoteHandle<'_, AnyRole> {
        self.locate(get_by_label(label))
    }

    /// Nodes with this placeholder.
    pub fn get_by_placeholder(&mut self, text: impl Into<TextMatch>) -> RemoteHandle<'_, AnyRole> {
        self.locate(get_by_placeholder(text))
    }

    /// Nodes with this tooltip.
    pub fn get_by_tooltip(&mut self, text: impl Into<TextMatch>) -> RemoteHandle<'_, AnyRole> {
        self.locate(get_by_tooltip(text))
    }

    /// The node with this test id.
    pub fn get_by_test_id<'a>(&mut self, id: impl IntoTestId<'a>) -> RemoteHandle<'_, AnyRole> {
        self.locate(get_by_test_id(id))
    }

    /// Key presses and typing in the first window.
    pub fn keyboard(&mut self) -> RemoteKeyboard<'_> {
        RemoteKeyboard::new(self)
    }

    /// Named tasks.
    pub fn tasks(&mut self) -> RemoteTasks<'_> {
        RemoteTasks::new(self)
    }

    /// Takes a fresh tree.
    pub fn settle(&mut self) -> Result {
        let result = self.block.block_on(self.session.refresh());
        result.map_err(|e| self.fold(e))
    }

    /// A fresh tree.
    pub fn tree(&mut self) -> Result<&SemanticTree> {
        self.settle()?;
        self.session
            .view
            .tree
            .as_ref()
            .ok_or_else(|| RemoteError::NotReady {
                reason: "no tree".to_owned(),
            })
    }

    /// A window's pixels.
    pub fn render(&mut self, window: WindowOrdinal) -> Result<Frame> {
        let result = self.block.block_on(self.session.screenshot(window));
        result.map_err(|e| self.fold(e))
    }

    /// The open windows.
    pub fn windows(&mut self) -> Result<Vec<RawWindowInfo>> {
        let connection = Arc::clone(&self.session.connection);
        let timeout = self.session.config.timeout;
        let call = async move {
            match tokio::time::timeout(timeout, connection.call(Windows)).await {
                Ok(list) => list,
                Err(_) => Err(RemoteError::Refused(format!(
                    "the app did not list its windows within {timeout:?}"
                ))),
            }
        };
        let result: Result<WindowList> = self.block.block_on(call);
        result.map(|list| list.windows).map_err(|e| self.fold(e))
    }

    /// Waits until no named task is in flight and no input is queued, up to the per-call
    /// timeout. Unnamed tasks are invisible to the probe, so for them this is weaker than the
    /// harness's idle, and a task's own message may still be on its way: an `expect` after
    /// it is what waits for the task's effect.
    pub fn wait_for_idle(&mut self) -> Result {
        let result = self.block.block_on(self.session.wait_idle());
        result.map_err(|e| self.fold(e))
    }

    /// Says goodbye and, for a launched app, waits for it to exit. `None` for an app this
    /// client connected to rather than launched.
    pub fn close(mut self) -> Result<Option<ExitStatus>> {
        let bye = self.block.block_on(self.session.bye());
        let Some(launched) = self.launched.take() else {
            return bye.map(|()| None);
        };
        launch::wait_exit(launched, self.session.config.hang_after).map(Some)
    }
}

impl Drop for RemoteApp {
    fn drop(&mut self) {
        if let Some(launched) = self.launched.as_mut() {
            launch::kill(&mut launched.child);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::ops::Not as _;

    use icedwright_check::CheckError;
    use icedwright_locator::{Scope, role};
    use icedwright_types::{Role, StateName, StateValue};

    use super::*;
    use crate::expect::expect;
    use crate::session::tests::{
        Poll, Probe, Shared, annotated, connection, rect, save_button, shared, window, with,
    };

    fn app(probe: &Shared) -> Result<RemoteApp> {
        let runtime = Builder::new_current_thread()
            .enable_all()
            .start_paused(true)
            .build()?;
        RemoteApp::on_runtime(
            Arc::new(runtime),
            connection(probe),
            RemoteConfig::default(),
        )
    }

    fn elapsed(app: &RemoteApp, start: tokio::time::Instant) -> Duration {
        app.block.now() - start
    }

    #[test]
    fn building_inside_a_runtime_is_refused() -> std::io::Result<()> {
        let runtime = Builder::new_current_thread().build()?;
        let refused = runtime.block_on(async { own_runtime().err() });
        assert!(matches!(refused, Some(RemoteError::Refused(_))));
        Ok(())
    }

    #[test]
    fn an_expectation_the_first_tree_satisfies_sends_no_long_poll() -> Result {
        let probe = shared(save_button(10.0));
        let mut app = app(&probe)?;
        expect(app.get_by_role(role::Button).name("Save")).to_be_visible()?;
        assert_eq!(with(&probe, |p| p.long_polls()), 0);
        Ok(())
    }

    #[test]
    fn an_expectation_waits_for_the_generation_and_passes_on_the_next_tree() -> Result {
        let probe = shared(window(Vec::new()));
        with(&probe, |p| {
            p.poll = Poll::Next;
            p.trees.push_back(save_button(10.0));
        });
        let mut app = app(&probe)?;
        let start = app.block.now();
        expect(app.get_by_role(role::Button).name("Save")).to_be_visible()?;
        assert_eq!(with(&probe, |p| p.long_polls()), 1);
        assert_eq!(elapsed(&app, start), Duration::ZERO);
        Ok(())
    }

    #[test]
    fn a_failing_expectation_ends_at_the_deadline_with_the_nearest_match() -> Result {
        let probe = shared(save_button(10.0));
        let mut app = app(&probe)?;
        let start = app.block.now();
        let failed = expect(app.get_by_role(role::Button).name("Sav")).to_be_visible();
        assert_eq!(elapsed(&app, start), Duration::from_secs(30));
        let Err(RemoteError::Check(CheckError::Failed { failure, .. })) = failed else {
            panic!("expected a failure, got {failed:?}");
        };
        assert!(failure.last.nearest.is_some(), "{:?}", failure.last);
        Ok(())
    }

    #[test]
    fn an_app_whose_loop_is_blocked_made_no_progress() -> Result {
        let probe = shared(save_button(10.0));
        let mut app = app(&probe)?;
        with(&probe, |p: &mut Probe| p.snapshot_hangs = true);
        let failed = expect(app.get_by_role(role::Button).name("Save")).to_be_visible();
        assert!(
            matches!(failed, Err(RemoteError::NoProgress { .. })),
            "{failed:?}"
        );
        Ok(())
    }

    #[test]
    fn a_negated_expectation_and_a_gated_matcher() -> Result {
        let checked = vec![(StateName::Checked, StateValue::Bool(true))];
        let probe = shared(window(vec![annotated(
            Role::CheckBox,
            "Remember",
            rect(10.0, 10.0, 20.0, 20.0),
            checked,
        )]));
        let mut app = app(&probe)?;
        expect(app.get_by_role(role::CheckBox).name("Remember")).to_be_checked()?;
        expect(app.get_by_text("Gone")).not().to_be_visible()?;
        Ok(())
    }

    #[test]
    fn handles_act_and_tasks_use_the_session() -> Result {
        let probe = shared(save_button(10.0));
        let mut app = app(&probe)?;
        let mut save = app.get_by_role(role::Button).name("Save");
        let _ = save.click()?;
        let _ = save.click()?;
        assert_eq!(with(&probe, |p| p.guarded()), 2);
        assert_eq!(app.get_by_role(role::Button).count()?, 1);
        assert_eq!(app.locate(get_by_text("Nothing")).count()?, 0);
        Ok(())
    }
}
