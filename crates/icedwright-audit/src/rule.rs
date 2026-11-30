//! The built-in rules as data: ids, summaries, WCAG 2.2 criteria, levels and what each needs.

use core::fmt;
use std::str::FromStr;

use crate::error::AuditError;

/// A built-in audit rule. Allowing a rule that does not exist does not compile.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[non_exhaustive]
pub enum Rule {
    /// An interactive node with an empty accessible name.
    UnlabelledControl,
    /// A node with no interactive role that sets a pointer cursor on hover.
    UnannotatedControl,
    /// An editable node whose only name is its placeholder.
    PlaceholderOnlyLabel,
    /// Text below 4.5:1, or 3:1 when large.
    TextContrast,
    /// A control's boundary or fill below 3:1 against its surroundings.
    ControlContrast,
    /// Text over a background that is not one colour.
    ContrastIndeterminate,
    /// An interactive node the focus chain never reaches.
    KeyboardReachable,
    /// Pressing Tab does not move focus.
    TabMovesFocus,
    /// The focus chain runs against reading order among siblings.
    FocusOrder,
    /// Focusing a node changes no pixels in or around it.
    FocusVisible,
    /// The focused node is entirely covered by another layer.
    FocusNotObscured,
    /// An interactive node under 24 by 24 logical pixels that fails the spacing exception.
    TargetSize,
    /// Two interactive nodes with the same role and name in one scope.
    DuplicateName,
}

/// How serious a finding is. Only errors fail an audit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Level {
    /// Worth a look; does not fail the audit.
    Warning,
    /// Fails the audit unless allowed.
    Error,
}

impl fmt::Display for Level {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Level::Warning => "warning",
            Level::Error => "error",
        })
    }
}

/// What a rule reads beyond the semantic tree, which the harness records before an audit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[non_exhaustive]
pub enum Needs {
    /// The semantic tree alone.
    Tree,
    /// The rendered frame of each window.
    Frame,
    /// The focus chain, from walking `focus_next` once round.
    FocusWalk,
    /// The focus before and after one Tab press, with the focus walk.
    TabPress,
    /// Frames before and after focusing each chain entry.
    FocusFrames,
    /// The mouse interaction over each roleless leaf container.
    PointerReadings,
    /// The cursor each layer was handed with the pointer over the focused node, which shows
    /// whether an overlay covers it.
    LayerReadings,
}

impl fmt::Display for Needs {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Needs::Tree => "the semantic tree",
            Needs::Frame => "a rendered frame",
            Needs::FocusWalk => "a focus walk",
            Needs::TabPress => "a Tab press and a focus walk",
            Needs::FocusFrames => "frames before and after focusing",
            Needs::PointerReadings => "pointer readings, from probe_pointer",
            Needs::LayerReadings => "layer readings over the focused node",
        })
    }
}

/// A rule's description, which the docs and the CLI print.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RuleInfo {
    /// The id in rule lists and files, such as `target-size`.
    pub id: &'static str,
    /// What it checks, in one sentence.
    pub summary: &'static str,
    /// The WCAG 2.2 success criteria it maps to, such as `2.5.8`.
    pub criteria: &'static [&'static str],
    /// How serious its findings are.
    pub level: Level,
    /// What it reads beyond the tree.
    pub needs: Needs,
}

impl Rule {
    /// Every built-in rule, in the order reports list them.
    pub const ALL: &'static [Rule] = &[
        Rule::UnlabelledControl,
        Rule::UnannotatedControl,
        Rule::PlaceholderOnlyLabel,
        Rule::TextContrast,
        Rule::ControlContrast,
        Rule::ContrastIndeterminate,
        Rule::KeyboardReachable,
        Rule::TabMovesFocus,
        Rule::FocusOrder,
        Rule::FocusVisible,
        Rule::FocusNotObscured,
        Rule::TargetSize,
        Rule::DuplicateName,
    ];

    /// The rule's description.
    #[must_use]
    pub const fn info(self) -> &'static RuleInfo {
        match self {
            Rule::UnlabelledControl => &RuleInfo {
                id: "unlabelled-control",
                summary: "an interactive node with an empty accessible name, such as an icon-only button",
                criteria: &["4.1.2"],
                level: Level::Error,
                needs: Needs::Tree,
            },
            Rule::UnannotatedControl => &RuleInfo {
                id: "unannotated-control",
                summary: "a node with no interactive role that sets a pointer cursor on hover, which is how a plain iced button looks to the audit",
                criteria: &["4.1.2"],
                level: Level::Warning,
                needs: Needs::PointerReadings,
            },
            Rule::PlaceholderOnlyLabel => &RuleInfo {
                id: "placeholder-only-label",
                summary: "an editable node whose only name comes from its placeholder",
                criteria: &["3.3.2"],
                level: Level::Warning,
                needs: Needs::Tree,
            },
            Rule::TextContrast => &RuleInfo {
                id: "text-contrast",
                summary: "text below 4.5:1, or 3:1 for large text (24px)",
                criteria: &["1.4.3"],
                level: Level::Error,
                needs: Needs::Frame,
            },
            Rule::ControlContrast => &RuleInfo {
                id: "control-contrast",
                summary: "a control's boundary or fill against its surroundings below 3:1",
                criteria: &["1.4.11"],
                level: Level::Warning,
                needs: Needs::Frame,
            },
            Rule::ContrastIndeterminate => &RuleInfo {
                id: "contrast-indeterminate",
                summary: "text over a background the audit cannot resolve to one colour, such as an image or gradient",
                criteria: &["1.4.3"],
                level: Level::Warning,
                needs: Needs::Frame,
            },
            Rule::KeyboardReachable => &RuleInfo {
                id: "keyboard-reachable",
                summary: "an interactive node with no entry in the focus chain",
                criteria: &["2.1.1"],
                level: Level::Error,
                needs: Needs::FocusWalk,
            },
            Rule::TabMovesFocus => &RuleInfo {
                id: "tab-moves-focus",
                summary: "pressing Tab does not move focus while the chain has entries",
                criteria: &["2.1.1"],
                level: Level::Error,
                needs: Needs::TabPress,
            },
            Rule::FocusOrder => &RuleInfo {
                id: "focus-order",
                summary: "the focus chain runs against reading order among siblings of one container",
                criteria: &["2.4.3"],
                level: Level::Warning,
                needs: Needs::FocusWalk,
            },
            Rule::FocusVisible => &RuleInfo {
                id: "focus-visible",
                summary: "focusing a node changes no pixels in or around it",
                criteria: &["2.4.7"],
                level: Level::Error,
                needs: Needs::FocusFrames,
            },
            Rule::FocusNotObscured => &RuleInfo {
                id: "focus-not-obscured",
                summary: "the focused node is entirely covered by another layer",
                criteria: &["2.4.11"],
                level: Level::Error,
                needs: Needs::LayerReadings,
            },
            Rule::TargetSize => &RuleInfo {
                id: "target-size",
                summary: "an interactive node under 24 by 24 logical pixels that fails the spacing exception",
                criteria: &["2.5.8"],
                level: Level::Error,
                needs: Needs::Tree,
            },
            Rule::DuplicateName => &RuleInfo {
                id: "duplicate-name",
                summary: "two interactive nodes with the same role and name in one scope",
                criteria: &["2.4.6"],
                level: Level::Error,
                needs: Needs::Tree,
            },
        }
    }
}

/// The rule's id, such as `target-size`.
impl fmt::Display for Rule {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.info().id)
    }
}

/// Reads a rule id, for ids that arrive at run time from the CLI or a configuration file.
impl FromStr for Rule {
    type Err = AuditError;

    fn from_str(id: &str) -> Result<Self, AuditError> {
        if let Some(rule) = Rule::ALL.iter().find(|rule| rule.info().id == id) {
            return Ok(*rule);
        }
        let closest = Rule::ALL
            .iter()
            .map(|rule| (strsim::levenshtein(id, rule.info().id), rule.info().id))
            .min()
            .filter(|(distance, _)| *distance <= 4)
            .map(|(_, id)| id);
        Err(AuditError::UnknownRule {
            id: id.to_owned(),
            closest,
        })
    }
}
