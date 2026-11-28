//! Each tool's arguments as a struct, from which both the advertised schema and the parser
//! come, so the two cannot drift.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

/// An argument an agent got wrong, with its JSON path.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{path}: {message}")]
pub struct ToolError {
    /// `tool.argument`, such as `click.ref`.
    pub path: String,
    /// What was expected and what arrived.
    pub message: String,
}

impl ToolError {
    pub fn new(tool: &str, argument: &str, message: impl Into<String>) -> Self {
        let path = if argument.is_empty() {
            tool.to_owned()
        } else {
            format!("{tool}.{argument}")
        };
        Self {
            path,
            message: message.into(),
        }
    }
}

/// A mouse button.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ButtonArg {
    /// The primary button.
    Left,
    /// The secondary button.
    Right,
    /// The wheel button.
    Middle,
}

/// The code `generate_test` writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Style {
    /// A test against the in-process harness.
    Harness,
    /// A test that launches the real binary through `icedwright-remote`.
    Remote,
}

/// Starts an app from the allowlist with the remote endpoint on.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AppLaunch {
    /// The program, which must be on the server's allowlist.
    pub command: String,
    /// Its arguments.
    #[serde(default)]
    pub args: Vec<String>,
    /// Extra environment variables.
    #[serde(default)]
    pub env: BTreeMap<String, String>,
}

/// Connects to an app that is already listening.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AppAttach {
    /// The socket path.
    #[serde(default)]
    pub socket: Option<String>,
    /// Or the app's name, looked up in `$XDG_RUNTIME_DIR/icedwright/`.
    #[serde(default)]
    pub app: Option<String>,
}

/// Closes an app the server launched or attached.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AppClose {
    /// The app id, or the latest app.
    #[serde(default)]
    pub app: Option<u32>,
}

/// The semantic tree as YAML, with a ref on every node that can be acted on.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SnapshotArgs {
    /// The app id, or the latest app.
    #[serde(default)]
    pub app: Option<u32>,
    /// Only this window.
    #[serde(default)]
    pub window: Option<u32>,
}

/// Clicks an element from the latest snapshot.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Click {
    /// The app id, or the latest app.
    #[serde(default)]
    pub app: Option<u32>,
    /// What the element is, in words, for the session log.
    pub element: String,
    /// The element's ref from the latest snapshot, such as `e5`.
    #[serde(rename = "ref")]
    pub reference: String,
    /// The button, left by default.
    #[serde(default)]
    pub button: Option<ButtonArg>,
    /// Modifiers held, such as `Control`.
    #[serde(default)]
    pub modifiers: Vec<String>,
}

/// Replaces a text box's text.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Fill {
    /// The app id, or the latest app.
    #[serde(default)]
    pub app: Option<u32>,
    /// What the element is, in words.
    pub element: String,
    /// The element's ref.
    #[serde(rename = "ref")]
    pub reference: String,
    /// The new text.
    pub text: String,
    /// Press Enter afterwards.
    #[serde(default)]
    pub submit: bool,
}

/// Presses a key chord.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Press {
    /// The app id, or the latest app.
    #[serde(default)]
    pub app: Option<u32>,
    /// A chord such as `Control+S` or `Enter`.
    pub key: String,
}

/// Moves the pointer over an element.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Hover {
    /// The app id, or the latest app.
    #[serde(default)]
    pub app: Option<u32>,
    /// What the element is, in words.
    pub element: String,
    /// The element's ref.
    #[serde(rename = "ref")]
    pub reference: String,
}

/// Drags one element onto another.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Drag {
    /// The app id, or the latest app.
    #[serde(default)]
    pub app: Option<u32>,
    /// What the element is, in words.
    pub element: String,
    /// The dragged element's ref.
    #[serde(rename = "ref")]
    pub reference: String,
    /// The ref of the element it is dropped on.
    pub target_ref: String,
}

/// A PNG of the window, or of one element.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ScreenshotArgs {
    /// The app id, or the latest app.
    #[serde(default)]
    pub app: Option<u32>,
    /// Crop to this element.
    #[serde(default, rename = "ref")]
    pub reference: Option<String>,
}

/// Retries an assertion until it holds or times out.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[must_use]
pub struct Expect {
    /// The app id, or the latest app.
    #[serde(default)]
    pub app: Option<u32>,
    /// A selector, such as `role=button[name="Save"]`.
    #[serde(default)]
    pub locator: Option<String>,
    /// Or an element's ref.
    #[serde(default, rename = "ref")]
    pub reference: Option<String>,
    /// A matcher name, such as `to_be_visible` or `to_have_text`.
    pub assertion: String,
    /// The matcher's value, for those that take one.
    #[serde(default)]
    pub value: Option<Value>,
    /// Reverse the matcher.
    #[serde(default)]
    pub not: bool,
    /// How long to retry, 30 seconds by default.
    #[serde(default)]
    pub timeout_ms: Option<u64>,
}

/// Waits for text to appear or go, or for an element to reach a state.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WaitFor {
    /// The app id, or the latest app.
    #[serde(default)]
    pub app: Option<u32>,
    /// Text that should appear.
    #[serde(default)]
    pub text: Option<String>,
    /// Text that should go.
    #[serde(default)]
    pub text_gone: Option<String>,
    /// A selector, with `state`.
    #[serde(default)]
    pub locator: Option<String>,
    /// `visible`, `hidden`, `attached` or `detached`.
    #[serde(default)]
    pub state: Option<String>,
    /// How long to wait, 30 seconds by default.
    #[serde(default)]
    pub timeout_ms: Option<u64>,
}

/// Rust code for the session so far.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GenerateTest {
    /// The app id, or the latest app.
    #[serde(default)]
    pub app: Option<u32>,
    /// Which kind of test.
    pub style: Style,
}

/// One advertised tool.
pub struct ToolSpec {
    pub name: &'static str,
    pub description: &'static str,
    pub schema: fn() -> Value,
}

fn schema<T: JsonSchema>() -> Value {
    serde_json::to_value(schemars::schema_for!(T)).unwrap_or_else(|_| json!({ "type": "object" }))
}

/// Every tool, in the order the list shows them.
pub const TOOLS: &[ToolSpec] = &[
    ToolSpec {
        name: "app_launch",
        description: "Start an app from the server's allowlist with the remote endpoint on.",
        schema: schema::<AppLaunch>,
    },
    ToolSpec {
        name: "app_attach",
        description: "Connect to an app already listening, by socket path or app name.",
        schema: schema::<AppAttach>,
    },
    ToolSpec {
        name: "app_close",
        description: "Close an app; a launched app exits.",
        schema: schema::<AppClose>,
    },
    ToolSpec {
        name: "snapshot",
        description: "The app's semantic tree as YAML. Nodes an agent can act on carry [ref=eN].",
        schema: schema::<SnapshotArgs>,
    },
    ToolSpec {
        name: "click",
        description: "Click an element by its ref from the latest snapshot. Returns the next snapshot.",
        schema: schema::<Click>,
    },
    ToolSpec {
        name: "fill",
        description: "Replace a text box's text. Returns the next snapshot.",
        schema: schema::<Fill>,
    },
    ToolSpec {
        name: "press",
        description: "Press a key chord such as Control+S. Returns the next snapshot.",
        schema: schema::<Press>,
    },
    ToolSpec {
        name: "hover",
        description: "Move the pointer over an element. Returns the next snapshot.",
        schema: schema::<Hover>,
    },
    ToolSpec {
        name: "drag",
        description: "Drag one element onto another. Returns the next snapshot.",
        schema: schema::<Drag>,
    },
    ToolSpec {
        name: "screenshot",
        description: "A PNG of the window, or cropped to one element.",
        schema: schema::<ScreenshotArgs>,
    },
    ToolSpec {
        name: "expect",
        description: "Retry an assertion until it holds; the failure names the nearest match.",
        schema: schema::<Expect>,
    },
    ToolSpec {
        name: "wait_for",
        description: "Wait for text to appear or go, or a locator to reach a state. Returns the snapshot.",
        schema: schema::<WaitFor>,
    },
    ToolSpec {
        name: "generate_test",
        description: "Rust code that replays the session so far.",
        schema: schema::<GenerateTest>,
    },
];

/// The `tools/list` result.
pub fn list() -> Value {
    let tools: Vec<Value> = TOOLS
        .iter()
        .map(|tool| {
            json!({
                "name": tool.name,
                "description": tool.description,
                "inputSchema": (tool.schema)(),
            })
        })
        .collect();
    json!({ "tools": tools })
}

/// Parses a tool's arguments, naming the argument at fault.
pub fn parse<T: DeserializeOwned>(tool: &str, arguments: Value) -> Result<T, ToolError> {
    serde_path_to_error::deserialize::<_, T>(arguments).map_err(|error| {
        let inner = error.inner().to_string();
        let mut path = error.path().to_string();
        if path == "." {
            path = unknown_field(&inner).unwrap_or_default();
        }
        ToolError::new(tool, &path, inner)
    })
}

/// The field serde names in an "unknown field" or "missing field" message.
fn unknown_field(message: &str) -> Option<String> {
    let rest = message
        .strip_prefix("unknown field `")
        .or_else(|| message.strip_prefix("missing field `"))?;
    rest.split('`').next().map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_and_missing_fields_name_the_argument() {
        let unknown = parse::<Click>("click", json!({ "element": "x", "ref": "e1", "colour": 1 }));
        let Err(error) = unknown else {
            panic!("an unknown field was accepted");
        };
        assert_eq!(error.path, "click.colour");
        let missing = parse::<Fill>("fill", json!({ "element": "x", "ref": "e1" }));
        assert_eq!(missing.err().map(|e| e.path), Some("fill.text".to_owned()));
        let wrong = parse::<Press>("press", json!({ "key": 5 }));
        assert_eq!(wrong.err().map(|e| e.path), Some("press.key".to_owned()));
    }

    #[test]
    fn tool_schemas() {
        // Sorted, since a workspace build can turn on serde_json's preserve_order.
        insta::with_settings!({ sort_maps => true }, {
            insta::assert_json_snapshot!(list());
        });
    }
}
