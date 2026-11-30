//! Gestures as Rust test code: role types, typed test ids where the app's id paths are known,
//! `chord!` for keys and `sel!` on request, formatted by `prettyplease` so it is always valid
//! Rust. Methods follow the role's capabilities, so a recording that would not work does not
//! compile.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use icedwright_locator::SuggestRule;
use icedwright_types::role::Capabilities;

use super::gesture::{Assertion, Gesture, Target, TargetNode};

/// Builder calls, or `sel!` selector literals.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CodeStyle {
    /// `ui.get_by_role(role::Button).name("Save")`.
    #[default]
    Builder,
    /// `ui.locate(&sel!("role=button[name=\"Save\"]"))`.
    Selectors,
}

/// Which driver the test drives.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Driver {
    /// The harness, in a `#[icedwright::test]`.
    #[default]
    Harness,
    /// A running app through `icedwright-remote`.
    Remote,
}

/// How to write the test.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EmitOptions {
    /// Builder calls or selectors.
    pub style: CodeStyle,
    /// Harness or remote.
    pub driver: Driver,
    /// The function that builds the harness; `common::harness` when unset.
    pub harness_helper: Option<String>,
    /// Test ids from a `#[derive(TestId)]` enum, by id string, with their Rust paths.
    pub test_ids: BTreeMap<String, String>,
    /// The test function's name.
    pub name: Option<String>,
}

/// Rust source for `gestures`, or the reason it could not be formatted.
pub fn emit(gestures: &[Gesture], options: &EmitOptions) -> Result<String, String> {
    let receiver = match options.driver {
        Driver::Harness => "ui",
        Driver::Remote => "app",
    };
    let mut body = String::new();
    let mut needs_units = false;
    let count = gestures.len();
    for (index, gesture) in gestures.iter().enumerate() {
        let last = index + 1 == count;
        body.push_str(&statement(
            gesture,
            receiver,
            options,
            last,
            &mut needs_units,
        ));
    }
    let tail_is_expect = matches!(gestures.last(), Some(Gesture::Expect { target, .. }) if target.node.as_ref().is_some_and(|n| n.suggestion.is_some()));
    if !tail_is_expect {
        body.push_str("Ok(())\n");
    }
    let name = options.name.as_deref().unwrap_or("recorded");
    let mut file = String::new();
    match options.driver {
        Driver::Harness => {
            file.push_str("use icedwright::prelude::*;\n");
            if needs_units {
                file.push_str("use icedwright::units::{Point, Vector};\n");
            }
            let helper = options
                .harness_helper
                .clone()
                .unwrap_or_else(|| "common::harness".to_owned());
            if options.harness_helper.is_none() {
                file.push_str("mod common;\n");
            }
            let _ = write!(
                file,
                "#[icedwright::test]\nfn {name}() -> icedwright::Result {{\nlet mut {receiver} = {helper}()?;\n{body}}}\n"
            );
        }
        Driver::Remote => {
            file.push_str("use icedwright_remote::prelude::*;\n");
            if needs_units {
                file.push_str("use icedwright_types::{Point, Vector};\n");
            }
            let helper = options
                .harness_helper
                .clone()
                .unwrap_or_else(|| "common::app".to_owned());
            if options.harness_helper.is_none() {
                file.push_str("mod common;\n");
            }
            let _ = write!(
                file,
                "#[test]\nfn {name}() -> icedwright_remote::Result {{\nlet mut {receiver} = {helper}()?;\n{body}}}\n"
            );
        }
    }
    let parsed: syn::File = syn::parse_str(&file).map_err(|e| format!("{e}: {file}"))?;
    Ok(restore_comments(&prettyplease::unparse(&parsed)))
}

/// The placeholder statement a comment is written as, since a syntax tree has no comments.
const TODO: &str = "__todo!(\"";

fn todo(text: &str) -> String {
    format!("{TODO}{}\");\n", text.replace('"', "'"))
}

/// Turns the placeholder statements back into `// TODO:` comments.
/// A blank line also goes before `mod` and the test's attribute, as rustfmt keeps them.
fn restore_comments(source: &str) -> String {
    let mut out = String::with_capacity(source.len());
    for line in source.lines() {
        let trimmed = line.trim_start();
        if (line.starts_with("mod ") || line.starts_with("#["))
            && !out.is_empty()
            && !out.ends_with("\n\n")
        {
            out.push('\n');
        }
        match trimmed
            .strip_prefix(TODO)
            .and_then(|rest| rest.strip_suffix("\");"))
        {
            Some(text) => {
                let indent = &line[..line.len() - trimmed.len()];
                let _ = writeln!(out, "{indent}// TODO: {text}");
            }
            None => {
                out.push_str(line);
                out.push('\n');
            }
        }
    }
    out
}

fn string(text: &str) -> String {
    format!("{text:?}")
}

/// The locator for `node` called on `receiver`, and whether its type already names the role.
fn locator(node: &TargetNode, receiver: &str, options: &EmitOptions) -> Option<(String, bool)> {
    let suggestion = node.suggestion.as_ref()?;
    let typed = matches!(
        suggestion.rule,
        SuggestRule::RoleName | SuggestRule::Scoped | SuggestRule::Structural
    );
    if options.style == CodeStyle::Selectors {
        let selector = string(&suggestion.locator.to_string());
        let call = if receiver.is_empty() {
            format!("sel!({selector})")
        } else {
            format!("{receiver}.locate(&sel!({selector}))")
        };
        return Some((call, typed));
    }
    if suggestion.rule == SuggestRule::TestId {
        let id = node
            .path
            .segments()
            .last()
            .and_then(|segment| match segment {
                icedwright_semantics::Segment::TestId { id, .. } => Some(id.clone()),
                icedwright_semantics::Segment::Role { .. } => None,
            });
        let typed_id = id.as_ref().and_then(|id| options.test_ids.get(id));
        let printed = suggestion.locator.to_rust_string(receiver);
        if let Some(path) = typed_id {
            let free = receiver.is_empty();
            let call = if free {
                format!("get_by_test_id({path})")
            } else {
                format!("{receiver}.get_by_test_id({path})")
            };
            return Some((call, false));
        }
        return Some((printed, false));
    }
    Some((suggestion.locator.to_rust_string(receiver), typed))
}

/// `locator` narrowed to the node's role when a method needs a capability the locator's type
/// does not show.
fn narrowed(
    node: &TargetNode,
    receiver: &str,
    options: &EmitOptions,
    needs: Capabilities,
) -> Option<String> {
    let (call, typed) = locator(node, receiver, options)?;
    if typed || needs.is_empty() {
        return Some(call);
    }
    Some(format!(
        "{call}.into_role::<role::{}>()",
        node.role.type_name()
    ))
}

fn notes(target: &Target) -> String {
    match &target.node {
        Some(TargetNode {
            suggestion: Some(s),
            ..
        }) if s.rule == SuggestRule::Structural => todo("give this widget a test id"),
        _ => String::new(),
    }
}

fn chord_macro(chord: &icedwright_types::input::Chord) -> String {
    format!("chord!({})", chord.to_string().replace('+', " + "))
}

fn point_click(target: &Target, receiver: &str, needs_units: &mut bool) -> String {
    *needs_units = true;
    format!(
        "{}{receiver}.mouse().click(Logical(Point::new({:?}, {:?})), MouseClick::new())?;\n",
        todo("no widget a locator can find was under the pointer; annotate it"),
        target.point.x,
        target.point.y
    )
}

fn statement(
    gesture: &Gesture,
    receiver: &str,
    options: &EmitOptions,
    last: bool,
    needs_units: &mut bool,
) -> String {
    let keyboard = format!("{receiver}.keyboard()");
    match gesture {
        Gesture::Click {
            target,
            button,
            modifiers,
            note,
        } => {
            let mut out = notes(target);
            if let Some(note) = note {
                out.push_str(&todo(note));
            }
            if !modifiers.is_empty() {
                out.push_str(&todo("modifiers were held during this click"));
            }
            let Some(node) = &target.node else {
                return out + &point_click(target, receiver, needs_units);
            };
            let checkable = node.role.capabilities().contains(Capabilities::CHECKABLE);
            let (method, needs) = match (button, checkable, node.checked) {
                (icedwright_protocol::WireButton::Right, _, _) => {
                    ("right_click", Capabilities::NONE)
                }
                (_, true, Some(true)) => ("uncheck", Capabilities::CHECKABLE),
                (_, true, _) => ("check", Capabilities::CHECKABLE),
                _ => ("click", Capabilities::NONE),
            };
            match narrowed(node, receiver, options, needs) {
                Some(call) => out + &format!("{call}.{method}()?;\n"),
                None => out + &point_click(target, receiver, needs_units),
            }
        }
        Gesture::Fill { target, text } => {
            let call = target
                .node
                .as_ref()
                .and_then(|node| narrowed(node, receiver, options, Capabilities::EDITABLE));
            match call {
                Some(call) => notes(target) + &format!("{call}.fill({})?;\n", string(text)),
                None => format!("{keyboard}.type_text({})?;\n", string(text)),
            }
        }
        Gesture::Type { text } => format!("{keyboard}.type_text({})?;\n", string(text)),
        Gesture::Press { chord } => format!("{keyboard}.press({})?;\n", chord_macro(chord)),
        Gesture::Drag { from, to } => {
            let from_call = from
                .node
                .as_ref()
                .and_then(|n| locator(n, receiver, options))
                .map(|(c, _)| c);
            let to_call = to
                .node
                .as_ref()
                .and_then(|n| locator(n, "", options))
                .map(|(c, _)| c);
            match (from_call, to_call) {
                (Some(from_call), Some(to_call)) => {
                    notes(from) + &notes(to) + &format!("{from_call}.drag_to({to_call})?;\n")
                }
                _ => todo(
                    "a drag between points no locator finds; record it again on annotated widgets",
                ),
            }
        }
        Gesture::Scroll { target, delta } => {
            *needs_units = true;
            let vector = format!("Logical(Vector::new({:?}, {:?}))", delta.0, delta.1);
            match target
                .node
                .as_ref()
                .and_then(|n| locator(n, receiver, options))
            {
                Some((call, _)) => format!("{call}.scroll({vector})?;\n"),
                None => format!(
                    "{receiver}.mouse().move_to(Logical(Point::new({:?}, {:?})), std::num::NonZeroU16::MIN)?;\n{receiver}.mouse().wheel({vector})?;\n",
                    target.point.x, target.point.y
                ),
            }
        }
        Gesture::ScrollIntoView { target } => {
            match target
                .node
                .as_ref()
                .and_then(|n| locator(n, receiver, options))
            {
                Some((call, _)) => format!("{call}.scroll_into_view()?;\n"),
                None => String::new(),
            }
        }
        Gesture::Expect { target, assertion } => {
            let needs = Capabilities::NONE;
            let Some(call) = target
                .node
                .as_ref()
                .and_then(|n| narrowed(n, receiver, options, needs))
            else {
                return todo("an expectation on a widget no locator finds");
            };
            let check = match assertion {
                Assertion::Visible => "to_be_visible()".to_owned(),
                Assertion::Text(text) => format!("to_have_text({})", string(text)),
            };
            let end = if last { "\n" } else { "?;\n" };
            notes(target) + &format!("expect({call}).{check}{end}")
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use icedwright_protocol::{WireButton, WireEvent, WireKey, WireModifiers};
    use icedwright_types::Point;
    use icedwright_types::input::{Chord, Keystroke, ModifierSet, NamedKey};

    use super::*;
    use crate::recorder::gesture::tests::{key, tree};
    use crate::recorder::gesture::{Recorder, target_at};
    use crate::services::Observed;

    fn session() -> Vec<Gesture> {
        let empty = tree("", false);
        let typed = tree("Buy milk", false);
        let mut recorder = Recorder::new();
        let mut push = |event: WireEvent, tree: &Arc<icedwright_semantics::SemanticTree>| {
            recorder.push(&Observed {
                generation: 0,
                event,
                tree: Arc::clone(tree),
            });
        };
        push(
            WireEvent::CursorMoved {
                position: Point::new(20.0, 20.0),
            },
            &empty,
        );
        push(
            WireEvent::ButtonPressed {
                button: WireButton::Left,
            },
            &empty,
        );
        push(
            WireEvent::ButtonReleased {
                button: WireButton::Left,
            },
            &empty,
        );
        for c in "Buy milk".chars() {
            let s = c.to_string();
            push(
                key(
                    Some(&s),
                    WireKey::Character(s.clone()),
                    WireModifiers::default(),
                ),
                &empty,
            );
        }
        push(
            key(
                Some("\r"),
                WireKey::Named(NamedKey::Enter),
                WireModifiers::default(),
            ),
            &typed,
        );
        push(
            WireEvent::CursorMoved {
                position: Point::new(20.0, 60.0),
            },
            &typed,
        );
        push(
            WireEvent::ButtonPressed {
                button: WireButton::Left,
            },
            &typed,
        );
        push(
            WireEvent::ButtonReleased {
                button: WireButton::Left,
            },
            &typed,
        );
        recorder.gestures()
    }

    #[test]
    fn a_session_becomes_a_harness_test_with_role_types() -> Result<(), String> {
        insta::assert_snapshot!(emit(&session(), &EmitOptions::default())?);
        Ok(())
    }

    #[test]
    fn selectors_are_written_as_sel_literals() -> Result<(), String> {
        let options = EmitOptions {
            style: CodeStyle::Selectors,
            ..EmitOptions::default()
        };
        insta::assert_snapshot!(emit(&session(), &options)?);
        Ok(())
    }

    #[test]
    fn remote_output_drives_the_app() -> Result<(), String> {
        let options = EmitOptions {
            driver: Driver::Remote,
            harness_helper: Some("todo_app".to_owned()),
            ..EmitOptions::default()
        };
        let code = emit(&session(), &options)?;
        assert!(
            code.contains("use icedwright_remote::prelude::*;"),
            "{code}"
        );
        assert!(code.contains("let mut app = todo_app()?;"), "{code}");
        assert!(
            code.contains("app.get_by_role(role::CheckBox).name(\"Buy milk\").check()?;"),
            "{code}"
        );
        Ok(())
    }

    fn id_tree() -> icedwright_semantics::SemanticTree {
        icedwright_semantics::TreeBuilder::window("Todo")
            .child(icedwright_types::role::TextBox, "", |t| {
                t.test_id("new-item").bounds(0.0, 0.0, 100.0, 20.0)
            })
            .build()
    }

    #[test]
    fn test_ids_are_typed_when_their_paths_are_known_and_untyped_queries_are_narrowed()
    -> Result<(), String> {
        let tree = id_tree();
        let target = target_at(&tree, Point::new(10.0, 10.0));
        let gestures = vec![Gesture::Fill {
            target,
            text: "Buy milk".to_owned(),
        }];
        let plain = emit(&gestures, &EmitOptions::default())?;
        assert!(
            plain.contains(
                "ui.get_by_test_id(\"new-item\").into_role::<role::TextBox>().fill(\"Buy milk\")?;"
            ),
            "{plain}"
        );
        let options = EmitOptions {
            test_ids: BTreeMap::from([("new-item".to_owned(), "todo::Ids::NewItem".to_owned())]),
            ..EmitOptions::default()
        };
        let typed = emit(&gestures, &options)?;
        assert!(
            typed.contains("ui.get_by_test_id(todo::Ids::NewItem).into_role::<role::TextBox>().fill(\"Buy milk\")?;"),
            "{typed}"
        );
        Ok(())
    }

    #[test]
    fn every_chord_is_a_chord_macro() -> Result<(), String> {
        let chords = [
            Chord::from(Keystroke::Named(NamedKey::Enter)),
            Chord::new(ModifierSet::CONTROL, Keystroke::Character('s')),
            Chord::new(
                ModifierSet::CONTROL.union(ModifierSet::SHIFT),
                Keystroke::Character('k'),
            ),
            Chord::new(ModifierSet::ALT, Keystroke::Named(NamedKey::ArrowLeft)),
        ];
        let gestures: Vec<Gesture> = chords
            .iter()
            .map(|chord| Gesture::Press { chord: *chord })
            .collect();
        let code = emit(&gestures, &EmitOptions::default())?;
        for expected in [
            "ui.keyboard().press(chord!(Enter))?;",
            "ui.keyboard().press(chord!(Control + S))?;",
            "ui.keyboard().press(chord!(Control + Shift + K))?;",
            "ui.keyboard().press(chord!(Alt + ArrowLeft))?;",
        ] {
            assert!(code.contains(expected), "{expected} in {code}");
        }
        Ok(())
    }

    #[test]
    fn a_structural_locator_and_a_bare_point_get_todo_comments() -> Result<(), String> {
        let tree = tree("", false);
        let gestures = vec![
            Gesture::Click {
                target: target_at(&tree, Point::new(320.0, 90.0)),
                button: WireButton::Left,
                modifiers: ModifierSet::NONE,
                note: None,
            },
            Gesture::Click {
                target: Target {
                    point: Point::new(1.0, 2.0),
                    node: None,
                },
                button: WireButton::Left,
                modifiers: ModifierSet::NONE,
                note: None,
            },
        ];
        let code = emit(&gestures, &EmitOptions::default())?;
        assert!(
            code.contains("// TODO: give this widget a test id"),
            "{code}"
        );
        assert!(
            code.contains("ui.get_by_role(role::Button).name(\"Delete\").nth(1).click()?;"),
            "{code}"
        );
        assert!(
            code.contains("use icedwright::units::{Point, Vector};"),
            "{code}"
        );
        assert!(
            code.contains("ui.mouse().click(Logical(Point::new(1.0, 2.0)), MouseClick::new())?;"),
            "{code}"
        );
        Ok(())
    }

    #[test]
    fn a_final_expectation_is_the_tail_of_the_test() -> Result<(), String> {
        let tree = tree("", false);
        let target = target_at(&tree, Point::new(20.0, 60.0));
        let gestures = vec![Gesture::Expect {
            target,
            assertion: Assertion::Visible,
        }];
        let code = emit(&gestures, &EmitOptions::default())?;
        assert!(
            code.contains(
                "    expect(ui.get_by_role(role::CheckBox).name(\"Buy milk\")).to_be_visible()\n}"
            ),
            "{code}"
        );
        assert!(!code.contains("Ok(())"), "{code}");
        Ok(())
    }

    #[test]
    fn typing_into_something_that_is_not_editable_is_keyboard_input() -> Result<(), String> {
        let tree = tree("", false);
        let gestures = vec![
            Gesture::Click {
                target: target_at(&tree, Point::new(230.0, 20.0)),
                button: WireButton::Left,
                modifiers: ModifierSet::NONE,
                note: None,
            },
            Gesture::Type {
                text: "x".to_owned(),
            },
        ];
        let code = emit(&gestures, &EmitOptions::default())?;
        assert!(code.contains("ui.keyboard().type_text(\"x\")?;"), "{code}");
        assert!(!code.contains(".fill("), "{code}");
        Ok(())
    }
}
