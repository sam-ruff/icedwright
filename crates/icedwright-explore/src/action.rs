//! [`Action`]: a choice resolved against one tree, with its target as a selector string so a
//! saved case reads like a test and replays without reinterpreting its choices.

use std::fmt;

use icedwright::{Chord, Locator, Role};
use serde::{Deserialize, Serialize};

/// The node an action is aimed at: its selector, printed with `Locator`'s `Display`, and the
/// role that picks the typed handle the action goes through.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Target {
    /// The selector string, read back with `FromStr`.
    pub selector: String,
    /// The node's role.
    pub role: Role,
}

impl Target {
    /// A target for a locator and the role of the node it found.
    #[must_use]
    pub fn new(locator: &Locator, role: Role) -> Self {
        Self {
            selector: locator.to_string(),
            role,
        }
    }

    /// The selector as a locator.
    pub fn locator(&self) -> Result<Locator, icedwright_locator::Error> {
        self.selector.parse()
    }
}

impl fmt::Display for Target {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.selector)
    }
}

/// How far an `Advance` moves the clock.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Advance {
    /// To the next frame.
    Frame,
    /// By this many milliseconds.
    Millis(u64),
}

/// One concrete step, performed through the same typed handle a test would use.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
#[non_exhaustive]
pub enum Action {
    /// `click()`.
    Click {
        /// The node.
        target: Target,
    },
    /// `check()`.
    Check {
        /// The node.
        target: Target,
    },
    /// `uncheck()`.
    Uncheck {
        /// The node.
        target: Target,
    },
    /// `fill(text)`.
    Fill {
        /// The node.
        target: Target,
        /// The text.
        text: String,
    },
    /// `select_option(OptionMatch::index(option))`.
    Choose {
        /// The node.
        target: Target,
        /// The option's position, from 0.
        option: usize,
    },
    /// `set_value(value)`.
    SetValue {
        /// The node.
        target: Target,
        /// The value.
        value: f64,
    },
    /// `expand()`.
    Expand {
        /// The node.
        target: Target,
    },
    /// `collapse()`.
    Collapse {
        /// The node.
        target: Target,
    },
    /// `scroll` by a vertical delta in logical pixels.
    Scroll {
        /// The node.
        target: Target,
        /// The delta.
        delta: f32,
    },
    /// `keyboard().press(chord)`, to the focused widget.
    Press {
        /// The chord.
        chord: Chord,
    },
    /// Virtual time moves on.
    Advance {
        /// How far.
        by: Advance,
    },
    /// A held task is released.
    Release {
        /// The task's name, or `unnamed task <id>`.
        task: String,
    },
}

impl Action {
    /// The node it is aimed at, if any.
    #[must_use]
    pub fn target(&self) -> Option<&Target> {
        match self {
            Action::Click { target }
            | Action::Check { target }
            | Action::Uncheck { target }
            | Action::Fill { target, .. }
            | Action::Choose { target, .. }
            | Action::SetValue { target, .. }
            | Action::Expand { target }
            | Action::Collapse { target }
            | Action::Scroll { target, .. } => Some(target),
            Action::Press { .. } | Action::Advance { .. } | Action::Release { .. } => None,
        }
    }
}

impl fmt::Display for Action {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Action::Click { target } => write!(f, "click {target}"),
            Action::Check { target } => write!(f, "check {target}"),
            Action::Uncheck { target } => write!(f, "uncheck {target}"),
            Action::Fill { target, text } => write!(f, "fill {target} with {text:?}"),
            Action::Choose { target, option } => write!(f, "choose option {option} of {target}"),
            Action::SetValue { target, value } => write!(f, "set {target} to {value}"),
            Action::Expand { target } => write!(f, "expand {target}"),
            Action::Collapse { target } => write!(f, "collapse {target}"),
            Action::Scroll { target, delta } => write!(f, "scroll {target} by {delta}"),
            Action::Press { chord } => write!(f, "press {chord}"),
            Action::Advance { by: Advance::Frame } => f.write_str("advance one frame"),
            Action::Advance {
                by: Advance::Millis(ms),
            } => write!(f, "advance {ms}ms"),
            Action::Release { task } => write!(f, "release {task}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use icedwright::Scope;
    use icedwright_locator::get_by_role;
    use icedwright_types::role;

    use super::*;

    #[test]
    fn actions_print_like_steps_of_a_test() {
        let target = Target::new(
            &get_by_role(role::Button).name("New note").any_role(),
            Role::Button,
        );
        let click = Action::Click {
            target: target.clone(),
        };
        assert_eq!(click.to_string(), "click role=button[name=\"New note\"]");
        let fill = Action::Fill {
            target,
            text: "a".to_owned(),
        };
        assert_eq!(
            fill.to_string(),
            "fill role=button[name=\"New note\"] with \"a\""
        );
        let advance = Action::Advance {
            by: Advance::Millis(500),
        };
        assert_eq!(advance.to_string(), "advance 500ms");
    }

    #[test]
    fn actions_round_trip_through_json() {
        let action = Action::Scroll {
            target: Target {
                selector: "role=scrollview".to_owned(),
                role: Role::ScrollView,
            },
            delta: 40.0,
        };
        let json = serde_json::to_string(&action).unwrap();
        assert_eq!(
            json,
            r#"{"action":"scroll","target":{"selector":"role=scrollview","role":"scrollview"},"delta":40.0}"#
        );
        assert_eq!(serde_json::from_str::<Action>(&json).unwrap(), action);
    }

    #[test]
    fn a_target_reads_its_selector_back() {
        let locator = get_by_role(role::CheckBox).name("Done").any_role();
        let target = Target::new(&locator, Role::CheckBox);
        assert_eq!(target.locator().unwrap(), locator);
    }
}
