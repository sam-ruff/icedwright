use std::num::NonZeroU16;

use iced_core::keyboard::key::{Code, Named, Physical};
use iced_core::keyboard::{self, Key, Location, Modifiers};
use iced_core::mouse::{self, Button, ScrollDelta};
use iced_core::{Event, SmolStr, input_method};
use icedwright_types::input::{Chord, KeyCode, ModifierSet};
use icedwright_types::{Logical, Point, Vector};
use proptest::prelude::*;

use super::seeded;
use crate::input::{
    ClickCount, ControlText, GESTURE_END, Gesture, KeyboardLayout, Level, gesture_events,
};

fn chord(text: &str) -> Chord {
    text.parse().unwrap()
}

fn modifiers_changed(m: Modifiers) -> Event {
    Event::Keyboard(keyboard::Event::ModifiersChanged(m))
}

fn modifier_down(named: Named, code: Code, held: Modifiers) -> Event {
    Event::Keyboard(keyboard::Event::KeyPressed {
        key: Key::Named(named),
        modified_key: Key::Named(named),
        physical_key: Physical::Code(code),
        location: Location::Left,
        modifiers: held,
        text: None,
        repeat: false,
    })
}

fn modifier_up(named: Named, code: Code, held: Modifiers) -> Event {
    Event::Keyboard(keyboard::Event::KeyReleased {
        key: Key::Named(named),
        modified_key: Key::Named(named),
        physical_key: Physical::Code(code),
        location: Location::Left,
        modifiers: held,
    })
}

fn ch(c: &str) -> Key {
    Key::Character(SmolStr::new(c))
}

#[test]
fn control_shift_k_produces_the_documented_events() {
    let both = Modifiers::CTRL | Modifiers::SHIFT;
    let events = gesture_events(
        &Gesture::Chord(chord("Ctrl+Shift+K")),
        None,
        ModifierSet::NONE,
        &KeyboardLayout::uk(),
    );
    let expected = vec![vec![
        modifiers_changed(Modifiers::CTRL),
        modifier_down(Named::Control, Code::ControlLeft, Modifiers::CTRL),
        modifiers_changed(both),
        modifier_down(Named::Shift, Code::ShiftLeft, both),
        Event::Keyboard(keyboard::Event::KeyPressed {
            key: ch("k"),
            modified_key: ch("K"),
            physical_key: Physical::Code(Code::KeyK),
            location: Location::Standard,
            modifiers: both,
            text: None,
            repeat: false,
        }),
        Event::Keyboard(keyboard::Event::KeyReleased {
            key: ch("k"),
            modified_key: ch("K"),
            physical_key: Physical::Code(Code::KeyK),
            location: Location::Standard,
            modifiers: both,
        }),
        modifier_up(Named::Shift, Code::ShiftLeft, both),
        modifiers_changed(Modifiers::CTRL),
        modifier_up(Named::Control, Code::ControlLeft, Modifiers::CTRL),
        modifiers_changed(Modifiers::empty()),
    ]];
    assert_eq!(events, expected);
}

#[test]
fn x11_control_text_is_the_ascii_control_character() {
    let layout = KeyboardLayout::uk().control_text(ControlText::Ascii);
    let events = gesture_events(
        &Gesture::Chord(chord("Ctrl+C")),
        None,
        ModifierSet::NONE,
        &layout,
    );
    let text = events[0].iter().find_map(|e| match e {
        Event::Keyboard(keyboard::Event::KeyPressed {
            physical_key: Physical::Code(Code::KeyC),
            text,
            ..
        }) => Some(text.clone()),
        _ => None,
    });
    assert_eq!(text, Some(Some(SmolStr::new("\u{3}"))));
}

#[test]
fn held_modifiers_wrap_a_click() {
    let gesture = Gesture::Click {
        at: Logical(Point::new(10.0, 20.0)),
        button: Button::Left,
        count: ClickCount::Single,
        modifiers: ModifierSet::SHIFT,
    };
    let batches = gesture_events(
        &gesture,
        Some(Logical(Point::new(0.0, 0.0))),
        ModifierSet::NONE,
        &KeyboardLayout::uk(),
    );
    assert_eq!(batches.len(), 3);
    assert_eq!(
        batches[0],
        vec![Event::Mouse(mouse::Event::CursorMoved {
            position: iced_core::Point::new(10.0, 20.0)
        })]
    );
    assert_eq!(
        batches[1],
        vec![
            modifiers_changed(Modifiers::SHIFT),
            modifier_down(Named::Shift, Code::ShiftLeft, Modifiers::SHIFT),
            Event::Mouse(mouse::Event::ButtonPressed(Button::Left)),
        ]
    );
    assert_eq!(
        batches[2],
        vec![
            Event::Mouse(mouse::Event::ButtonReleased(Button::Left)),
            modifier_up(Named::Shift, Code::ShiftLeft, Modifiers::SHIFT),
            modifiers_changed(Modifiers::empty()),
        ]
    );
}

#[test]
fn a_click_adds_to_the_held_modifiers_and_leaves_them_held() {
    let gesture = Gesture::Click {
        at: Logical(Point::new(0.0, 0.0)),
        button: Button::Left,
        count: ClickCount::Single,
        modifiers: ModifierSet::CONTROL.union(ModifierSet::SHIFT),
    };
    let both = Modifiers::CTRL | Modifiers::SHIFT;
    let batches = gesture_events(
        &gesture,
        Some(Logical(Point::new(0.0, 0.0))),
        ModifierSet::SHIFT,
        &KeyboardLayout::uk(),
    );
    assert_eq!(
        batches,
        vec![
            vec![
                modifiers_changed(both),
                modifier_down(Named::Control, Code::ControlLeft, both),
                Event::Mouse(mouse::Event::ButtonPressed(Button::Left)),
            ],
            vec![
                Event::Mouse(mouse::Event::ButtonReleased(Button::Left)),
                modifier_up(Named::Control, Code::ControlLeft, both),
                modifiers_changed(Modifiers::SHIFT),
            ],
        ]
    );
}

#[test]
fn a_pressed_key_carries_and_is_raised_by_a_held_shift() {
    let events = gesture_events(
        &Gesture::Chord(chord("Code(KeyA)")),
        None,
        ModifierSet::SHIFT,
        &KeyboardLayout::uk(),
    );
    assert_eq!(
        events,
        vec![vec![
            Event::Keyboard(keyboard::Event::KeyPressed {
                key: ch("a"),
                modified_key: ch("A"),
                physical_key: Physical::Code(Code::KeyA),
                location: Location::Standard,
                modifiers: Modifiers::SHIFT,
                text: Some(SmolStr::new("A")),
                repeat: false,
            }),
            Event::Keyboard(keyboard::Event::KeyReleased {
                key: ch("a"),
                modified_key: ch("A"),
                physical_key: Physical::Code(Code::KeyA),
                location: Location::Standard,
                modifiers: Modifiers::SHIFT,
            }),
        ]]
    );
}

#[test]
fn typed_text_reports_held_modifiers_but_types_what_was_asked() {
    let batches = gesture_events(
        &Gesture::Type("a".into()),
        None,
        ModifierSet::SHIFT,
        &KeyboardLayout::uk(),
    );
    let pressed = batches.iter().flatten().find_map(|e| match e {
        Event::Keyboard(keyboard::Event::KeyPressed {
            modifiers, text, ..
        }) => Some((*modifiers, text.clone())),
        _ => None,
    });
    assert_eq!(pressed, Some((Modifiers::SHIFT, Some(SmolStr::new("a")))));
    assert!(
        !batches
            .iter()
            .flatten()
            .any(|e| matches!(e, Event::Keyboard(keyboard::Event::ModifiersChanged(_))))
    );
}

#[test]
fn batches_split_per_frame() {
    let from = Some(Logical(Point::new(0.0, 0.0)));
    let layout = KeyboardLayout::uk();
    let steps = NonZeroU16::new(3).unwrap();
    let moves = gesture_events(
        &Gesture::Move {
            to: Logical(Point::new(30.0, 0.0)),
            steps,
        },
        from,
        ModifierSet::NONE,
        &layout,
    );
    assert_eq!(moves.len(), 3);
    assert_eq!(
        moves[1],
        vec![Event::Mouse(mouse::Event::CursorMoved {
            position: iced_core::Point::new(20.0, 0.0)
        })]
    );
    let triple = Gesture::Click {
        at: Logical(Point::new(0.0, 0.0)),
        button: Button::Left,
        count: ClickCount::Triple,
        modifiers: ModifierSet::NONE,
    };
    // Already there: three presses and three releases, each its own frame.
    let none = ModifierSet::NONE;
    assert_eq!(gesture_events(&triple, from, none, &layout).len(), 6);
    let drag = Gesture::Drag {
        from: Logical(Point::new(0.0, 0.0)),
        to: Logical(Point::new(50.0, 0.0)),
        steps: NonZeroU16::new(5).unwrap(),
        modifiers: ModifierSet::NONE,
    };
    assert_eq!(gesture_events(&drag, from, none, &layout).len(), 7);
    assert_eq!(
        gesture_events(&Gesture::Type("abc".into()), from, none, &layout).len(),
        3
    );
}

#[test]
fn a_first_move_enters_the_window() {
    let to = Logical(Point::new(5.0, 5.0));
    let batches = gesture_events(
        &Gesture::Move {
            to,
            steps: NonZeroU16::MIN,
        },
        None,
        ModifierSet::NONE,
        &KeyboardLayout::uk(),
    );
    assert_eq!(batches[0][0], Event::Mouse(mouse::Event::CursorEntered));
}

#[test]
fn leave_is_cursor_left() {
    assert_eq!(
        gesture_events(
            &Gesture::Leave,
            None,
            ModifierSet::NONE,
            &KeyboardLayout::uk()
        ),
        vec![vec![Event::Mouse(mouse::Event::CursorLeft)]]
    );
}

#[test]
fn a_wheel_scroll_is_closed_where_it_happened() {
    let at = Logical(Point::new(5.0, 5.0));
    let batches = gesture_events(
        &Gesture::Wheel {
            at,
            delta: Logical(Vector::new(0.0, -40.0)),
        },
        Some(at),
        ModifierSet::NONE,
        &KeyboardLayout::uk(),
    );
    assert_eq!(
        batches,
        vec![
            vec![Event::Mouse(mouse::Event::WheelScrolled {
                delta: ScrollDelta::Pixels { x: 0.0, y: -40.0 }
            })],
            vec![Event::Mouse(mouse::Event::ButtonReleased(GESTURE_END))],
        ]
    );
}

#[test]
fn uppercase_letters_hold_shift() {
    let batches = gesture_events(
        &Gesture::Type("A".into()),
        None,
        ModifierSet::NONE,
        &KeyboardLayout::uk(),
    );
    let events = &batches[0];
    assert_eq!(events[0], modifiers_changed(Modifiers::SHIFT));
    let pressed = events.iter().find_map(|e| match e {
        Event::Keyboard(keyboard::Event::KeyPressed {
            key,
            modified_key,
            text,
            modifiers,
            ..
        }) if *key == ch("a") => Some((modified_key.clone(), text.clone(), *modifiers)),
        _ => None,
    });
    assert_eq!(
        pressed,
        Some((ch("A"), Some(SmolStr::new("A")), Modifiers::SHIFT))
    );
}

#[test]
fn characters_a_layout_cannot_type_are_committed() {
    let batches = gesture_events(
        &Gesture::Type("é".into()),
        None,
        ModifierSet::NONE,
        &KeyboardLayout::us(),
    );
    assert_eq!(
        batches,
        vec![vec![Event::InputMethod(input_method::Event::Commit(
            "é".into()
        ))]]
    );
}

#[test]
fn compose_follows_the_documented_order() {
    let gesture = Gesture::Compose {
        steps: vec!["k".into(), "ka".into()],
        result: "漢".into(),
    };
    let batches = gesture_events(&gesture, None, ModifierSet::NONE, &KeyboardLayout::uk());
    assert_eq!(
        batches,
        vec![vec![
            Event::InputMethod(input_method::Event::Opened),
            Event::InputMethod(input_method::Event::Preedit("k".into(), Some(1..1))),
            Event::InputMethod(input_method::Event::Preedit("ka".into(), Some(2..2))),
            Event::InputMethod(input_method::Event::Preedit(String::new(), None)),
            Event::InputMethod(input_method::Event::Commit("漢".into())),
        ]]
    );
}

#[test]
fn every_printable_ascii_character_round_trips_through_uk_and_us() {
    for layout in [KeyboardLayout::uk(), KeyboardLayout::us()] {
        for c in ' '..='~' {
            let (code, level) = layout
                .locate(c)
                .unwrap_or_else(|| panic!("{} cannot type {c:?}", layout.name()));
            assert_eq!(
                layout.char_for(code, level),
                Some(c),
                "{} {c:?}",
                layout.name()
            );
        }
    }
}

#[test]
fn german_swaps_y_and_z() {
    let de = KeyboardLayout::de();
    assert_eq!(de.locate('z'), Some((KeyCode::KeyY, Level::Base)));
    assert_eq!(de.locate('y'), Some((KeyCode::KeyZ, Level::Base)));
    assert_eq!(de.locate('@'), Some((KeyCode::KeyQ, Level::AltGr)));
}

#[test]
fn french_types_a_with_the_q_key() {
    assert_eq!(
        KeyboardLayout::fr().locate('a'),
        Some((KeyCode::KeyQ, Level::Base))
    );
}

#[test]
fn russian_c_falls_back_to_latin_through_the_physical_key() {
    let ru = KeyboardLayout::ru();
    assert_eq!(ru.char_for(KeyCode::KeyC, Level::Base), Some('с'));
    let events = gesture_events(
        &Gesture::Chord(chord("ControlOrMeta+C")),
        None,
        ModifierSet::NONE,
        &ru,
    );
    let key = events[0].iter().find_map(|e| match e {
        Event::Keyboard(keyboard::Event::KeyPressed {
            key,
            physical_key: physical @ Physical::Code(Code::KeyC),
            ..
        }) => Some((key.clone(), *physical)),
        _ => None,
    });
    let (key, physical) = key.unwrap();
    assert_eq!(key, ch("с"));
    assert_eq!(key.to_latin(physical), Some('c'));
}

#[test]
fn named_keys_have_their_physical_key() {
    let events = gesture_events(
        &Gesture::Chord(chord("Enter")),
        None,
        ModifierSet::NONE,
        &KeyboardLayout::uk(),
    );
    assert!(events[0].iter().any(|e| matches!(
        e,
        Event::Keyboard(keyboard::Event::KeyPressed {
            key: Key::Named(Named::Enter),
            physical_key: Physical::Code(Code::Enter),
            text: None,
            ..
        })
    )));
}

proptest! {
    #![proptest_config(seeded("typing_a_typeable_character_sends_it_as_text"))]

    #[test]
    fn typing_a_typeable_character_sends_it_as_text(index in 0usize..5, c in proptest::char::range(' ', '~')) {
        let layout = [
            KeyboardLayout::uk(),
            KeyboardLayout::us(),
            KeyboardLayout::de(),
            KeyboardLayout::fr(),
            KeyboardLayout::ru(),
        ][index].clone();
        let batches = gesture_events(&Gesture::Type(c.to_string()), None, ModifierSet::NONE, &layout);
        let texts: Vec<String> = batches.iter().flatten().filter_map(|e| match e {
            Event::Keyboard(keyboard::Event::KeyPressed { text: Some(t), .. }) => Some(t.to_string()),
            Event::InputMethod(input_method::Event::Commit(t)) => Some(t.clone()),
            _ => None,
        }).collect();
        prop_assert_eq!(texts, vec![c.to_string()]);
    }
}
