//! Partial semantic snapshots: a template lists only the nodes and states a test cares about,
//! as Playwright's ARIA snapshots do, and is matched against a tree through its YAML form.
//!
//! ```yaml
//! - /children: equal
//! - listitem:
//!   - checkbox "Water the beans" [checked=false]
//! - listitem /Sow( the)? leeks/
//! ```
//!
//! The grammar is the semantic YAML plus a regular expression in slashes wherever a name or a
//! text may go, bare states meaning true, and `- /children: equal` or
//! `- /children: deep-equal` as the first entry of a level to require its children exactly.
//!
//! Matching:
//!
//! - An entry matches a node when the role is equal and the name, states, attributes and text
//!   it lists match. What it leaves out is not checked.
//! - Top-level entries match anywhere in the subject's subtree, the subject included, each
//!   strictly later in document order than the one before.
//! - Below that, an entry's children match a subsequence of the node's children, in order.
//!   `equal` makes that level exact; `deep-equal` makes every level below exact too.
//! - A quoted name or text is the whole text after collapsing whitespace.
//!
//! The tree is first written with [`yaml::write`] and read back with [`yaml::read`], so the
//! matcher sees exactly what a snapshot shows: unnamed generics hoisted away and owned
//! subtrees under their owner. Each entry takes the earliest node it matches, which is enough
//! because whether an entry matches a node does not depend on its siblings.

mod matcher;
mod parse;
#[cfg(test)]
mod tests;

use core::fmt;
use std::str::FromStr;

use icedwright_locator::TextMatch;
use icedwright_semantics::yaml;
use icedwright_semantics::{NodeId, SemanticTree};
use icedwright_types::{Role, StateName, StateValue};

/// A parsed template, ready to match against any number of trees.
#[derive(Debug, Clone, PartialEq)]
pub struct Template {
    source: String,
    /// The source line number of each line in `source`.
    line_numbers: Vec<usize>,
    root: Level,
}

impl Template {
    /// Parses a template. Indentation common to every line is ignored, so a template can be
    /// indented to sit inside a raw string.
    pub fn parse(source: &str) -> Result<Template, TemplateError> {
        let root = parse::parse(source)?;
        if root.entries.is_empty() && root.mode.is_none() {
            return Err(TemplateError {
                line: 1,
                column: 1,
                message: "a template needs at least one entry".to_owned(),
                text: source.lines().next().unwrap_or_default().to_owned(),
            });
        }
        let line_numbers = source
            .lines()
            .enumerate()
            .filter(|(_, line)| !line.trim().is_empty())
            .map(|(index, _)| index + 1)
            .collect();
        Ok(Template {
            source: dedent(source),
            line_numbers,
            root,
        })
    }

    /// The template as written, without its common indentation.
    #[must_use]
    pub fn source(&self) -> &str {
        &self.source
    }

    /// Matches the template against the subtree at `root`.
    pub fn matches(&self, tree: &SemanticTree, root: NodeId) -> MatchReport {
        matcher::run(self, tree, root)
    }
}

impl FromStr for Template {
    type Err = TemplateError;

    fn from_str(source: &str) -> Result<Self, TemplateError> {
        Template::parse(source)
    }
}

fn dedent(source: &str) -> String {
    let indent = source
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| line.len() - line.trim_start_matches(' ').len())
        .min()
        .unwrap_or(0);
    let mut out = String::new();
    for line in source.lines().filter(|line| !line.trim().is_empty()) {
        out.push_str(line.get(indent..).unwrap_or(line).trim_end());
        out.push('\n');
    }
    out
}

/// A template that could not be parsed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("template line {line}, column {column}: {message}\n  {text}\n  {caret}^", caret = " ".repeat(column.saturating_sub(1)))]
pub struct TemplateError {
    /// The line, from 1, counting from the first line of the source.
    pub line: usize,
    /// The column, from 1, after the common indentation.
    pub column: usize,
    /// What was wrong.
    pub message: String,
    /// The offending line, without the common indentation.
    pub text: String,
}

/// The outcome of [`Template::matches`].
#[derive(Debug, Clone, PartialEq, Eq)]
#[must_use]
pub struct MatchReport {
    /// The first entry that failed, or `None` when the template matched.
    pub mismatch: Option<Mismatch>,
    /// The template as written.
    pub template: String,
    /// The subject's YAML, as the matcher saw it.
    pub actual: String,
}

impl MatchReport {
    /// Whether the template matched.
    #[must_use]
    pub fn is_match(&self) -> bool {
        self.mismatch.is_none()
    }
}

/// The template above the actual YAML of the level where matching failed.
impl fmt::Display for MatchReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Some(mismatch) = &self.mismatch else {
            return f.write_str("the template matches");
        };
        writeln!(f, "{mismatch}")?;
        writeln!(f)?;
        writeln!(f, "template:")?;
        for (index, line) in self.template.lines().enumerate() {
            let marker = if index + 1 == mismatch.template_index {
                '>'
            } else {
                ' '
            };
            writeln!(f, "{marker} {line}")?;
        }
        writeln!(f)?;
        writeln!(f, "actual, where it was looked for:")?;
        if mismatch.scope.is_empty() {
            writeln!(f, "  (nothing)")?;
        }
        for line in mismatch.scope.lines() {
            writeln!(f, "  {line}")?;
        }
        Ok(())
    }
}

/// The first template entry that did not match, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mismatch {
    /// The entry's line in the template source, from 1.
    pub line: usize,
    /// The entry's line among the template's non-blank lines, from 1.
    pub template_index: usize,
    /// The entry as written, without its children.
    pub expected: String,
    /// The nearest actual node, as its YAML line.
    pub found: Option<String>,
    /// Why it did not match.
    pub reason: Reason,
    /// The actual YAML of the subtree the entry was looked for in.
    pub scope: String,
}

/// Why an entry did not match the nearest node.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Reason {
    /// No node with the role, nor anything close.
    Missing,
    /// The role differs.
    Role {
        /// The node's role.
        found: Role,
    },
    /// The name differs.
    Name {
        /// The node's name.
        found: Option<String>,
    },
    /// A state differs or is not reported.
    State {
        /// The state.
        state: StateName,
        /// What the template asks for.
        expected: StateValue,
        /// What the node reports.
        found: Option<StateValue>,
    },
    /// An attribute other than a state differs.
    Attribute {
        /// Its name.
        name: String,
        /// What the template asks for.
        expected: String,
        /// What the node has.
        found: Option<String>,
    },
    /// The text after the colon differs.
    Text {
        /// The node's text.
        found: String,
    },
    /// The node is there, but before an entry the template lists ahead of it.
    OutOfOrder {
        /// The template line it must come after.
        after: usize,
    },
    /// A level that must be exact has a node the template does not list.
    Extra,
    /// The tree's own YAML could not be read back, which is a bug in icedwright.
    Unreadable(String),
}

impl fmt::Display for Mismatch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let line = self.line;
        let expected = &self.expected;
        let found = self.found.as_deref().unwrap_or("nothing");
        match &self.reason {
            Reason::Missing => {
                write!(
                    f,
                    "template line {line}: expected {expected}, found no match"
                )
            }
            Reason::Extra => write!(
                f,
                "template line {line}: the children must be exactly those listed, found an extra {found}"
            ),
            Reason::OutOfOrder { after } => write!(
                f,
                "template line {line}: expected {expected} after line {after}, found it before: {found}"
            ),
            Reason::Unreadable(message) => {
                write!(f, "the tree's YAML could not be read back: {message}")
            }
            reason => {
                write!(
                    f,
                    "template line {line}: expected {expected}, found {found}: "
                )?;
                write_why(f, reason)
            }
        }
    }
}

fn write_why(f: &mut fmt::Formatter<'_>, reason: &Reason) -> fmt::Result {
    match reason {
        Reason::Role { found } => write!(f, "role is {}", found.selector_name()),
        Reason::Name { found: Some(name) } => write!(f, "name is {name:?}"),
        Reason::Name { found: None } => f.write_str("it has no name"),
        Reason::State {
            state,
            expected,
            found: Some(found),
        } => write!(f, "state {state} is {found}, expected {expected}"),
        Reason::State {
            state,
            expected,
            found: None,
        } => write!(f, "state {state} is not reported, expected {expected}"),
        Reason::Attribute {
            name,
            expected,
            found: Some(found),
        } => write!(f, "{name} is {found}, expected {expected}"),
        Reason::Attribute {
            name,
            expected,
            found: None,
        } => write!(f, "it has no {name}, expected {expected}"),
        Reason::Text { found } => write!(f, "text is {found:?}"),
        _ => Ok(()),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Children {
    Contain,
    Equal,
    DeepEqual,
}

#[derive(Debug, Clone, PartialEq, Default)]
struct Level {
    mode: Option<Children>,
    directive_line: Option<usize>,
    value: Option<TextMatch>,
    entries: Vec<Entry>,
}

#[derive(Debug, Clone, PartialEq)]
struct Entry {
    line: usize,
    key: String,
    role: Role,
    name: Option<TextMatch>,
    attrs: Vec<Attr>,
    text: Option<TextMatch>,
    children: Level,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NumberField {
    Value,
    Min,
    Max,
    Step,
}

impl NumberField {
    const fn name(self) -> &'static str {
        match self {
            NumberField::Value => "value",
            NumberField::Min => "min",
            NumberField::Max => "max",
            NumberField::Step => "step",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Attr {
    State(StateName, StateValue),
    Level(u16),
    Position(u32),
    SetSize(u32),
    Description(TextMatch),
    Placeholder(TextMatch),
    Tooltip(TextMatch),
    Prop(String, TextMatch),
    Number(NumberField, f64),
}

/// Writes one node's line, without children, as [`yaml::write`] would.
fn key_line(tree: &SemanticTree, id: NodeId) -> String {
    if tree.get(id).is_none_or(|node| node.role == Role::Window) {
        return "window".to_owned();
    }
    let options = yaml::YamlOptions {
        depth: Some(0),
        ..yaml::YamlOptions::default()
    };
    let text = yaml::write(tree, id, &options);
    text.lines()
        .next()
        .unwrap_or_default()
        .trim_start()
        .trim_start_matches("- ")
        .to_owned()
}
