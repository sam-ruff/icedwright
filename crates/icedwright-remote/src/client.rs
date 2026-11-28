//! `RemoteClient`, what the MCP server's handlers take, and `RemoteHub`, its implementation
//! over any number of running apps.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use futures::future::BoxFuture;
use icedwright_check::{ActionReport, Assertion};
use icedwright_locator::Locator;
use icedwright_protocol::{Generation, RawWindowInfo};
use icedwright_semantics::SemanticTree;
use icedwright_types::Frame;
use icedwright_types::input::Chord;
use serde::{Deserialize, Serialize};
use tokio::sync::Mutex;

use crate::app::AsyncRemoteApp;
use crate::config::RemoteConfig;
use crate::connection::Connection;
use crate::error::{RemoteError, Result};
use crate::session::{RemoteAction, Target};

/// One app a client drives.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct AppId(pub u32);

/// What to start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchSpec {
    /// The program.
    pub program: PathBuf,
    /// Its arguments.
    pub args: Vec<String>,
    /// Extra environment variables.
    pub env: Vec<(String, String)>,
}

/// An app that was launched or attached.
#[derive(Debug, Clone, PartialEq)]
pub struct AppInfo {
    /// Its id for later calls.
    pub app: AppId,
    /// Its name.
    pub name: String,
    /// Its windows then.
    pub windows: Vec<RawWindowInfo>,
}

/// A tree and the generation it was taken at.
#[derive(Debug, Clone, PartialEq)]
pub struct TreeSnapshot {
    /// The tree.
    pub tree: SemanticTree,
    /// Its generation, which guards input sent to nodes in it.
    pub generation: Generation,
}

/// What the MCP handlers take, so they can be tested against a mock.
#[cfg_attr(any(test, feature = "mock"), mockall::automock)]
pub trait RemoteClient: Send + Sync {
    /// Starts an app with the endpoint on.
    fn launch(&self, spec: LaunchSpec) -> BoxFuture<'static, Result<AppInfo>>;
    /// Connects to an app already listening.
    fn attach(&self, socket: PathBuf) -> BoxFuture<'static, Result<AppInfo>>;
    /// Says goodbye; for a launched app, its exit code once it exits.
    fn close(&self, app: AppId) -> BoxFuture<'static, Result<Option<i32>>>;
    /// A fresh tree.
    fn snapshot(&self, app: AppId) -> BoxFuture<'static, Result<TreeSnapshot>>;
    /// Takes an action once its target is actionable.
    fn act(
        &self,
        app: AppId,
        target: Target,
        action: RemoteAction,
    ) -> BoxFuture<'static, Result<ActionReport>>;
    /// Presses a chord.
    fn press(&self, app: AppId, chord: Chord) -> BoxFuture<'static, Result<ActionReport>>;
    /// Retries an assertion until it holds.
    fn expect(
        &self,
        app: AppId,
        locator: Locator,
        assertion: Assertion,
        negated: bool,
        timeout: Option<Duration>,
    ) -> BoxFuture<'static, Result<()>>;
    /// A window's pixels, or one node's part of them.
    fn render(&self, app: AppId, node: Option<Target>) -> BoxFuture<'static, Result<Frame>>;
}

type Apps = Arc<Mutex<BTreeMap<AppId, AsyncRemoteApp>>>;

/// Every app this client drives. Needs a multi-thread tokio runtime.
#[derive(Debug, Clone)]
pub struct RemoteHub {
    apps: Apps,
    next: Arc<AtomicU32>,
    config: RemoteConfig,
}

impl RemoteHub {
    /// A hub whose apps use `config`.
    #[must_use]
    pub fn new(config: RemoteConfig) -> Self {
        Self {
            apps: Arc::default(),
            next: Arc::new(AtomicU32::new(0)),
            config,
        }
    }

    /// Says hello over `connection` and drives it as one more app, such as a
    /// `HarnessConnection` in a test of code that takes a `RemoteClient`.
    pub fn add_connection(
        &self,
        connection: Arc<dyn Connection>,
    ) -> BoxFuture<'static, Result<AppInfo>> {
        let hub = self.clone();
        Box::pin(async move {
            let app = AsyncRemoteApp::with_connection(connection, hub.config.clone()).await?;
            hub.add(app).await
        })
    }

    fn add(&self, app: AsyncRemoteApp) -> BoxFuture<'static, Result<AppInfo>> {
        let apps = Arc::clone(&self.apps);
        let id = AppId(self.next.fetch_add(1, Ordering::Relaxed) + 1);
        Box::pin(async move {
            let info = AppInfo {
                app: id,
                name: app.welcome().app.clone(),
                windows: app.welcome().windows.clone(),
            };
            apps.lock().await.insert(id, app);
            Ok(info)
        })
    }

    fn with<T: Send + 'static>(
        &self,
        id: AppId,
        f: impl for<'a> FnOnce(&'a mut AsyncRemoteApp) -> BoxFuture<'a, Result<T>> + Send + 'static,
    ) -> BoxFuture<'static, Result<T>> {
        let apps = Arc::clone(&self.apps);
        Box::pin(async move {
            let mut apps = apps.lock().await;
            let app = apps.get_mut(&id).ok_or_else(|| {
                RemoteError::Refused(format!("there is no app {}; launch or attach one", id.0))
            })?;
            f(app).await
        })
    }
}

impl RemoteClient for RemoteHub {
    fn launch(&self, spec: LaunchSpec) -> BoxFuture<'static, Result<AppInfo>> {
        let hub = self.clone();
        Box::pin(async move {
            let mut command = Command::new(&spec.program);
            command.args(&spec.args);
            command.envs(spec.env.iter().map(|(k, v)| (k.as_str(), v.as_str())));
            let app = AsyncRemoteApp::launch(command, hub.config.clone()).await?;
            hub.add(app).await
        })
    }

    fn attach(&self, socket: PathBuf) -> BoxFuture<'static, Result<AppInfo>> {
        let hub = self.clone();
        Box::pin(async move {
            let app = AsyncRemoteApp::connect(&socket, hub.config.clone()).await?;
            hub.add(app).await
        })
    }

    fn close(&self, app: AppId) -> BoxFuture<'static, Result<Option<i32>>> {
        let apps = Arc::clone(&self.apps);
        Box::pin(async move {
            let removed = apps.lock().await.remove(&app);
            let Some(removed) = removed else {
                return Err(RemoteError::Refused(format!("there is no app {}", app.0)));
            };
            Ok(removed.close().await?.and_then(|status| status.code()))
        })
    }

    fn snapshot(&self, app: AppId) -> BoxFuture<'static, Result<TreeSnapshot>> {
        self.with(app, |app| {
            Box::pin(async move {
                let tree = app.snapshot().await?.clone();
                Ok(TreeSnapshot {
                    tree,
                    generation: app.generation(),
                })
            })
        })
    }

    fn act(
        &self,
        app: AppId,
        target: Target,
        action: RemoteAction,
    ) -> BoxFuture<'static, Result<ActionReport>> {
        self.with(app, move |app| {
            Box::pin(async move { app.act(&target, &action).await })
        })
    }

    fn press(&self, app: AppId, chord: Chord) -> BoxFuture<'static, Result<ActionReport>> {
        self.with(app, move |app| {
            Box::pin(async move { app.press(chord).await })
        })
    }

    fn expect(
        &self,
        app: AppId,
        locator: Locator,
        assertion: Assertion,
        negated: bool,
        timeout: Option<Duration>,
    ) -> BoxFuture<'static, Result<()>> {
        self.with(app, move |app| {
            Box::pin(async move { app.expect(&locator, &assertion, negated, timeout).await })
        })
    }

    fn render(&self, app: AppId, node: Option<Target>) -> BoxFuture<'static, Result<Frame>> {
        self.with(app, move |app| {
            Box::pin(async move { app.render(node.as_ref()).await })
        })
    }
}
