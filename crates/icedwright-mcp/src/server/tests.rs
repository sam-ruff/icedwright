//! Tool dispatch against `MockRemoteClient`.

use futures::FutureExt;
use icedwright_protocol::{
    AnnotationSource, Generation, RawAnnotation, RawCall, RawNode, RawTree, RawWindow,
    RawWindowInfo, WindowId,
};
use icedwright_remote::{AppInfo, MockRemoteClient, RemoteAction, Target, TreeSnapshot};
use icedwright_semantics::infer;
use icedwright_types::{Frame, Physical, Rect, Role, ScaleFactor, Size};
use mockall::predicate::always;

use super::*;

fn rect(x: f32, y: f32, width: f32, height: f32) -> Rect {
    Rect {
        x,
        y,
        width,
        height,
    }
}

fn annotated(role: Role, name: &str, bounds: Rect) -> RawNode {
    let annotation = RawAnnotation {
        source: AnnotationSource::App,
        role: Some(role),
        name: Some(name.to_owned()),
        ..RawAnnotation::default()
    };
    RawNode::new(RawCall::Annotation(Box::new(annotation)), bounds)
}

fn demo_tree() -> TreeSnapshot {
    let raw = RawTree {
        windows: vec![RawWindow {
            id: Some(WindowId(0)),
            info: Some(RawWindowInfo {
                id: WindowId(0),
                title: "Remote demo".to_owned(),
                size: Size::new(400.0, 300.0),
                scale_factor: ScaleFactor::default(),
            }),
            root: RawNode::new(RawCall::Group, rect(0.0, 0.0, 400.0, 300.0)).with_children([
                annotated(Role::TextBox, "New item", rect(10.0, 10.0, 200.0, 30.0)),
                annotated(Role::Button, "Add", rect(220.0, 10.0, 60.0, 30.0)),
                annotated(Role::CheckBox, "Done", rect(10.0, 50.0, 20.0, 20.0)),
            ]),
        }],
    };
    TreeSnapshot {
        tree: infer(&raw),
        generation: Generation(4),
    }
}

fn reference(role: Role) -> String {
    let tree = demo_tree().tree;
    tree.iter()
        .find(|node| node.role == role)
        .map(|node| node.id.to_string())
        .unwrap_or_default()
}

fn launched(client: &mut MockRemoteClient) {
    client.expect_launch().times(1).returning(|_| {
        async {
            Ok(AppInfo {
                app: AppId(1),
                name: "remote_demo".to_owned(),
                windows: Vec::new(),
            })
        }
        .boxed()
    });
    client
        .expect_snapshot()
        .returning(|_| async { Ok(demo_tree()) }.boxed());
}

fn allow() -> Vec<PathBuf> {
    vec![PathBuf::from("target/debug/remote-demo")]
}

async fn started(client: MockRemoteClient) -> Server {
    let server = Server::new(Arc::new(client), allow());
    let launch = server
        .call_tool(
            "app_launch",
            json!({ "command": "target/debug/remote-demo" }),
        )
        .await;
    assert_eq!(launch["isError"], false, "{launch}");
    let snapshot = server.call_tool("snapshot", json!({})).await;
    assert_eq!(snapshot["isError"], false, "{snapshot}");
    server
}

fn text(result: &Value) -> String {
    result["content"][0]["text"]
        .as_str()
        .unwrap_or_default()
        .to_owned()
}

#[tokio::test]
async fn an_unlisted_command_is_refused_without_launching() {
    let mut client = MockRemoteClient::new();
    client.expect_launch().never();
    let server = Server::new(Arc::new(client), allow());
    let result = server
        .call_tool("app_launch", json!({ "command": "/bin/sh" }))
        .await;
    assert_eq!(result["isError"], true);
    assert!(
        text(&result).starts_with("app_launch.command: \"/bin/sh\" is not on the allowlist"),
        "{result}"
    );
}

#[tokio::test]
async fn a_snapshot_is_yaml_with_refs() {
    let mut client = MockRemoteClient::new();
    launched(&mut client);
    let server = Server::new(Arc::new(client), allow());
    let _ = server
        .call_tool(
            "app_launch",
            json!({ "command": "target/debug/remote-demo" }),
        )
        .await;
    let snapshot = text(&server.call_tool("snapshot", json!({})).await);
    assert!(
        snapshot.starts_with("snapshot 1 of app 1 (generation 4)"),
        "{snapshot}"
    );
    assert!(snapshot.contains("- window \"Remote demo\""), "{snapshot}");
    assert!(
        snapshot.contains(&format!("button \"Add\" [ref={}]", reference(Role::Button))),
        "{snapshot}"
    );
}

#[tokio::test]
async fn a_click_by_ref_acts_on_that_node_with_its_snapshot_generation() {
    let mut client = MockRemoteClient::new();
    launched(&mut client);
    let path = demo_tree()
        .tree
        .iter()
        .find(|node| node.role == Role::Button)
        .map(|node| node.path.clone());
    let Some(path) = path else {
        panic!("no button");
    };
    let expected = Target::Node {
        path,
        generation: Generation(4),
    };
    client
        .expect_act()
        .withf(move |app, target, action| {
            *app == AppId(1) && *target == expected && *action == RemoteAction::click()
        })
        .times(1)
        .returning(|_, _, _| async { Ok(icedwright_check::ActionReport::default()) }.boxed());
    let server = started(client).await;
    let result = server
        .call_tool(
            "click",
            json!({ "element": "Add button", "ref": reference(Role::Button) }),
        )
        .await;
    assert_eq!(result["isError"], false, "{result}");
    assert!(text(&result).starts_with("snapshot 2"), "{result}");
}

#[tokio::test]
async fn a_ref_from_an_app_that_changed_asks_for_a_new_snapshot() {
    let mut client = MockRemoteClient::new();
    launched(&mut client);
    client.expect_act().returning(|_, _, _| {
        async {
            Err(RemoteError::Refused(
                "the app changed, take a new snapshot".to_owned(),
            ))
        }
        .boxed()
    });
    let server = started(client).await;
    let result = server
        .call_tool(
            "click",
            json!({ "element": "Add", "ref": reference(Role::Button) }),
        )
        .await;
    assert_eq!(result["isError"], true);
    assert_eq!(text(&result), "the app changed, take a new snapshot");
}

#[tokio::test]
async fn a_ref_missing_from_the_snapshot_names_the_range() {
    let mut client = MockRemoteClient::new();
    launched(&mut client);
    client.expect_act().never();
    let server = started(client).await;
    let result = server
        .call_tool("click", json!({ "element": "?", "ref": "e99" }))
        .await;
    assert_eq!(result["isError"], true);
    let message = text(&result);
    assert!(
        message.starts_with("click.ref: no element e99 in snapshot 1 (it has e"),
        "{message}"
    );
    assert!(message.ends_with("; take a new snapshot"), "{message}");
}

#[tokio::test]
async fn unknown_fields_bad_chords_and_bad_selectors_name_their_path() {
    let mut client = MockRemoteClient::new();
    launched(&mut client);
    client.expect_press().never();
    client.expect_expect().never();
    let server = started(client).await;
    let unknown = server
        .call_tool(
            "click",
            json!({ "element": "x", "ref": "e1", "colour": "red" }),
        )
        .await;
    assert!(
        text(&unknown).starts_with("click.colour: unknown field `colour`"),
        "{unknown}"
    );
    let chord = server
        .call_tool("press", json!({ "key": "Control+Nope" }))
        .await;
    assert!(
        text(&chord).starts_with("press.key: expected a chord"),
        "{chord}"
    );
    let selector = server
        .call_tool(
            "expect",
            json!({ "locator": "role=buton", "assertion": "to_be_visible" }),
        )
        .await;
    assert!(
        text(&selector).starts_with("expect.locator: not a selector"),
        "{selector}"
    );
    let matcher = server
        .call_tool(
            "expect",
            json!({ "locator": "role=button", "assertion": "to_be_purple" }),
        )
        .await;
    assert!(text(&matcher).starts_with("expect.assertion:"), "{matcher}");
    let modifier = server
        .call_tool(
            "click",
            json!({ "element": "x", "ref": reference(Role::Button), "modifiers": ["Hyper"] }),
        )
        .await;
    assert!(
        text(&modifier).starts_with("click.modifiers[0]:"),
        "{modifier}"
    );
}

#[tokio::test]
async fn to_be_checked_on_a_button_is_refused_before_any_request() {
    let mut client = MockRemoteClient::new();
    launched(&mut client);
    client.expect_expect().never();
    let server = started(client).await;
    let by_ref = server
        .call_tool(
            "expect",
            json!({ "ref": reference(Role::Button), "assertion": "to_be_checked" }),
        )
        .await;
    assert!(
        text(&by_ref).starts_with("expect.ref: to_be_checked needs a role"),
        "{by_ref}"
    );
    let by_locator = server
        .call_tool(
            "expect",
            json!({ "locator": "role=button[name=\"Add\"]", "assertion": "to_be_checked" }),
        )
        .await;
    assert!(
        text(&by_locator).starts_with("expect.locator: to_be_checked needs a role"),
        "{by_locator}"
    );
}

#[tokio::test]
async fn an_expectation_on_a_checkbox_reaches_the_client() {
    let mut client = MockRemoteClient::new();
    launched(&mut client);
    client
        .expect_expect()
        .with(always(), always(), always(), always(), always())
        .times(1)
        .returning(|_, _, _, _, _| async { Ok(()) }.boxed());
    let server = started(client).await;
    let result = server
        .call_tool(
            "expect",
            json!({ "ref": reference(Role::CheckBox), "assertion": "to_be_checked" }),
        )
        .await;
    assert_eq!(text(&result), "passed");
}

#[tokio::test]
async fn a_session_generates_a_test_that_replays_it() {
    let mut client = MockRemoteClient::new();
    launched(&mut client);
    client
        .expect_act()
        .returning(|_, _, _| async { Ok(icedwright_check::ActionReport::default()) }.boxed());
    client
        .expect_press()
        .returning(|_, _| async { Ok(icedwright_check::ActionReport::default()) }.boxed());
    client
        .expect_expect()
        .returning(|_, _, _, _, _| async { Ok(()) }.boxed());
    let server = started(client).await;
    let _ = server
        .call_tool(
            "fill",
            json!({ "element": "New item", "ref": reference(Role::TextBox), "text": "Milk" }),
        )
        .await;
    let _ = server.call_tool("press", json!({ "key": "Enter" })).await;
    let waited = server
        .call_tool("wait_for", json!({ "text": "Milk" }))
        .await;
    assert!(text(&waited).starts_with("snapshot"), "{waited}");
    let code = text(
        &server
            .call_tool("generate_test", json!({ "style": "remote" }))
            .await,
    );
    assert!(
        code.contains("app.get_by_role(role::TextBox).name(\"New item\").fill(\"Milk\")?;"),
        "{code}"
    );
    assert!(
        code.contains("app.keyboard().press(chord!(Enter))?;"),
        "{code}"
    );
    assert!(
        code.contains("expect(app.get_by_text(\"Milk\")).to_be_visible()?;"),
        "{code}"
    );
}

#[tokio::test]
async fn fill_on_a_button_is_refused() {
    let mut client = MockRemoteClient::new();
    launched(&mut client);
    client.expect_act().never();
    let server = started(client).await;
    let result = server
        .call_tool(
            "fill",
            json!({ "element": "Add", "ref": reference(Role::Button), "text": "x" }),
        )
        .await;
    assert!(text(&result).starts_with("fill.ref:"), "{result}");
}

#[tokio::test]
async fn a_screenshot_is_png_image_content() {
    let mut client = MockRemoteClient::new();
    launched(&mut client);
    client.expect_render().returning(|_, _| {
        async {
            Frame::new(
                vec![0; 16],
                Physical::new(Size::new(2, 2)),
                ScaleFactor::default(),
            )
            .map_err(RemoteError::other)
        }
        .boxed()
    });
    let server = started(client).await;
    let result = server.call_tool("screenshot", json!({})).await;
    assert_eq!(result["content"][0]["type"], "image");
    assert_eq!(result["content"][0]["mimeType"], "image/png");
}

#[tokio::test]
async fn tools_need_an_app_first() {
    let server = Server::new(Arc::new(MockRemoteClient::new()), allow());
    let result = server.call_tool("snapshot", json!({})).await;
    assert!(
        text(&result).starts_with("snapshot.app: no app is open"),
        "{result}"
    );
}

#[test]
fn an_app_name_finds_only_its_own_sockets() {
    assert!(is_socket_of("todo-4242.sock", "todo"));
    assert!(!is_socket_of("todo-list-4242.sock", "todo"));
    assert!(!is_socket_of("todo-.sock", "todo"));
    assert!(!is_socket_of("todo-4242.sock.bak", "todo"));
    assert!(!is_socket_of("client-12-0.sock", "client"));
    assert!(is_socket_of("todo-list-4242.sock", "todo-list"));
}

#[tokio::test]
async fn an_unknown_tool_is_an_invalid_params_error() {
    let server = Server::new(Arc::new(MockRemoteClient::new()), allow());
    let reply = server
        .handle_line(
            r#"{"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"teleport"}}"#,
        )
        .await
        .unwrap_or_default();
    let reply: Value = serde_json::from_str(&reply).unwrap_or(Value::Null);
    assert_eq!(reply["error"]["code"], -32602);
}

async fn negotiated(params: &str) -> Value {
    let server = Server::new(Arc::new(MockRemoteClient::new()), allow());
    let line = format!(r#"{{"jsonrpc":"2.0","id":1,"method":"initialize","params":{params}}}"#);
    let reply = server.handle_line(&line).await.unwrap_or_default();
    let reply: Value = serde_json::from_str(&reply).unwrap_or(Value::Null);
    reply["result"]["protocolVersion"].clone()
}

#[tokio::test]
async fn initialize_answers_a_supported_version_with_the_same_version() {
    for version in SUPPORTED_VERSIONS {
        let params = format!(r#"{{"protocolVersion":"{version}","capabilities":{{}}}}"#);
        assert_eq!(negotiated(&params).await, *version);
    }
}

#[tokio::test]
async fn initialize_answers_an_unknown_version_with_the_latest_supported() {
    for asked in ["1999-01-01", "2099-12-31", "not a date"] {
        let params = format!(r#"{{"protocolVersion":"{asked}","capabilities":{{}}}}"#);
        assert_eq!(negotiated(&params).await, PROTOCOL_VERSION, "{asked}");
    }
}

#[tokio::test]
async fn initialize_without_a_version_answers_the_latest_supported() {
    assert_eq!(negotiated("{}").await, PROTOCOL_VERSION);
    assert_eq!(
        negotiated(r#"{"protocolVersion":7}"#).await,
        PROTOCOL_VERSION
    );
}
