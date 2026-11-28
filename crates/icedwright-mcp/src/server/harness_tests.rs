//! The stdio session of the display test, against `examples/remote-demo` running in an
//! in-process harness through `HarnessConnection`, so the server's mapping onto a real
//! client is covered without a display.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use futures::future::BoxFuture;
use icedwright::Harness;
use icedwright_check::{ActionReport, Assertion};
use icedwright_locator::Locator;
use icedwright_remote::{
    AppId, AppInfo, Connection, HarnessConnection, LaunchSpec, RemoteAction, RemoteClient,
    RemoteConfig, RemoteError, RemoteHub, Target, TreeSnapshot,
};
use icedwright_types::Frame;
use icedwright_types::input::Chord;

use super::*;

/// A hub whose `app_launch` starts `remote-demo` in a harness instead of a process.
struct HarnessedHub(RemoteHub);

impl RemoteClient for HarnessedHub {
    fn launch(&self, _spec: LaunchSpec) -> BoxFuture<'static, Result<AppInfo, RemoteError>> {
        let connection =
            HarnessConnection::builder("remote-demo", || Harness::new(remote_demo::program()))
                .resolvable::<remote_demo::Load>()
                .spawn();
        let hub = self.0.clone();
        Box::pin(async move {
            let connection: Arc<dyn Connection> = Arc::new(connection?);
            hub.add_connection(connection).await
        })
    }

    fn attach(&self, socket: PathBuf) -> BoxFuture<'static, Result<AppInfo, RemoteError>> {
        self.0.attach(socket)
    }

    fn close(&self, app: AppId) -> BoxFuture<'static, Result<Option<i32>, RemoteError>> {
        self.0.close(app)
    }

    fn snapshot(&self, app: AppId) -> BoxFuture<'static, Result<TreeSnapshot, RemoteError>> {
        self.0.snapshot(app)
    }

    fn act(
        &self,
        app: AppId,
        target: Target,
        action: RemoteAction,
    ) -> BoxFuture<'static, Result<ActionReport, RemoteError>> {
        self.0.act(app, target, action)
    }

    fn press(
        &self,
        app: AppId,
        chord: Chord,
    ) -> BoxFuture<'static, Result<ActionReport, RemoteError>> {
        self.0.press(app, chord)
    }

    fn expect(
        &self,
        app: AppId,
        locator: Locator,
        assertion: Assertion,
        negated: bool,
        timeout: Option<Duration>,
    ) -> BoxFuture<'static, Result<(), RemoteError>> {
        self.0.expect(app, locator, assertion, negated, timeout)
    }

    fn render(
        &self,
        app: AppId,
        node: Option<Target>,
    ) -> BoxFuture<'static, Result<Frame, RemoteError>> {
        self.0.render(app, node)
    }
}

fn text(result: &Value) -> String {
    result["content"][0]["text"]
        .as_str()
        .unwrap_or_default()
        .to_owned()
}

/// The ref on the YAML line for `role "name"`.
fn ref_for(snapshot: &str, role: &str, name: &str) -> Option<String> {
    let wanted = format!("{role} {name:?}");
    snapshot
        .lines()
        .find(|line| line.contains(&wanted))
        .and_then(|line| line.split("[ref=").nth(1))
        .and_then(|rest| rest.split(']').next())
        .map(str::to_owned)
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agent_session_through_the_harness() {
    let hub = HarnessedHub(RemoteHub::new(RemoteConfig::default()));
    let server = Server::new(Arc::new(hub), vec![PathBuf::from("remote-demo")]);
    let launched = server
        .call_tool("app_launch", json!({ "command": "remote-demo" }))
        .await;
    assert_eq!(launched["isError"], false, "{launched}");
    assert!(text(&launched).starts_with("app 1"), "{launched}");

    let snapshot = text(&server.call_tool("snapshot", json!({})).await);
    let Some(reference) = ref_for(&snapshot, "textbox", "New item") else {
        panic!("no New item box in {snapshot}");
    };
    let filled = server
        .call_tool(
            "fill",
            json!({ "element": "New item", "ref": reference, "text": "Milk" }),
        )
        .await;
    assert_eq!(filled["isError"], false, "{filled}");
    let pressed = server.call_tool("press", json!({ "key": "Enter" })).await;
    assert_eq!(pressed["isError"], false, "{pressed}");
    let waited = server
        .call_tool("wait_for", json!({ "text": "Milk" }))
        .await;
    assert!(text(&waited).contains("Milk"), "{waited}");

    let shot = server.call_tool("screenshot", json!({})).await;
    assert_eq!(shot["content"][0]["mimeType"], "image/png", "{shot}");
    let code = text(
        &server
            .call_tool("generate_test", json!({ "style": "remote" }))
            .await,
    );
    assert!(code.contains(".fill(\"Milk\")"), "{code}");

    let closed = server.call_tool("app_close", json!({})).await;
    assert_eq!(closed["isError"], false, "{closed}");
}
