//! Studio's keyboard shortcuts: one table that resolves a key press and lists every binding
//! for the shortcuts panel, so what the hints say and what the keys do cannot drift apart.
//! Keys reach studio only when no widget took them, so typing in a field never moves a step.

use iced::keyboard::{Key, Modifiers, key::Named};

use crate::studio::Mode;
use crate::viewer::{SnapshotTab, ViewerMessage};

/// What a shortcut does.
#[derive(Debug, Clone)]
pub enum Shortcut {
    /// A step viewer action, on the trace viewer or the headed view.
    Viewer(ViewerMessage),
    /// Copies the picked node's locator, or the selected step's.
    Copy,
    /// Saves the shown snapshot as a PNG.
    SaveFrame,
    /// Writes the step list as Markdown.
    ExportSteps,
    /// Asks for a trace to open.
    OpenTrace,
    /// A headed test control.
    Headed(Control),
    /// Shows or hides the shortcuts panel.
    ToggleShortcuts,
    /// Switches between light and dark.
    ToggleTheme,
    /// Shows a mode.
    Mode(Mode),
}

/// The headed controls, named as Playwright's inspector names them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Control {
    /// Resumes a paused test, or pauses a running one before its next step.
    ResumeOrPause,
    /// Runs the next step the test called, then pauses.
    StepOver,
    /// Pauses before the next step at any depth.
    StepInto,
    /// Runs to the end without pausing or slow motion.
    RunToEnd,
}

/// Where a binding works.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    /// Everywhere.
    Global,
    /// Wherever steps are shown: the trace viewer and the headed view.
    Steps,
    /// The headed view.
    Headed,
}

impl Scope {
    /// The heading the shortcuts panel lists the scope under.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Scope::Global => "Everywhere",
            Scope::Steps => "Trace and headed steps",
            Scope::Headed => "Headed tests",
        }
    }

    fn applies(self, mode: Mode) -> bool {
        match self {
            Scope::Global => true,
            Scope::Steps => matches!(mode, Mode::Trace | Mode::Headed),
            Scope::Headed => mode == Mode::Headed,
        }
    }
}

/// One line of the shortcuts panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Binding {
    /// Where it works.
    pub scope: Scope,
    /// The keys, as printed on the hint.
    pub keys: &'static str,
    /// What it does.
    pub action: &'static str,
}

/// Every binding, in the order the shortcuts panel lists them.
pub const BINDINGS: &[Binding] = &[
    Binding {
        scope: Scope::Global,
        keys: "?",
        action: "Show or hide shortcuts",
    },
    Binding {
        scope: Scope::Global,
        keys: "Ctrl+Shift+D",
        action: "Switch light and dark",
    },
    Binding {
        scope: Scope::Global,
        keys: "Ctrl+1 to Ctrl+6",
        action: "Go to a mode",
    },
    Binding {
        scope: Scope::Global,
        keys: "Ctrl+O",
        action: "Open a trace",
    },
    Binding {
        scope: Scope::Steps,
        keys: "Down or J",
        action: "Next step",
    },
    Binding {
        scope: Scope::Steps,
        keys: "Up or K",
        action: "Previous step",
    },
    Binding {
        scope: Scope::Steps,
        keys: "Home",
        action: "First step",
    },
    Binding {
        scope: Scope::Steps,
        keys: "End",
        action: "Last step",
    },
    Binding {
        scope: Scope::Steps,
        keys: "F",
        action: "Next failure",
    },
    Binding {
        scope: Scope::Steps,
        keys: "1 2 3 4",
        action: "Action, Before, After, Compare",
    },
    Binding {
        scope: Scope::Steps,
        keys: "P",
        action: "Pick a locator",
    },
    Binding {
        scope: Scope::Steps,
        keys: "Esc",
        action: "Stop picking",
    },
    Binding {
        scope: Scope::Steps,
        keys: "0",
        action: "Fit the snapshot",
    },
    Binding {
        scope: Scope::Steps,
        keys: "=",
        action: "Show the snapshot at actual size",
    },
    Binding {
        scope: Scope::Steps,
        keys: "D",
        action: "Show or hide the details",
    },
    Binding {
        scope: Scope::Steps,
        keys: "Ctrl+C",
        action: "Copy locator",
    },
    Binding {
        scope: Scope::Steps,
        keys: "Ctrl+S",
        action: "Save snapshot as PNG",
    },
    Binding {
        scope: Scope::Steps,
        keys: "Ctrl+E",
        action: "Export the step list",
    },
    Binding {
        scope: Scope::Headed,
        keys: "F8",
        action: "Resume or pause",
    },
    Binding {
        scope: Scope::Headed,
        keys: "F10",
        action: "Step over",
    },
    Binding {
        scope: Scope::Headed,
        keys: "F11",
        action: "Step into",
    },
    Binding {
        scope: Scope::Headed,
        keys: "Shift+F8",
        action: "Run to end",
    },
];

/// The keys printed on a binding's hint, by what it does.
#[must_use]
pub fn hint(action: &str) -> Option<&'static str> {
    BINDINGS
        .iter()
        .find(|binding| binding.action == action)
        .map(|binding| binding.keys)
}

/// The shortcut `key` with `modifiers` triggers in `mode`, if any.
#[must_use]
pub fn shortcut(mode: Mode, key: &Key, modifiers: Modifiers) -> Option<Shortcut> {
    let (scope, shortcut) = resolve(key, modifiers)?;
    scope.applies(mode).then_some(shortcut)
}

fn resolve(key: &Key, modifiers: Modifiers) -> Option<(Scope, Shortcut)> {
    let ctrl = modifiers.control() || modifiers.logo();
    let shift = modifiers.shift();
    let steps = |message| Some((Scope::Steps, Shortcut::Viewer(message)));
    let headed = |control| Some((Scope::Headed, Shortcut::Headed(control)));
    match key.as_ref() {
        Key::Named(Named::ArrowDown | Named::ArrowRight) if !ctrl => steps(ViewerMessage::Next),
        Key::Named(Named::ArrowUp | Named::ArrowLeft) if !ctrl => steps(ViewerMessage::Previous),
        Key::Named(Named::Home) => steps(ViewerMessage::First),
        Key::Named(Named::End) => steps(ViewerMessage::Last),
        Key::Named(Named::Escape) => steps(ViewerMessage::Escape),
        Key::Named(Named::F8) if shift => headed(Control::RunToEnd),
        Key::Named(Named::F8) => headed(Control::ResumeOrPause),
        Key::Named(Named::F10) => headed(Control::StepOver),
        Key::Named(Named::F11) => headed(Control::StepInto),
        Key::Character(c) => character(c, ctrl, shift),
        _ => None,
    }
}

fn character(c: &str, ctrl: bool, shift: bool) -> Option<(Scope, Shortcut)> {
    let steps = |message| Some((Scope::Steps, Shortcut::Viewer(message)));
    let lower = c.to_lowercase();
    if ctrl {
        return match lower.as_str() {
            "d" if shift => Some((Scope::Global, Shortcut::ToggleTheme)),
            "c" => Some((Scope::Steps, Shortcut::Copy)),
            "s" => Some((Scope::Steps, Shortcut::SaveFrame)),
            "e" => Some((Scope::Steps, Shortcut::ExportSteps)),
            "o" => Some((Scope::Global, Shortcut::OpenTrace)),
            digit => {
                let index = digit.parse::<usize>().ok()?.checked_sub(1)?;
                let mode = Mode::ALL.get(index)?;
                Some((Scope::Global, Shortcut::Mode(*mode)))
            }
        };
    }
    match lower.as_str() {
        "?" => Some((Scope::Global, Shortcut::ToggleShortcuts)),
        "j" => steps(ViewerMessage::Next),
        "k" => steps(ViewerMessage::Previous),
        "f" => steps(ViewerMessage::NextFailure),
        "p" => steps(ViewerMessage::TogglePicking),
        "d" => steps(ViewerMessage::ToggleDetails),
        "0" => steps(ViewerMessage::Zoom(None)),
        "=" | "+" => steps(ViewerMessage::Zoom(Some(1.0))),
        key => SnapshotTab::ALL
            .into_iter()
            .find(|tab| tab.key() == key)
            .and_then(|tab| steps(ViewerMessage::Snapshot(tab))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(mode: Mode, key: Key, modifiers: Modifiers) -> Option<Shortcut> {
        shortcut(mode, &key, modifiers)
    }

    fn char(c: &str) -> Key {
        Key::Character(c.into())
    }

    #[test]
    fn arrows_and_letters_move_between_steps() {
        let down = press(
            Mode::Trace,
            Key::Named(Named::ArrowDown),
            Modifiers::empty(),
        );
        assert!(matches!(down, Some(Shortcut::Viewer(ViewerMessage::Next))));
        let k = press(Mode::Headed, char("k"), Modifiers::empty());
        assert!(matches!(k, Some(Shortcut::Viewer(ViewerMessage::Previous))));
        let three = press(Mode::Trace, char("3"), Modifiers::empty());
        assert!(matches!(
            three,
            Some(Shortcut::Viewer(ViewerMessage::Snapshot(
                SnapshotTab::After
            )))
        ));
    }

    #[test]
    fn step_keys_do_nothing_where_there_are_no_steps() {
        assert!(press(Mode::Review, char("j"), Modifiers::empty()).is_none());
        assert!(press(Mode::Trace, Key::Named(Named::F10), Modifiers::empty()).is_none());
        assert!(matches!(
            press(Mode::Coverage, char("?"), Modifiers::SHIFT),
            Some(Shortcut::ToggleShortcuts)
        ));
    }

    #[test]
    fn headed_controls_follow_the_inspector() {
        let f8 = press(Mode::Headed, Key::Named(Named::F8), Modifiers::empty());
        assert!(matches!(f8, Some(Shortcut::Headed(Control::ResumeOrPause))));
        let run = press(Mode::Headed, Key::Named(Named::F8), Modifiers::SHIFT);
        assert!(matches!(run, Some(Shortcut::Headed(Control::RunToEnd))));
        let into = press(Mode::Headed, Key::Named(Named::F11), Modifiers::empty());
        assert!(matches!(into, Some(Shortcut::Headed(Control::StepInto))));
    }

    #[test]
    fn control_keys_copy_save_switch_modes_and_themes() {
        let copy = press(Mode::Trace, char("c"), Modifiers::CTRL);
        assert!(matches!(copy, Some(Shortcut::Copy)));
        let review = press(Mode::Trace, char("5"), Modifiers::CTRL);
        assert!(matches!(review, Some(Shortcut::Mode(Mode::Review))));
        assert!(press(Mode::Trace, char("9"), Modifiers::CTRL).is_none());
        let theme = press(
            Mode::Inspector,
            char("D"),
            Modifiers::CTRL | Modifiers::SHIFT,
        );
        assert!(matches!(theme, Some(Shortcut::ToggleTheme)));
    }

    #[test]
    fn every_listed_binding_has_a_hint_by_its_action() {
        for binding in BINDINGS {
            assert_eq!(hint(binding.action), Some(binding.keys));
        }
        assert_eq!(hint("Step over"), Some("F10"));
    }

    #[test]
    fn the_snapshot_zooms_and_the_details_fold_by_key() {
        let fit = press(Mode::Trace, char("0"), Modifiers::empty());
        assert!(matches!(
            fit,
            Some(Shortcut::Viewer(ViewerMessage::Zoom(None)))
        ));
        let actual = press(Mode::Headed, char("="), Modifiers::empty());
        assert!(matches!(
            actual,
            Some(Shortcut::Viewer(ViewerMessage::Zoom(Some(z)))) if z == 1.0
        ));
        let dock = press(Mode::Trace, char("d"), Modifiers::empty());
        assert!(matches!(
            dock,
            Some(Shortcut::Viewer(ViewerMessage::ToggleDetails))
        ));
        let open = press(Mode::Review, char("o"), Modifiers::CTRL);
        assert!(matches!(open, Some(Shortcut::OpenTrace)));
    }
}
