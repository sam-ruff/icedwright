//! One problem an audit found.

use core::fmt;

use icedwright_check::Rgba;
use icedwright_locator::{Locator, suggest};
use icedwright_semantics::{Node, NodePath, SemanticTree};
use icedwright_types::{Logical, Rect, ScaleFactor};

use crate::rule::{Level, Rule, RuleInfo};

/// A built-in rule, or a custom rule's description.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuleRef {
    /// A built-in rule.
    Builtin(Rule),
    /// A rule an app defines itself.
    Custom(&'static RuleInfo),
}

impl RuleRef {
    /// The rule's description.
    #[must_use]
    pub const fn info(self) -> &'static RuleInfo {
        match self {
            RuleRef::Builtin(rule) => rule.info(),
            RuleRef::Custom(info) => info,
        }
    }
}

impl From<Rule> for RuleRef {
    fn from(rule: Rule) -> Self {
        RuleRef::Builtin(rule)
    }
}

impl fmt::Display for RuleRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.info().id)
    }
}

/// What a rule measured.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum Measurement {
    /// A contrast ratio between two colours.
    Contrast {
        /// The ratio, from 1 to 21.
        ratio: f32,
        /// The ratio the rule asks for.
        required: f32,
        /// The text or control colour.
        foreground: Rgba,
        /// The background colour.
        background: Rgba,
        /// The scale the frame was rendered at.
        scale: ScaleFactor,
    },
    /// The share of a region the most frequent colour covers, when it is too little to be a
    /// background.
    Background {
        /// The share, from 0 to 1.
        share: f32,
        /// The most frequent colour.
        colour: Rgba,
        /// The scale the frame was rendered at.
        scale: ScaleFactor,
    },
    /// A size in logical pixels.
    Size {
        /// The width.
        width: f32,
        /// The height.
        height: f32,
    },
    /// Pixels that changed between two frames.
    ChangedPixels {
        /// How many.
        count: u32,
    },
}

impl fmt::Display for Measurement {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Measurement::Contrast {
                ratio,
                required,
                foreground,
                background,
                scale,
            } => write!(
                f,
                "{ratio:.2}:1 ({foreground} on {background}, needs {required}:1, at {}x)",
                scale.get()
            ),
            Measurement::Background {
                share,
                colour,
                scale,
            } => write!(
                f,
                "most frequent colour {colour} covers {:.0}% (at {}x)",
                share * 100.0,
                scale.get()
            ),
            Measurement::Size { width, height } => write!(f, "{width}x{height}"),
            Measurement::ChangedPixels { count } => write!(f, "{count} pixels changed"),
        }
    }
}

/// One problem, with the node it is about and a locator that finds it.
#[derive(Debug, Clone, PartialEq)]
pub struct Finding {
    /// The rule that found it.
    pub rule: RuleRef,
    /// How serious it is, from the rule.
    pub level: Level,
    /// The node.
    pub node: NodePath,
    /// A locator for the node, when one resolves to it alone.
    pub suggested: Option<Locator>,
    /// What is wrong and how to fix it.
    pub message: String,
    /// What was measured, for rules that measure.
    pub measured: Option<Measurement>,
    /// The node's bounds.
    pub bounds: Logical<Rect>,
}

impl Finding {
    /// A finding about `node`, with a suggested locator from the tree. An unnamed generic
    /// shares its ancestor's path, so it gets no suggestion.
    pub fn new(
        rule: impl Into<RuleRef>,
        tree: &SemanticTree,
        node: &Node,
        message: impl Into<String>,
    ) -> Finding {
        let rule = rule.into();
        Finding {
            rule,
            level: rule.info().level,
            node: node.path.clone(),
            suggested: suggest(tree, &node.path)
                .into_iter()
                .next()
                .filter(|_| !node.ignored)
                .map(|s| s.locator),
            message: message.into(),
            measured: None,
            bounds: Logical(node.bounds),
        }
    }

    /// Adds what was measured.
    #[must_use]
    pub fn measured(mut self, measurement: Measurement) -> Self {
        self.measured = Some(measurement);
        self
    }
}
