//! The iced events `icedwright-check`'s gestures produce, as wire events. The probe converts
//! them back; its round-trip test covers both directions.

use iced_core::keyboard::key::Physical;
use iced_core::keyboard::{self, Key, Location, Modifiers};
use iced_core::mouse::{self, Button, ScrollDelta};
use iced_core::{Event, window};
use icedwright_protocol::{
    WireButton, WireEvent, WireKey, WireLocation, WireModifiers, WirePhysicalKey, WireScrollDelta,
};
use icedwright_types::input::KeyCode;

/// The wire event, or `None` for events the protocol does not carry, such as input method
/// commits.
#[must_use]
pub fn to_wire(event: &Event) -> Option<WireEvent> {
    Some(match event {
        Event::Mouse(mouse::Event::CursorMoved { position }) => WireEvent::CursorMoved {
            position: icedwright_types::Point::new(position.x, position.y),
        },
        Event::Mouse(mouse::Event::CursorEntered) => WireEvent::CursorEntered,
        Event::Mouse(mouse::Event::CursorLeft) => WireEvent::CursorLeft,
        Event::Mouse(mouse::Event::ButtonPressed(button)) => WireEvent::ButtonPressed {
            button: button_to_wire(*button),
        },
        Event::Mouse(mouse::Event::ButtonReleased(button)) => WireEvent::ButtonReleased {
            button: button_to_wire(*button),
        },
        Event::Mouse(mouse::Event::WheelScrolled { delta }) => WireEvent::WheelScrolled {
            delta: match *delta {
                ScrollDelta::Lines { x, y } => WireScrollDelta::Lines { x, y },
                ScrollDelta::Pixels { x, y } => WireScrollDelta::Pixels { x, y },
            },
        },
        Event::Keyboard(keyboard::Event::KeyPressed {
            key,
            modified_key,
            physical_key,
            location,
            modifiers,
            text,
            repeat,
        }) => WireEvent::KeyPressed {
            key: key_to_wire(key),
            modified_key: key_to_wire(modified_key),
            physical_key: physical_to_wire(*physical_key),
            location: location_to_wire(*location),
            modifiers: modifiers_to_wire(*modifiers),
            text: text.as_ref().map(ToString::to_string),
            repeat: *repeat,
        },
        Event::Keyboard(keyboard::Event::KeyReleased {
            key,
            modified_key,
            physical_key,
            location,
            modifiers,
        }) => WireEvent::KeyReleased {
            key: key_to_wire(key),
            modified_key: key_to_wire(modified_key),
            physical_key: physical_to_wire(*physical_key),
            location: location_to_wire(*location),
            modifiers: modifiers_to_wire(*modifiers),
        },
        Event::Keyboard(keyboard::Event::ModifiersChanged(modifiers)) => {
            WireEvent::ModifiersChanged {
                modifiers: modifiers_to_wire(*modifiers),
            }
        }
        Event::Window(window::Event::Focused) => WireEvent::WindowFocused,
        Event::Window(window::Event::Unfocused) => WireEvent::WindowUnfocused,
        _ => return None,
    })
}

fn button_to_wire(button: Button) -> WireButton {
    match button {
        Button::Left => WireButton::Left,
        Button::Right => WireButton::Right,
        Button::Middle => WireButton::Middle,
        Button::Back => WireButton::Back,
        Button::Forward => WireButton::Forward,
        Button::Other(n) => WireButton::Other(n),
    }
}

fn key_to_wire(key: &Key) -> WireKey {
    match key {
        Key::Named(named) => WireKey::Named((*named).into()),
        Key::Character(text) => WireKey::Character(text.to_string()),
        Key::Unidentified => WireKey::Unidentified,
    }
}

fn physical_to_wire(key: Physical) -> WirePhysicalKey {
    match key {
        Physical::Code(code) => KeyCode::try_from(code)
            .map(WirePhysicalKey::Code)
            .unwrap_or(WirePhysicalKey::Unidentified),
        Physical::Unidentified(_) => WirePhysicalKey::Unidentified,
    }
}

fn location_to_wire(location: Location) -> WireLocation {
    match location {
        Location::Standard => WireLocation::Standard,
        Location::Left => WireLocation::Left,
        Location::Right => WireLocation::Right,
        Location::Numpad => WireLocation::Numpad,
    }
}

fn modifiers_to_wire(modifiers: Modifiers) -> WireModifiers {
    WireModifiers {
        shift: modifiers.shift(),
        control: modifiers.control(),
        alt: modifiers.alt(),
        logo: modifiers.logo(),
    }
}

#[cfg(test)]
mod tests {
    use iced_core::input_method;

    use super::*;

    #[test]
    fn mouse_and_keys_convert_and_commits_do_not() {
        let moved = Event::Mouse(mouse::Event::CursorMoved {
            position: iced_core::Point::new(1.0, 2.0),
        });
        assert_eq!(
            to_wire(&moved),
            Some(WireEvent::CursorMoved {
                position: icedwright_types::Point::new(1.0, 2.0)
            })
        );
        let commit = Event::InputMethod(input_method::Event::Commit("é".to_owned()));
        assert_eq!(to_wire(&commit), None);
    }
}
