//! Every built-in matcher as a value, its evaluation over a tree, and custom node matchers.

use std::borrow::Cow;
use std::fmt;

use icedwright_locator::{
    AnyRole, Diagnosis, Locator, Resolution, TextMatch, resolve, resolve_all,
};
use icedwright_semantics::{Kind, Node, NodeId, NodePath, SemanticTree, Value};
use icedwright_types::{Checked, Ratio, Role, StateName};

use crate::actionability::visible_part;
use crate::error::CheckError;

/// What `to_have_value` compares: text, or a number within a tolerance.
#[derive(Debug, Clone, PartialEq)]
pub enum ValueMatch {
    /// The value as text.
    Text(TextMatch),
    /// The value as a number.
    Number {
        /// The expected number.
        value: f64,
        /// The largest difference that still matches.
        tolerance: f64,
    },
}

impl ValueMatch {
    /// A number within `tolerance` of `value`.
    #[must_use]
    pub fn within(value: f64, tolerance: f64) -> Self {
        ValueMatch::Number {
            value,
            tolerance: tolerance.abs(),
        }
    }

    fn matches(&self, value: &Value) -> bool {
        match (self, value) {
            (ValueMatch::Text(text), Value::Text(actual)) => text.matches(actual),
            (ValueMatch::Text(text), Value::Number { now, .. }) => text.matches(&now.to_string()),
            (ValueMatch::Number { value, tolerance }, Value::Number { now, .. }) => {
                (now - value).abs() <= *tolerance
            }
            (ValueMatch::Number { value, tolerance }, Value::Text(actual)) => actual
                .trim()
                .parse::<f64>()
                .is_ok_and(|now| (now - value).abs() <= *tolerance),
        }
    }
}

impl From<&str> for ValueMatch {
    fn from(text: &str) -> Self {
        ValueMatch::Text(text.into())
    }
}

impl From<String> for ValueMatch {
    fn from(text: String) -> Self {
        ValueMatch::Text(text.into())
    }
}

impl From<TextMatch> for ValueMatch {
    fn from(text: TextMatch) -> Self {
        ValueMatch::Text(text)
    }
}

impl From<f64> for ValueMatch {
    fn from(value: f64) -> Self {
        ValueMatch::within(value, 0.0)
    }
}

impl fmt::Display for ValueMatch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ValueMatch::Text(text) => write!(f, "value {text}"),
            ValueMatch::Number { value, tolerance } if *tolerance == 0.0 => {
                write!(f, "value {value}")
            }
            ValueMatch::Number { value, tolerance } => write!(f, "value {value} ± {tolerance}"),
        }
    }
}

/// One built-in matcher, for the harness, the remote client and the MCP server alike.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum Assertion {
    /// `to_be_attached`.
    Attached,
    /// `to_be_visible`.
    Visible,
    /// `to_be_hidden`.
    Hidden,
    /// `to_be_enabled`.
    Enabled,
    /// `to_be_disabled`.
    Disabled,
    /// `to_be_focused`.
    Focused,
    /// `to_be_in_viewport`, or `to_be_in_viewport_ratio` with a ratio.
    InViewport(Option<Ratio>),
    /// `to_have_text`.
    Text(TextMatch),
    /// `to_have_texts`.
    Texts(Vec<TextMatch>),
    /// `to_contain_text`.
    ContainText(TextMatch),
    /// `to_have_count`.
    Count(usize),
    /// `to_have_role`.
    Role(Role),
    /// `to_have_accessible_name`.
    AccessibleName(TextMatch),
    /// `to_have_accessible_description`.
    AccessibleDescription(TextMatch),
    /// `to_be_checked` and `to_be_checked_with`.
    Checked(Checked),
    /// `to_be_pressed`.
    Pressed,
    /// `to_be_expanded`.
    Expanded,
    /// `to_be_selected`.
    Selected,
    /// `to_have_value`.
    Value(ValueMatch),
    /// `to_have_level`.
    Level(u16),
    /// `to_be_editable`.
    Editable,
}

/// One attempt's verdict, before `not()` is applied.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outcome {
    /// Whether the matcher holds.
    pub pass: bool,
    /// What it wants, such as `visible`.
    pub expected: String,
    /// What it found.
    pub received: String,
    /// Anything else worth printing.
    pub detail: Option<String>,
}

impl Outcome {
    /// An outcome from its parts.
    #[must_use]
    pub fn new(pass: bool, expected: impl Into<String>, received: impl Into<String>) -> Self {
        Self {
            pass,
            expected: expected.into(),
            received: received.into(),
            detail: None,
        }
    }

    /// Passes when the two are equal, printing both with `Debug`.
    #[must_use]
    pub fn compare<T: PartialEq + fmt::Debug>(expected: T, received: T) -> Self {
        Self::new(
            expected == received,
            format!("{expected:?}"),
            format!("{received:?}"),
        )
    }

    /// The same outcome with a detail line.
    #[must_use]
    pub fn detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = Some(detail.into());
        self
    }
}

/// Why an attempt can count neither as a pass nor, under `not()`, as a failure.
#[derive(Debug, Clone, PartialEq)]
pub enum Blocked {
    /// The matcher reads a node and the locator matched none.
    NotAttached,
    /// The matcher reads a state no source reports. Unknown is not false.
    Unknown {
        /// The state.
        state: StateName,
        /// The node's path.
        node: NodePath,
    },
}

/// What one attempt found.
#[derive(Debug, Clone, PartialEq)]
pub struct Evaluation {
    /// The verdict.
    pub outcome: Outcome,
    /// How many nodes the locator matched, for the trace.
    pub matches: usize,
    /// The nearest match, printed, for the trace.
    pub nearest: Option<String>,
    /// The node it resolved to.
    pub resolved: Option<NodePath>,
    /// Why nothing matched, when nothing did.
    pub diagnosis: Option<Diagnosis>,
    /// Set when the attempt can count neither way.
    pub blocked: Option<Blocked>,
}

impl Evaluation {
    /// Whether the attempt is what the assertion wants: a pass, or a failure under `not()`.
    #[must_use]
    pub fn wanted(&self, negated: bool) -> bool {
        self.blocked.is_none() && self.outcome.pass != negated
    }
}

impl From<Outcome> for Evaluation {
    fn from(outcome: Outcome) -> Self {
        Self {
            outcome,
            matches: 0,
            nearest: None,
            resolved: None,
            diagnosis: None,
            blocked: None,
        }
    }
}

/// The sources that can report a state iced does not.
pub const STATE_REMEDY: &str = "annotate the widget with semantic(..), or build the iced-cube \
                                component with its `icedwright` feature, so a source reports it";

/// What a widget expectation exposes to a custom matcher on each attempt.
#[derive(Debug, Clone, Copy)]
pub struct NodeView<'a> {
    tree: &'a SemanticTree,
    node: &'a Node,
    resolution: &'a Resolution,
}

impl<'a> NodeView<'a> {
    /// The tree.
    #[must_use]
    pub fn tree(&self) -> &'a SemanticTree {
        self.tree
    }

    /// The node the locator resolved to.
    #[must_use]
    pub fn node(&self) -> &'a Node {
        self.node
    }

    /// Every match of the locator, with its step trace.
    #[must_use]
    pub fn resolution(&self) -> &'a Resolution {
        self.resolution
    }

    /// The node's window root.
    #[must_use]
    pub fn window(&self) -> Option<&'a Node> {
        let id = self.tree.window(self.node.window)?;
        self.tree.get(id)
    }

    /// Every node below this one, depth first, following `owns`.
    pub fn descendants(&self) -> impl Iterator<Item = &'a Node> + 'a {
        let tree = self.tree;
        tree.descendants(self.node.id)
            .filter_map(move |id| tree.get(id))
    }

    /// The node's text content.
    #[must_use]
    pub fn text(&self) -> &'a str {
        self.tree.text_content(self.node.id)
    }
}

/// A matcher teams write for their own widgets. It must be pure: the retry loop calls it once
/// per attempt.
pub trait NodeMatcher {
    /// The matcher's name, such as `to_have_rows`.
    fn name(&self) -> Cow<'static, str>;
    /// The verdict for this attempt.
    fn check(&self, view: &NodeView<'_>) -> Outcome;
}

/// Evaluates a custom matcher against the node `locator` resolves to.
pub fn evaluate_matcher(
    tree: &SemanticTree,
    locator: &Locator<AnyRole>,
    matcher: &dyn NodeMatcher,
) -> Result<Evaluation, CheckError> {
    let expected = matcher.name();
    let id = match single(tree, locator, &expected)? {
        Ok(id) => id,
        Err(missing) => return Ok(missing),
    };
    let resolution = resolve_all(tree, locator);
    let Some(node) = tree.get(id) else {
        return Ok(not_attached(&expected, None));
    };
    let view = NodeView {
        tree,
        node,
        resolution: &resolution,
    };
    Ok(found(matcher.check(&view), node))
}

/// The node, or the evaluation for "nothing matched". Strictness and other refusals are
/// errors.
fn single(
    tree: &SemanticTree,
    locator: &Locator<AnyRole>,
    expected: &str,
) -> Result<Result<NodeId, Evaluation>, CheckError> {
    match resolve(tree, locator) {
        Ok(id) => Ok(Ok(id)),
        Err(icedwright_locator::Error::NotFound { diagnosis, .. }) => {
            Ok(Err(not_attached(expected, Some(diagnosis))))
        }
        Err(other) => Err(CheckError::Resolve(other)),
    }
}

fn not_attached(expected: &str, diagnosis: Option<Diagnosis>) -> Evaluation {
    let nearest = diagnosis
        .as_ref()
        .and_then(Diagnosis::nearest)
        .map(|near| near.locator.to_string());
    Evaluation {
        outcome: Outcome::new(false, expected, "not attached"),
        matches: 0,
        nearest,
        resolved: None,
        diagnosis,
        blocked: Some(Blocked::NotAttached),
    }
}

fn found(outcome: Outcome, node: &Node) -> Evaluation {
    Evaluation {
        outcome,
        matches: 1,
        nearest: None,
        resolved: Some(node.path.clone()),
        diagnosis: None,
        blocked: None,
    }
}

fn unknown(expected: &str, state: StateName, node: &Node) -> Evaluation {
    let mut evaluation = found(Outcome::new(false, expected, "unknown"), node);
    evaluation.blocked = Some(Blocked::Unknown {
        state,
        node: node.path.clone(),
    });
    evaluation
}

/// The kind of source behind a node, for "Received: disabled (annotation from ..)".
fn provenance(node: &Node) -> String {
    match &node.kind {
        Kind::Annotated(name) => format!("annotation from {name}"),
        Kind::Component(name) => format!("annotation from {name}"),
        Kind::Inferred(kind) => format!("inferred from {}", kind.name()),
    }
}

fn flag(
    node: &Node,
    state: StateName,
    value: Option<bool>,
    on: &str,
    off: &str,
    want: bool,
) -> Evaluation {
    let expected = if want { on } else { off };
    let Some(value) = value else {
        return unknown(expected, state, node);
    };
    let received = if value { on } else { off };
    found(
        Outcome::new(
            value == want,
            expected,
            format!("{received} ({})", provenance(node)),
        ),
        node,
    )
}

/// `to_contain_text`'s test: the match as a substring, whatever kind it was built as.
fn as_substring(text: &TextMatch) -> TextMatch {
    let Ok(ast) = icedwright_locator::selector::parse(&format!("text={text}")) else {
        return text.clone();
    };
    let Some(icedwright_locator::__private::AstStep::Scope {
        engine: icedwright_locator::__private::AstEngine::Text(parsed),
        ..
    }) = ast.steps.first()
    else {
        return text.clone();
    };
    if parsed.kind == icedwright_locator::__private::AstTextKind::Regex {
        return text.clone();
    }
    let mut contains = TextMatch::contains(parsed.text.clone());
    if parsed.ignore_case {
        contains = contains.ignore_case();
    }
    if parsed.preserve_whitespace {
        contains = contains.preserve_whitespace();
    }
    contains
}

impl Assertion {
    /// The matcher's name, as a test writes it.
    #[must_use]
    pub fn name(&self) -> &'static str {
        match self {
            Assertion::Attached => "to_be_attached",
            Assertion::Visible => "to_be_visible",
            Assertion::Hidden => "to_be_hidden",
            Assertion::Enabled => "to_be_enabled",
            Assertion::Disabled => "to_be_disabled",
            Assertion::Focused => "to_be_focused",
            Assertion::InViewport(None) => "to_be_in_viewport",
            Assertion::InViewport(Some(_)) => "to_be_in_viewport_ratio",
            Assertion::Text(_) => "to_have_text",
            Assertion::Texts(_) => "to_have_texts",
            Assertion::ContainText(_) => "to_contain_text",
            Assertion::Count(_) => "to_have_count",
            Assertion::Role(_) => "to_have_role",
            Assertion::AccessibleName(_) => "to_have_accessible_name",
            Assertion::AccessibleDescription(_) => "to_have_accessible_description",
            Assertion::Checked(Checked::True) => "to_be_checked",
            Assertion::Checked(_) => "to_be_checked_with",
            Assertion::Pressed => "to_be_pressed",
            Assertion::Expanded => "to_be_expanded",
            Assertion::Selected => "to_be_selected",
            Assertion::Value(_) => "to_have_value",
            Assertion::Level(_) => "to_have_level",
            Assertion::Editable => "to_be_editable",
        }
    }

    /// What it wants, as the report prints it.
    #[must_use]
    pub fn expected(&self) -> String {
        match self {
            Assertion::Attached => "attached".into(),
            Assertion::Visible => "visible".into(),
            Assertion::Hidden => "hidden".into(),
            Assertion::Enabled => "enabled".into(),
            Assertion::Disabled => "disabled".into(),
            Assertion::Focused => "focused".into(),
            Assertion::InViewport(None) => "in the viewport".into(),
            Assertion::InViewport(Some(ratio)) => {
                format!("at least {ratio} of its area in the viewport")
            }
            Assertion::Text(text) => format!("text {text}"),
            Assertion::Texts(texts) => format!(
                "texts [{}]",
                texts
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            Assertion::ContainText(text) => format!("text containing {text}"),
            Assertion::Count(count) => format!("{count} matching nodes"),
            Assertion::Role(role) => format!("role {role}"),
            Assertion::AccessibleName(name) => format!("name {name}"),
            Assertion::AccessibleDescription(text) => format!("description {text}"),
            Assertion::Checked(state) => checked_word(*state).into(),
            Assertion::Pressed => "pressed".into(),
            Assertion::Expanded => "expanded".into(),
            Assertion::Selected => "selected".into(),
            Assertion::Value(value) => value.to_string(),
            Assertion::Level(level) => format!("level {level}"),
            Assertion::Editable => "editable".into(),
        }
    }

    /// Evaluates the matcher against `tree`. Strictness failures, wrong narrowings and invalid
    /// patterns are errors, returned on the first attempt; "nothing matched yet" is an
    /// evaluation, so the retry loop keeps waiting.
    pub fn evaluate(
        &self,
        tree: &SemanticTree,
        locator: &Locator<AnyRole>,
    ) -> Result<Evaluation, CheckError> {
        let expected = self.expected();
        match self {
            Assertion::Hidden => return many(tree, locator, &expected, hidden),
            Assertion::Count(count) => {
                let count = *count;
                return many(tree, locator, &expected, move |_, nodes| {
                    Outcome::new(
                        nodes.len() == count,
                        format!("{count} matching nodes"),
                        format!("{} matching nodes", nodes.len()),
                    )
                });
            }
            Assertion::Texts(texts) => {
                return many(tree, locator, &expected, |tree, nodes| {
                    let actual: Vec<&str> = nodes.iter().map(|n| tree.text_content(n.id)).collect();
                    let pass = actual.len() == texts.len()
                        && texts
                            .iter()
                            .zip(&actual)
                            .all(|(want, got)| want.matches(got));
                    Outcome::new(pass, expected.clone(), format!("{actual:?}"))
                });
            }
            _ => {}
        }
        let id = match single(tree, locator, &expected)? {
            Ok(id) => id,
            // Absence is an answer for these two, so `not()` can pass on it.
            Err(mut missing) if matches!(self, Assertion::Attached | Assertion::Visible) => {
                missing.blocked = None;
                return Ok(missing);
            }
            Err(missing) => return Ok(missing),
        };
        let Some(node) = tree.get(id) else {
            return Ok(not_attached(&expected, None));
        };
        Ok(self.on_node(tree, node, expected))
    }

    fn on_node(&self, tree: &SemanticTree, node: &Node, expected: String) -> Evaluation {
        let states = &node.states;
        let text = || tree.text_content(node.id);
        let compare = |pass: bool, received: String| {
            found(Outcome::new(pass, expected.clone(), received), node)
        };
        match self {
            Assertion::Attached => compare(true, "attached".into()),
            Assertion::Visible => {
                let (pass, received) = visibility(node);
                compare(pass, received.into())
            }
            Assertion::Enabled | Assertion::Disabled => flag(
                node,
                StateName::Disabled,
                states.disabled.map(|d| !d),
                "enabled",
                "disabled",
                *self == Assertion::Enabled,
            ),
            Assertion::Focused => flag(
                node,
                StateName::Focused,
                states.focused,
                "focused",
                "not focused",
                true,
            ),
            Assertion::InViewport(ratio) => {
                let share = viewport_share(node);
                let wanted = ratio.map_or(0.0, Ratio::get);
                let pass = share > 0.0 && share >= wanted;
                compare(
                    pass,
                    format!("{:.0}% of its area in the viewport", share * 100.0),
                )
            }
            Assertion::Text(want) => compare(want.matches(text()), format!("{:?}", text())),
            Assertion::ContainText(want) => {
                compare(as_substring(want).matches(text()), format!("{:?}", text()))
            }
            Assertion::Role(role) => compare(node.role == *role, format!("role {}", node.role)),
            Assertion::AccessibleName(want) => {
                let name = node.name.as_deref().unwrap_or("");
                compare(want.matches(name), format!("name {name:?}"))
            }
            Assertion::AccessibleDescription(want) => {
                let description = node.description.as_deref().unwrap_or("");
                compare(
                    want.matches(description),
                    format!("description {description:?}"),
                )
            }
            Assertion::Checked(want) => match states.checked {
                None => unknown(&expected, StateName::Checked, node),
                Some(state) => compare(
                    state == *want,
                    format!("{} ({})", checked_word(state), provenance(node)),
                ),
            },
            Assertion::Pressed => flag(
                node,
                StateName::Pressed,
                states.pressed,
                "pressed",
                "not pressed",
                true,
            ),
            Assertion::Expanded => flag(
                node,
                StateName::Expanded,
                states.expanded,
                "expanded",
                "collapsed",
                true,
            ),
            Assertion::Selected => flag(
                node,
                StateName::Selected,
                states.selected,
                "selected",
                "not selected",
                true,
            ),
            Assertion::Value(want) => match &node.value {
                None => compare(false, "no value".into()),
                Some(value) => compare(want.matches(value), describe_value(value)),
            },
            Assertion::Level(level) => match node.set.level {
                None => compare(false, "no level".into()),
                Some(actual) => compare(actual == *level, format!("level {actual}")),
            },
            Assertion::Editable => match (states.disabled, states.readonly) {
                (None, _) => unknown(&expected, StateName::Disabled, node),
                (_, None) => unknown(&expected, StateName::Readonly, node),
                (Some(disabled), Some(readonly)) => compare(
                    !disabled && !readonly,
                    match (disabled, readonly) {
                        (true, _) => "disabled".into(),
                        (false, true) => "read-only".into(),
                        (false, false) => "editable".into(),
                    },
                ),
            },
            Assertion::Hidden | Assertion::Count(_) | Assertion::Texts(_) => {
                compare(false, "evaluated over every match".into())
            }
        }
    }
}

fn checked_word(state: Checked) -> &'static str {
    match state {
        Checked::True => "checked",
        Checked::False => "unchecked",
        Checked::Mixed => "mixed",
    }
}

fn describe_value(value: &Value) -> String {
    match value {
        Value::Text(text) => format!("value {text:?}"),
        Value::Number { now, .. } => format!("value {now}"),
    }
}

fn visibility(node: &Node) -> (bool, &'static str) {
    if node.states.hidden {
        return (false, "hidden");
    }
    if visible_part(node).is_none() {
        return (false, "no visible part");
    }
    (true, "visible")
}

/// The share of the node's area inside the window and every enclosing viewport.
fn viewport_share(node: &Node) -> f32 {
    let area = node.bounds.area();
    if area <= 0.0 {
        return 0.0;
    }
    visible_part(node).map_or(0.0, |v| (v.area() / area).clamp(0.0, 1.0))
}

fn hidden(_: &SemanticTree, nodes: &[&Node]) -> Outcome {
    let shown = nodes.iter().filter(|n| visibility(n).0).count();
    let received = match (nodes.len(), shown) {
        (0, _) => "not attached".to_owned(),
        (_, 0) => "attached with no visible part".to_owned(),
        (_, 1) => "visible".to_owned(),
        (_, many) => format!("{many} visible nodes"),
    };
    Outcome::new(shown == 0, "hidden", received)
}

/// Evaluates a matcher over every match, which never fails on strictness. An invalid
/// pattern is still an error.
fn many(
    tree: &SemanticTree,
    locator: &Locator<AnyRole>,
    expected: &str,
    judge: impl Fn(&SemanticTree, &[&Node]) -> Outcome,
) -> Result<Evaluation, CheckError> {
    if let Err(
        error
        @ (icedwright_locator::Error::BadPattern { .. } | icedwright_locator::Error::Parse(_)),
    ) = resolve(tree, locator)
    {
        return Err(CheckError::Resolve(error));
    }
    let resolution = resolve_all(tree, locator);
    let nodes: Vec<&Node> = resolution
        .matches
        .iter()
        .filter_map(|id| tree.get(*id))
        .collect();
    let mut outcome = judge(tree, &nodes);
    if outcome.expected.is_empty() {
        outcome.expected = expected.to_owned();
    }
    Ok(Evaluation {
        outcome,
        matches: nodes.len(),
        nearest: None,
        resolved: (nodes.len() == 1)
            .then(|| nodes.first().map(|n| n.path.clone()))
            .flatten(),
        diagnosis: None,
        blocked: None,
    })
}
