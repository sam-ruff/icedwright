//! The MCP methods and the tool handlers, over `&dyn RemoteClient`.

use std::path::PathBuf;
use std::sync::Arc;

use base64::Engine as _;
use icedwright_check::CheckError;
use icedwright_remote::{AppId, RemoteClient, RemoteError};
use serde_json::{Value, json};
use tokio::sync::Mutex;

use crate::codegen;
use crate::render;
use crate::tools;
use crate::validate::{AppSession, Sessions, Shown, ToolCall, validate};

/// The latest MCP protocol version this server speaks, offered when the client asks for one
/// it does not.
const PROTOCOL_VERSION: &str = "2025-06-18";

/// Every MCP protocol version this server speaks. 2025-03-26 is left out because it requires
/// JSON-RPC batches, which this server does not accept.
const SUPPORTED_VERSIONS: &[&str] = &[PROTOCOL_VERSION, "2024-11-05"];

/// What a tool returns.
#[derive(Debug, Clone, PartialEq)]
pub enum Content {
    Text(String),
    Png(Vec<u8>),
}

/// The server's state: the client it drives apps through, the launch allowlist and what it
/// has shown the agent.
pub struct Server {
    client: Arc<dyn RemoteClient>,
    allow: Vec<PathBuf>,
    sessions: Mutex<Sessions>,
}

impl std::fmt::Debug for Server {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Server")
            .field("allow", &self.allow)
            .finish_non_exhaustive()
    }
}

fn describe(error: &RemoteError) -> String {
    let mut text = error.to_string();
    if let RemoteError::Check(CheckError::Failed { failure, .. }) = error
        && let Some(nearest) = &failure.last.nearest
    {
        text.push_str(&format!("\nnearest match: {nearest}"));
    }
    text
}

/// The version to answer `initialize` with: the client's own when this server speaks it,
/// otherwise the latest this server speaks, which the client may then refuse.
fn negotiate(asked: Option<&str>) -> &'static str {
    SUPPORTED_VERSIONS
        .iter()
        .copied()
        .find(|version| Some(*version) == asked)
        .unwrap_or(PROTOCOL_VERSION)
}

fn rpc_error(id: Value, code: i64, message: impl Into<String>) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message.into() } })
}

impl Server {
    pub fn new(client: Arc<dyn RemoteClient>, allow: Vec<PathBuf>) -> Self {
        Self {
            client,
            allow,
            sessions: Mutex::new(Sessions::default()),
        }
    }

    /// Answers one JSON-RPC line, or nothing for a notification.
    pub async fn handle_line(&self, line: &str) -> Option<String> {
        let Ok(message) = serde_json::from_str::<Value>(line) else {
            return Some(rpc_error(Value::Null, -32700, "the line is not JSON").to_string());
        };
        let id = message.get("id").cloned();
        let Some(method) = message.get("method").and_then(Value::as_str) else {
            return id.map(|id| rpc_error(id, -32600, "a request needs a method").to_string());
        };
        let params = message.get("params").cloned().unwrap_or_else(|| json!({}));
        let result = match method {
            "initialize" => {
                let asked = params.get("protocolVersion").and_then(Value::as_str);
                Ok(json!({
                    "protocolVersion": negotiate(asked),
                    "capabilities": { "tools": { "listChanged": false } },
                    "serverInfo": { "name": "icedwright-mcp", "version": env!("CARGO_PKG_VERSION") },
                }))
            }
            "ping" => Ok(json!({})),
            "tools/list" => Ok(tools::list()),
            "tools/call" => match params.get("name").and_then(Value::as_str) {
                Some(name) if tools::TOOLS.iter().any(|tool| tool.name == name) => {
                    let arguments = params
                        .get("arguments")
                        .cloned()
                        .unwrap_or_else(|| json!({}));
                    Ok(self.call_tool(name, arguments).await)
                }
                Some(name) => Err((-32602, format!("there is no tool {name:?}"))),
                None => Err((-32602, "tools/call needs a tool name".to_owned())),
            },
            other if other.starts_with("notifications/") => return None,
            other => Err((-32601, format!("there is no method {other:?}"))),
        };
        let id = id?;
        Some(match result {
            Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }).to_string(),
            Err((code, message)) => rpc_error(id, code, message).to_string(),
        })
    }

    /// Runs a tool, returning its MCP result.
    pub async fn call_tool(&self, name: &str, arguments: Value) -> Value {
        let mut sessions = self.sessions.lock().await;
        let outcome = match validate(name, arguments, &sessions, &self.allow) {
            Ok(call) => self.execute(call, &mut sessions).await,
            Err(error) => Err(error.to_string()),
        };
        match outcome {
            Ok(Content::Text(text)) => {
                json!({ "content": [{ "type": "text", "text": text }], "isError": false })
            }
            Ok(Content::Png(bytes)) => json!({
                "content": [{
                    "type": "image",
                    "data": base64::engine::general_purpose::STANDARD.encode(bytes),
                    "mimeType": "image/png",
                }],
                "isError": false,
            }),
            Err(text) => json!({ "content": [{ "type": "text", "text": text }], "isError": true }),
        }
    }

    async fn snapshot(
        &self,
        app: AppId,
        window: Option<u32>,
        sessions: &mut Sessions,
    ) -> Result<Content, String> {
        let snapshot = self.client.snapshot(app).await.map_err(|e| describe(&e))?;
        let session = sessions.apps.entry(app).or_default();
        session.snapshots += 1;
        let yaml = render::snapshot_yaml(&snapshot.tree, window);
        let header = format!(
            "snapshot {} of app {} (generation {})\n",
            session.snapshots, app.0, snapshot.generation.0
        );
        session.shown = Some(Shown {
            number: session.snapshots,
            snapshot,
        });
        Ok(Content::Text(header + &yaml))
    }

    fn added(
        &self,
        info: &icedwright_remote::AppInfo,
        program: Option<String>,
        sessions: &mut Sessions,
    ) -> Content {
        sessions.apps.insert(
            info.app,
            AppSession {
                program,
                ..AppSession::default()
            },
        );
        sessions.latest = Some(info.app);
        let windows: Vec<String> = info
            .windows
            .iter()
            .map(|w| format!("{} {:?}", w.id.0, w.title))
            .collect();
        Content::Text(format!(
            "app {} ({}) with windows: {}",
            info.app.0,
            info.name,
            windows.join(", ")
        ))
    }

    async fn execute(&self, call: ToolCall, sessions: &mut Sessions) -> Result<Content, String> {
        let failed = |e: RemoteError| describe(&e);
        match call {
            ToolCall::Launch(spec) => {
                let program = spec.program.display().to_string();
                let info = self.client.launch(spec).await.map_err(failed)?;
                Ok(self.added(&info, Some(program), sessions))
            }
            ToolCall::AttachSocket(socket) => {
                let info = self.client.attach(socket).await.map_err(failed)?;
                Ok(self.added(&info, None, sessions))
            }
            ToolCall::AttachApp(name) => {
                let socket = find_socket(&name)?;
                let info = self.client.attach(socket).await.map_err(failed)?;
                Ok(self.added(&info, None, sessions))
            }
            ToolCall::Close(app) => {
                let status = self.client.close(app).await.map_err(failed)?;
                sessions.apps.remove(&app);
                if sessions.latest == Some(app) {
                    sessions.latest = sessions.apps.keys().next_back().copied();
                }
                Ok(Content::Text(match status {
                    Some(code) => format!("app {} exited with status {code}", app.0),
                    None => format!("app {} closed", app.0),
                }))
            }
            ToolCall::Snapshot { app, window } => self.snapshot(app, window, sessions).await,
            ToolCall::Act {
                app,
                target,
                action,
                step,
                submit,
            } => {
                let _ = self.client.act(app, target, action).await.map_err(failed)?;
                let mut steps = vec![step];
                if submit {
                    let enter = "Enter"
                        .parse()
                        .map_err(|e: icedwright_types::ChordError| e.to_string())?;
                    let _ = self.client.press(app, enter).await.map_err(failed)?;
                    steps.push(crate::validate::Step::Press("Enter".to_owned()));
                }
                sessions.apps.entry(app).or_default().steps.extend(steps);
                self.snapshot(app, None, sessions).await
            }
            ToolCall::Press { app, chord, step } => {
                let _ = self.client.press(app, chord).await.map_err(failed)?;
                sessions.apps.entry(app).or_default().steps.push(step);
                self.snapshot(app, None, sessions).await
            }
            ToolCall::Screenshot { app, target } => {
                let frame = self.client.render(app, target).await.map_err(failed)?;
                let png = render::png(&frame).map_err(|e| e.to_string())?;
                Ok(Content::Png(png))
            }
            ToolCall::Expect {
                app,
                locator,
                assertion,
                negated,
                timeout,
                step,
                snapshot,
            } => {
                self.client
                    .expect(app, locator, assertion, negated, timeout)
                    .await
                    .map_err(failed)?;
                sessions.apps.entry(app).or_default().steps.push(step);
                if snapshot {
                    return self.snapshot(app, None, sessions).await;
                }
                Ok(Content::Text("passed".to_owned()))
            }
            ToolCall::Generate { app, style } => {
                let session = sessions.apps.get(&app).cloned().unwrap_or_default();
                Ok(Content::Text(codegen::generate(
                    style,
                    session.program.as_deref(),
                    &session.steps,
                )))
            }
        }
    }
}

/// Whether `file` is the socket the probe opens for `app`: `<app>-<pid>.sock`.
fn is_socket_of(file: &str, app: &str) -> bool {
    let Some(pid) = file
        .strip_prefix(app)
        .and_then(|rest| rest.strip_prefix('-'))
        .and_then(|rest| rest.strip_suffix(".sock"))
    else {
        return false;
    };
    !pid.is_empty() && pid.bytes().all(|b| b.is_ascii_digit())
}

/// The one socket in `$XDG_RUNTIME_DIR/icedwright/` named for `app`.
fn find_socket(app: &str) -> Result<PathBuf, String> {
    let runtime = std::env::var_os("XDG_RUNTIME_DIR")
        .ok_or_else(|| "app_attach.app: XDG_RUNTIME_DIR is not set".to_owned())?;
    let dir = PathBuf::from(runtime).join("icedwright");
    let found: Vec<PathBuf> = std::fs::read_dir(&dir)
        .map_err(|e| format!("app_attach.app: {} cannot be read: {e}", dir.display()))?
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .filter(|path| {
            path.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| is_socket_of(n, app))
        })
        .collect();
    match found.as_slice() {
        [one] => Ok(one.clone()),
        [] => Err(format!(
            "app_attach.app: no socket for {app:?} in {}",
            dir.display()
        )),
        many => Err(format!(
            "app_attach.app: {} sockets for {app:?}; pass `socket` instead",
            many.len()
        )),
    }
}

#[cfg(test)]
mod harness_tests;
#[cfg(test)]
mod tests;
