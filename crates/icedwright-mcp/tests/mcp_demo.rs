//! `icedwright-mcp` as a child process over stdio, driving `examples/remote-demo`. It opens a
//! real window, so it is ignored by default and runs under `scripts/with-display.sh`.

use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use serde_json::{Value, json};

fn demo() -> PathBuf {
    if let Some(path) = std::env::var_os("ICEDWRIGHT_REMOTE_DEMO") {
        return PathBuf::from(path);
    }
    let target = std::env::var_os("CARGO_TARGET_DIR").map_or_else(
        || PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target"),
        PathBuf::from,
    );
    target.join("debug").join("remote-demo")
}

struct Mcp {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    next: u64,
}

type Error = Box<dyn std::error::Error>;

impl Mcp {
    fn start() -> Result<Self, Error> {
        let mut child = Command::new(env!("CARGO_BIN_EXE_icedwright-mcp"))
            .arg("--allow")
            .arg(demo())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        let stdin = child.stdin.take().ok_or("no stdin")?;
        let stdout = BufReader::new(child.stdout.take().ok_or("no stdout")?);
        Ok(Self {
            child,
            stdin,
            stdout,
            next: 0,
        })
    }

    /// Sends a request and reads lines until its reply, which blocks until it comes.
    fn call(&mut self, method: &str, params: Value) -> Result<Value, Error> {
        self.next += 1;
        let request =
            json!({ "jsonrpc": "2.0", "id": self.next, "method": method, "params": params });
        writeln!(self.stdin, "{request}")?;
        self.stdin.flush()?;
        loop {
            let mut line = String::new();
            if self.stdout.read_line(&mut line)? == 0 {
                return Err("the server closed its stdout".into());
            }
            let reply: Value = serde_json::from_str(&line)?;
            if reply["id"] == self.next {
                return Ok(reply);
            }
        }
    }

    fn tool(&mut self, name: &str, arguments: Value) -> Result<Value, Error> {
        let reply = self.call(
            "tools/call",
            json!({ "name": name, "arguments": arguments }),
        )?;
        let result = reply["result"].clone();
        if result["isError"] == true {
            return Err(format!("{name} failed: {result}").into());
        }
        Ok(result)
    }
}

impl Drop for Mcp {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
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

#[test]
#[ignore = "display: starts examples/remote-demo through icedwright-mcp under a display server"]
fn an_agent_session_over_stdio() -> Result<(), Error> {
    let mut mcp = Mcp::start()?;
    let init = mcp.call(
        "initialize",
        json!({ "protocolVersion": "2025-06-18", "capabilities": {} }),
    )?;
    assert_eq!(init["result"]["serverInfo"]["name"], "icedwright-mcp");
    let launched = mcp.tool("app_launch", json!({ "command": demo() }))?;
    assert!(text(&launched).starts_with("app 1"), "{launched}");

    let snapshot = text(&mcp.tool("snapshot", json!({}))?);
    let reference = ref_for(&snapshot, "textbox", "New item").ok_or("no New item box")?;
    let _ = mcp.tool(
        "fill",
        json!({ "element": "New item", "ref": reference, "text": "Milk" }),
    )?;
    let _ = mcp.tool("press", json!({ "key": "Enter" }))?;
    let waited = text(&mcp.tool("wait_for", json!({ "text": "Milk" }))?);
    assert!(waited.contains("Milk"), "{waited}");

    let shot = mcp.tool("screenshot", json!({}))?;
    assert_eq!(shot["content"][0]["mimeType"], "image/png");
    let code = text(&mcp.tool("generate_test", json!({ "style": "remote" }))?);
    assert!(code.contains(".fill(\"Milk\")"), "{code}");

    let closed = text(&mcp.tool("app_close", json!({}))?);
    assert!(closed.contains("status 0"), "{closed}");
    Ok(())
}
