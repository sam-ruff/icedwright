//! The selector syntax: `role=button[name="Delete"] >> nth=0`.
//!
//! [`parse`] reads a selector into a [`SelectorAst`], plain data that the `sel!` macro can
//! also emit as constructor calls at compile time, and its `Display` is the canonical
//! printer. `Locator`'s `FromStr` and `Display` go through both, so a string, a parsed
//! locator and a macro-built one always agree.

use std::fmt::{self, Write as _};

use icedwright_semantics::yaml::STATE_NAMES;
use icedwright_types::{Role, StateName, StateValue};

mod parse;

pub use parse::{ParseError, parse};

/// A parsed selector: its steps in order.
#[derive(Debug, Clone, PartialEq)]
pub struct SelectorAst {
    /// The steps.
    pub steps: Vec<AstStep>,
}

/// One step.
#[derive(Debug, Clone, PartialEq)]
pub enum AstStep {
    /// A scope step: search descendants of the current matches.
    Scope {
        /// What it matches.
        engine: AstEngine,
        /// Constraints in brackets.
        attributes: Vec<AstAttribute>,
    },
    /// `has-text=` or, negated, `has-not-text=`.
    HasText {
        /// Whether it is `has-not-text`.
        negate: bool,
        /// The text.
        text: AstText,
    },
    /// `has=(..)` or, negated, `has-not=(..)`.
    Has {
        /// Whether it is `has-not`.
        negate: bool,
        /// The inner selector, scoped to each match.
        inner: SelectorAst,
    },
    /// `and=(..)`.
    And(SelectorAst),
    /// `or=(..)`.
    Or(SelectorAst),
    /// `right-of=(..)` and the other layout relations.
    Layout {
        /// Which relation.
        relation: AstRelation,
        /// The anchor.
        anchor: SelectorAst,
        /// For `near`, the distance in logical pixels when not the default.
        distance: Option<f32>,
    },
    /// `visible=true` or `visible=false`.
    Visible(bool),
    /// `as-role=..`, with constraints on the narrowed node in brackets.
    AsRole {
        /// The role narrowed to.
        role: Role,
        /// Constraints checked on the narrowed node.
        attributes: Vec<AstAttribute>,
    },
    /// `first`.
    First,
    /// `last`.
    Last,
    /// `nth=n`.
    Nth(usize),
}

/// What a scope step matches.
#[derive(Debug, Clone, PartialEq)]
pub enum AstEngine {
    /// `page`: the window root of each current match, so the whole window at the start.
    Page,
    /// `role=..`.
    Role(Role),
    /// `text=..`.
    Text(AstText),
    /// `label=..`.
    Label(AstText),
    /// `placeholder=..`.
    Placeholder(AstText),
    /// `tooltip=..`.
    Tooltip(AstText),
    /// `test-id=".."`.
    TestId(String),
    /// `id=".."`, a custom widget id.
    WidgetId(String),
    /// `type=".."`, a node kind.
    Type(String),
}

/// A constraint in brackets.
#[derive(Debug, Clone, PartialEq)]
pub enum AstAttribute {
    /// `[name=..]`.
    Name(AstText),
    /// `[description=..]`.
    Description(AstText),
    /// `[level=n]`.
    Level(u16),
    /// `[include-hidden]` or `[include-hidden=false]`.
    IncludeHidden(bool),
    /// A state: `[disabled]`, `[checked=mixed]`.
    State(StateName, StateValue),
}

/// A layout relation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AstRelation {
    /// `right-of`.
    RightOf,
    /// `left-of`.
    LeftOf,
    /// `above`.
    Above,
    /// `below`.
    Below,
    /// `near`.
    Near,
}

impl AstRelation {
    /// The name in a selector.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            AstRelation::RightOf => "right-of",
            AstRelation::LeftOf => "left-of",
            AstRelation::Above => "above",
            AstRelation::Below => "below",
            AstRelation::Near => "near",
        }
    }
}

/// How a text value compares.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AstTextKind {
    /// The whole text.
    Whole,
    /// A substring, flag `c`.
    Contains,
    /// A regular expression in slashes.
    Regex,
}

/// A text value with its flags.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct AstText {
    /// How it compares.
    pub kind: AstTextKind,
    /// The literal, or the regex source.
    pub text: String,
    /// Flag `i`.
    pub ignore_case: bool,
    /// Flag `w`.
    pub preserve_whitespace: bool,
    /// Regex flag `m`.
    pub multi_line: bool,
    /// Regex flag `s`.
    pub dot_all: bool,
    /// Regex flag `x`.
    pub verbose: bool,
}

impl SelectorAst {
    /// The role of the result: that of the last `role=` scope step, or of an `as-role=` after
    /// it, and `window` for `page`. `None` when the last scope step matches by something other
    /// than role.
    #[must_use]
    pub fn result_role(&self) -> Option<Role> {
        let mut role = None;
        for step in &self.steps {
            match step {
                AstStep::Scope {
                    engine: AstEngine::Role(r),
                    ..
                } => role = Some(*r),
                AstStep::Scope {
                    engine: AstEngine::Page,
                    ..
                } => role = Some(Role::Window),
                AstStep::Scope { .. } => role = None,
                AstStep::AsRole { role: r, .. } => role = Some(*r),
                _ => {}
            }
        }
        role
    }

    /// Every regex in the selector, for checking at compile time.
    #[must_use]
    pub fn regexes(&self) -> Vec<&AstText> {
        let mut out = Vec::new();
        for step in &self.steps {
            match step {
                AstStep::Scope { engine, attributes } => {
                    if let AstEngine::Text(t)
                    | AstEngine::Label(t)
                    | AstEngine::Placeholder(t)
                    | AstEngine::Tooltip(t) = engine
                    {
                        out.push(t);
                    }
                    for attribute in attributes {
                        if let AstAttribute::Name(t) | AstAttribute::Description(t) = attribute {
                            out.push(t);
                        }
                    }
                }
                AstStep::AsRole { attributes, .. } => {
                    for attribute in attributes {
                        if let AstAttribute::Name(t) | AstAttribute::Description(t) = attribute {
                            out.push(t);
                        }
                    }
                }
                AstStep::HasText { text, .. } => out.push(text),
                AstStep::Has { inner: s, .. }
                | AstStep::And(s)
                | AstStep::Or(s)
                | AstStep::Layout { anchor: s, .. } => out.extend(s.regexes()),
                _ => {}
            }
        }
        out.retain(|t| t.kind == AstTextKind::Regex);
        out
    }
}

pub(crate) fn write_string(f: &mut impl fmt::Write, text: &str) -> fmt::Result {
    f.write_char('"')?;
    for c in text.chars() {
        match c {
            '"' => f.write_str("\\\"")?,
            '\\' => f.write_str("\\\\")?,
            '\n' => f.write_str("\\n")?,
            '\t' => f.write_str("\\t")?,
            c if c.is_control() => write!(f, "\\u{{{:x}}}", u32::from(c))?,
            c => f.write_char(c)?,
        }
    }
    f.write_char('"')
}

impl fmt::Display for AstText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.kind == AstTextKind::Regex {
            f.write_char('/')?;
            for c in self.text.chars() {
                if c == '/' {
                    f.write_str("\\/")?;
                } else {
                    f.write_char(c)?;
                }
            }
            f.write_char('/')?;
            for (on, flag) in [
                (self.ignore_case, 'i'),
                (self.multi_line, 'm'),
                (self.dot_all, 's'),
                (self.verbose, 'x'),
                (self.preserve_whitespace, 'w'),
            ] {
                if on {
                    f.write_char(flag)?;
                }
            }
            return Ok(());
        }
        write_string(f, &self.text)?;
        for (on, flag) in [
            (self.kind == AstTextKind::Contains, 'c'),
            (self.ignore_case, 'i'),
            (self.preserve_whitespace, 'w'),
        ] {
            if on {
                f.write_char(flag)?;
            }
        }
        Ok(())
    }
}

fn attribute_rank(attribute: &AstAttribute) -> usize {
    match attribute {
        AstAttribute::Name(_) => 0,
        AstAttribute::Description(_) => 1,
        AstAttribute::State(state, _) => {
            2 + STATE_NAMES
                .iter()
                .position(|(s, _)| s == state)
                .unwrap_or(STATE_NAMES.len())
        }
        AstAttribute::Level(_) => 3 + STATE_NAMES.len(),
        AstAttribute::IncludeHidden(_) => 4 + STATE_NAMES.len(),
    }
}

impl fmt::Display for AstAttribute {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AstAttribute::Name(text) => write!(f, "[name={text}]"),
            AstAttribute::Description(text) => write!(f, "[description={text}]"),
            AstAttribute::Level(level) => write!(f, "[level={level}]"),
            AstAttribute::IncludeHidden(true) => f.write_str("[include-hidden]"),
            AstAttribute::IncludeHidden(false) => f.write_str("[include-hidden=false]"),
            AstAttribute::State(state, StateValue::Bool(true)) => write!(f, "[{state}]"),
            AstAttribute::State(state, value) => write!(f, "[{state}={value}]"),
        }
    }
}

fn write_attributes(f: &mut fmt::Formatter<'_>, attributes: &[AstAttribute]) -> fmt::Result {
    let mut sorted: Vec<&AstAttribute> = attributes.iter().collect();
    sorted.sort_by_key(|a| attribute_rank(a));
    for attribute in sorted {
        fmt::Display::fmt(attribute, f)?;
    }
    Ok(())
}

impl fmt::Display for AstStep {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AstStep::Scope { engine, attributes } => {
                match engine {
                    AstEngine::Page => f.write_str("page")?,
                    AstEngine::Role(role) => write!(f, "role={role}")?,
                    AstEngine::Text(t) => write!(f, "text={t}")?,
                    AstEngine::Label(t) => write!(f, "label={t}")?,
                    AstEngine::Placeholder(t) => write!(f, "placeholder={t}")?,
                    AstEngine::Tooltip(t) => write!(f, "tooltip={t}")?,
                    AstEngine::TestId(id) => {
                        f.write_str("test-id=")?;
                        write_string(f, id)?;
                    }
                    AstEngine::WidgetId(id) => {
                        f.write_str("id=")?;
                        write_string(f, id)?;
                    }
                    AstEngine::Type(kind) => {
                        f.write_str("type=")?;
                        write_string(f, kind)?;
                    }
                }
                write_attributes(f, attributes)
            }
            AstStep::HasText {
                negate: false,
                text,
            } => write!(f, "has-text={text}"),
            AstStep::HasText { negate: true, text } => write!(f, "has-not-text={text}"),
            AstStep::Has {
                negate: false,
                inner,
            } => write!(f, "has=({inner})"),
            AstStep::Has {
                negate: true,
                inner,
            } => write!(f, "has-not=({inner})"),
            AstStep::And(inner) => write!(f, "and=({inner})"),
            AstStep::Or(inner) => write!(f, "or=({inner})"),
            AstStep::Layout {
                relation,
                anchor,
                distance,
            } => {
                write!(f, "{}=({anchor})", relation.name())?;
                if let Some(distance) = distance {
                    write!(f, ",{distance}")?;
                }
                Ok(())
            }
            AstStep::Visible(on) => write!(f, "visible={on}"),
            AstStep::AsRole { role, attributes } => {
                write!(f, "as-role={role}")?;
                write_attributes(f, attributes)
            }
            AstStep::First => f.write_str("first"),
            AstStep::Last => f.write_str("last"),
            AstStep::Nth(n) => write!(f, "nth={n}"),
        }
    }
}

impl fmt::Display for SelectorAst {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (i, step) in self.steps.iter().enumerate() {
            if i > 0 {
                f.write_str(" >> ")?;
            }
            step.fmt(f)?;
        }
        Ok(())
    }
}
