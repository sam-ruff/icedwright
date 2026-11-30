//! The MCP tools reference, from the `tools/list` result `icedwright-mcp` advertises. The
//! server is a binary with no library to link, so this reads the insta snapshot its own test
//! pins that result with; a change to a tool fails that test until the snapshot is accepted.

use serde_json::{Map, Value};

use super::{Generator, code, table};
use crate::error::{Error, Result};
use crate::tree::Tree;

pub const SOURCE: &str =
    "crates/icedwright-mcp/src/snapshots/icedwright_mcp__tools__tests__tool_schemas.snap";

/// One tool argument.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Argument {
    pub name: String,
    pub kind: String,
    pub required: bool,
    pub description: String,
}

/// One advertised tool.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tool {
    pub name: String,
    pub description: String,
    pub arguments: Vec<Argument>,
}

pub fn load(tree: &dyn Tree) -> Result<Vec<Tool>> {
    parse(&tree.read(SOURCE)?)
}

/// Reads the tools from an insta snapshot of the `tools/list` result, with either line ending,
/// since a Windows checkout may turn every `\n` into `\r\n`.
pub fn parse(snapshot: &str) -> Result<Vec<Tool>> {
    let problem = |what: &str| Error::new(format!("{SOURCE}: {what}"));
    let snapshot = snapshot.replace("\r\n", "\n");
    let body = snapshot
        .strip_prefix("---\n")
        .and_then(|rest| rest.split_once("\n---\n"))
        .map_or(snapshot.as_str(), |(_, body)| body);
    let list: Value = serde_json::from_str(body).map_err(|e| problem(&e.to_string()))?;
    let tools = list
        .get("tools")
        .and_then(Value::as_array)
        .ok_or_else(|| problem("no `tools` array"))?;
    tools
        .iter()
        .map(|tool| {
            let name = text(tool, "name").ok_or_else(|| problem("a tool has no name"))?;
            let schema = tool
                .get("inputSchema")
                .ok_or_else(|| problem(&format!("`{name}` has no inputSchema")))?;
            Ok(Tool {
                description: text(tool, "description").unwrap_or_default(),
                arguments: arguments(schema),
                name,
            })
        })
        .collect()
}

fn text(value: &Value, key: &str) -> Option<String> {
    value.get(key).and_then(Value::as_str).map(str::to_owned)
}

/// Required arguments first, then the rest, each in name order.
fn arguments(schema: &Value) -> Vec<Argument> {
    let empty = Map::new();
    let properties = schema
        .get("properties")
        .and_then(Value::as_object)
        .unwrap_or(&empty);
    let defs = schema
        .get("$defs")
        .and_then(Value::as_object)
        .unwrap_or(&empty);
    let required: Vec<&str> = schema
        .get("required")
        .and_then(Value::as_array)
        .map(|names| names.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    let mut arguments: Vec<Argument> = properties
        .iter()
        .map(|(name, property)| Argument {
            name: name.clone(),
            kind: kind(property, defs),
            required: required.contains(&name.as_str()),
            description: text(property, "description").unwrap_or_default(),
        })
        .collect();
    arguments.sort_by(|a, b| b.required.cmp(&a.required).then(a.name.cmp(&b.name)));
    arguments
}

/// A schema's type in words: `string`, `list of string`, or the values of an enum.
fn kind(schema: &Value, defs: &Map<String, Value>) -> String {
    if let Some(target) = schema.get("$ref").and_then(Value::as_str) {
        let resolved = target
            .strip_prefix("#/$defs/")
            .and_then(|name| defs.get(name));
        return resolved.map_or_else(|| "any JSON value".to_owned(), |def| kind(def, defs));
    }
    if let Some(choices) = schema.get("oneOf").and_then(Value::as_array) {
        let values: Vec<String> = choices
            .iter()
            .filter_map(|choice| choice.get("const").and_then(Value::as_str))
            .map(code)
            .collect();
        return or_list(&values);
    }
    if let Some(choices) = schema.get("anyOf").and_then(Value::as_array) {
        let kinds: Vec<String> = choices
            .iter()
            .filter(|choice| choice.get("type").and_then(Value::as_str) != Some("null"))
            .map(|choice| kind(choice, defs))
            .collect();
        return or_list(&kinds);
    }
    let types: Vec<&str> = match schema.get("type") {
        Some(Value::String(name)) => vec![name.as_str()],
        Some(Value::Array(names)) => names
            .iter()
            .filter_map(Value::as_str)
            .filter(|name| *name != "null")
            .collect(),
        _ => Vec::new(),
    };
    let kinds: Vec<String> = types
        .iter()
        .map(|name| match *name {
            "array" => schema.get("items").map_or_else(
                || "list".to_owned(),
                |items| format!("list of {}", kind(items, defs)),
            ),
            "object" => schema.get("additionalProperties").map_or_else(
                || "object".to_owned(),
                |values| format!("map of {}", kind(values, defs)),
            ),
            other => other.to_owned(),
        })
        .collect();
    if kinds.is_empty() {
        return "any JSON value".to_owned();
    }
    or_list(&kinds)
}

fn or_list(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} or {last}", rest.join(", ")),
    }
}

#[derive(Debug)]
pub struct McpGenerator {
    tools: Vec<Tool>,
}

impl McpGenerator {
    pub const PAGE: &str = "site/reference/mcp-tools.md";

    pub fn new(tools: Vec<Tool>) -> Self {
        Self { tools }
    }
}

impl Generator for McpGenerator {
    fn name(&self) -> &'static str {
        "mcp"
    }

    fn page(&self) -> &str {
        Self::PAGE
    }

    fn render(&self) -> String {
        let summary: Vec<Vec<String>> = self
            .tools
            .iter()
            .map(|tool| vec![code(&tool.name), tool.description.clone()])
            .collect();
        let mut out = table(&["Tool", "What it does"], &summary);
        for tool in &self.tools {
            out.push_str(&format!(
                "\n### `{}`\n\n{}\n\n",
                tool.name, tool.description
            ));
            if tool.arguments.is_empty() {
                out.push_str("It takes no arguments.\n");
                continue;
            }
            let rows: Vec<Vec<String>> = tool
                .arguments
                .iter()
                .map(|argument| {
                    vec![
                        code(&argument.name),
                        argument.kind.clone(),
                        if argument.required { "yes" } else { "" }.to_owned(),
                        argument.description.clone(),
                    ]
                })
                .collect();
            out.push_str(&table(
                &["Argument", "Type", "Required", "Description"],
                &rows,
            ));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SNAPSHOT: &str = r##"---
source: crates/icedwright-mcp/src/tools.rs
expression: list()
---
{
  "tools": [
    {
      "description": "Click an element.",
      "inputSchema": {
        "$defs": {
          "ButtonArg": {
            "oneOf": [
              { "const": "left", "type": "string" },
              { "const": "right", "type": "string" },
              { "const": "middle", "type": "string" }
            ]
          }
        },
        "properties": {
          "app": { "description": "The app id.", "type": ["integer", "null"] },
          "button": {
            "anyOf": [{ "$ref": "#/$defs/ButtonArg" }, { "type": "null" }],
            "description": "The button."
          },
          "modifiers": { "items": { "type": "string" }, "type": "array" },
          "ref": { "description": "The element's ref.", "type": "string" }
        },
        "required": ["ref"]
      },
      "name": "click"
    },
    {
      "description": "Close it.",
      "inputSchema": { "properties": {} },
      "name": "close"
    }
  ]
}
"##;

    #[test]
    fn tools_render_a_summary_and_an_argument_table_each() {
        let tools = parse(SNAPSHOT).unwrap();
        assert_eq!(
            McpGenerator::new(tools).render(),
            "| Tool | What it does |\n|---|---|\n\
             | `click` | Click an element. |\n\
             | `close` | Close it. |\n\
             \n### `click`\n\nClick an element.\n\n\
             | Argument | Type | Required | Description |\n|---|---|---|---|\n\
             | `ref` | string | yes | The element's ref. |\n\
             | `app` | integer | | The app id. |\n\
             | `button` | `left`, `right` or `middle` | | The button. |\n\
             | `modifiers` | list of string | | |\n\
             \n### `close`\n\nClose it.\n\nIt takes no arguments.\n"
        );
    }

    #[test]
    fn a_snapshot_checked_out_with_crlf_reads_the_same() {
        let crlf = SNAPSHOT.replace('\n', "\r\n");
        assert_eq!(parse(&crlf).unwrap(), parse(SNAPSHOT).unwrap());
    }

    #[test]
    fn a_snapshot_without_tools_is_an_error() {
        let Err(error) = parse("---\nexpression: list()\n---\n{}\n") else {
            panic!("an empty list parsed");
        };
        assert!(error.to_string().contains("`tools`"), "{error}");
    }
}
