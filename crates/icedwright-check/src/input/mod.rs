//! Gestures and the iced events a person would produce for them.
//!
//! [`gesture_events`] returns events grouped by frame: each inner `Vec` is one
//! `UserInterface::update` batch, and the driver renders a frame between batches.

use std::num::NonZeroU16;

use iced_core::keyboard::key::{Code, Named, NativeCode, Physical};
use iced_core::keyboard::{self, Key, Location, Modifiers};
use iced_core::mouse::{self, Button, ScrollDelta};
use iced_core::{Event, SmolStr, input_method};
use icedwright_types::input::{Chord, KeyCode, Keystroke, Modifier, ModifierSet, NamedKey};
use icedwright_types::{Logical, Point, Vector};

mod layout;

pub use layout::{ControlText, KeyboardLayout, Level, qwerty_code};

/// How many presses one click sends. An enum, so a count of zero or four cannot be written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ClickCount {
    /// One press.
    #[default]
    Single,
    /// Two presses.
    Double,
    /// Three presses.
    Triple,
}

impl ClickCount {
    /// The number of presses.
    #[must_use]
    pub const fn presses(self) -> usize {
        match self {
            ClickCount::Single => 1,
            ClickCount::Double => 2,
            ClickCount::Triple => 3,
        }
    }
}

/// One thing a person does with the mouse or keyboard.
#[derive(Debug, Clone, PartialEq)]
#[must_use = "a gesture does nothing until its events are sent"]
pub enum Gesture {
    /// Moves the pointer in `steps` frames along a straight line.
    Move {
        /// The end point.
        to: Logical<Point>,
        /// `CursorMoved` events on the way.
        steps: NonZeroU16,
    },
    /// Presses and releases a button, with modifiers held throughout.
    Click {
        /// The point.
        at: Logical<Point>,
        /// The button.
        button: Button,
        /// How many presses.
        count: ClickCount,
        /// Held modifiers.
        modifiers: ModifierSet,
    },
    /// Presses at one point, moves in `steps` frames and releases at another.
    Drag {
        /// The press point.
        from: Logical<Point>,
        /// The release point.
        to: Logical<Point>,
        /// `CursorMoved` events between them.
        steps: NonZeroU16,
        /// Held modifiers.
        modifiers: ModifierSet,
    },
    /// One wheel scroll in pixels, closed so no scroll transaction stays open.
    Wheel {
        /// The pointer position.
        at: Logical<Point>,
        /// The scroll.
        delta: Logical<Vector>,
    },
    /// The pointer leaves the window.
    Leave,
    /// A key chord.
    Chord(Chord),
    /// Text typed key by key through the layout; characters it cannot type are committed.
    Type(String),
    /// One input method commit.
    Commit(String),
    /// An input method composition: opened, one preedit per step, cleared, committed.
    Compose {
        /// The preedit text at each step.
        steps: Vec<String>,
        /// The committed text.
        result: String,
    },
}

/// The button whose release closes a wheel gesture. No iced widget reacts to it.
pub const GESTURE_END: Button = Button::Other(u16::MAX);

type Batch = Vec<Event>;

/// The events for `gesture`, one batch per frame. `from` is where the pointer is, or `None`
/// when it is outside the window, in which case a `CursorEntered` comes first.
///
/// `held` is the modifiers already down, which the app has been told about. Every key event
/// carries them, a pressed key is resolved with them as Playwright does, and the gesture
/// presses and releases only the modifiers it adds, so they are still held when it ends.
/// Typed text is the given text whatever is held.
#[must_use]
pub fn gesture_events(
    gesture: &Gesture,
    from: Option<Logical<Point>>,
    held: ModifierSet,
    layout: &KeyboardLayout,
) -> Vec<Batch> {
    match gesture {
        Gesture::Move { to, steps } => moves(from, *to, *steps),
        Gesture::Click {
            at,
            button,
            count,
            modifiers,
        } => click(from, *at, *button, *count, Held::new(held, *modifiers)),
        Gesture::Drag {
            from: start,
            to,
            steps,
            modifiers,
        } => drag(from, *start, *to, *steps, Held::new(held, *modifiers)),
        Gesture::Wheel { at, delta } => {
            let mut batches = approach(from, *at);
            batches.push(vec![Event::Mouse(mouse::Event::WheelScrolled {
                delta: ScrollDelta::Pixels {
                    x: delta.0.x,
                    y: delta.0.y,
                },
            })]);
            batches.push(vec![released(GESTURE_END)]);
            batches
        }
        Gesture::Leave => vec![vec![Event::Mouse(mouse::Event::CursorLeft)]],
        Gesture::Chord(chord) => vec![chord_events(*chord, held, layout)],
        Gesture::Type(text) => text.chars().map(|c| typed(c, held, layout)).collect(),
        Gesture::Commit(text) => vec![vec![ime(input_method::Event::Commit(text.clone()))]],
        Gesture::Compose { steps, result } => {
            let mut batch = vec![ime(input_method::Event::Opened)];
            for step in steps {
                let end = step.len();
                batch.push(ime(input_method::Event::Preedit(
                    step.clone(),
                    Some(end..end),
                )));
            }
            batch.push(ime(input_method::Event::Preedit(String::new(), None)));
            batch.push(ime(input_method::Event::Commit(result.clone())));
            vec![batch]
        }
    }
}

fn ime(event: input_method::Event) -> Event {
    Event::InputMethod(event)
}

fn moved(to: Point) -> Event {
    Event::Mouse(mouse::Event::CursorMoved {
        position: to.into(),
    })
}

fn pressed(button: Button) -> Event {
    Event::Mouse(mouse::Event::ButtonPressed(button))
}

fn released(button: Button) -> Event {
    Event::Mouse(mouse::Event::ButtonReleased(button))
}

fn moves(from: Option<Logical<Point>>, to: Logical<Point>, steps: NonZeroU16) -> Vec<Batch> {
    let start = from.map_or(to.0, |p| p.0);
    let count = steps.get();
    let mut batches: Vec<Batch> = (1..=count)
        .map(|step| {
            let t = f32::from(step) / f32::from(count);
            vec![moved(Point::new(
                start.x + (to.0.x - start.x) * t,
                start.y + (to.0.y - start.y) * t,
            ))]
        })
        .collect();
    if from.is_none()
        && let Some(first) = batches.first_mut()
    {
        first.insert(0, Event::Mouse(mouse::Event::CursorEntered));
    }
    batches
}

/// A single move to `at`, or nothing when the pointer is already there.
fn approach(from: Option<Logical<Point>>, at: Logical<Point>) -> Vec<Batch> {
    if from == Some(at) {
        return Vec::new();
    }
    moves(from, at, NonZeroU16::MIN)
}

fn click(
    from: Option<Logical<Point>>,
    at: Logical<Point>,
    button: Button,
    count: ClickCount,
    held: Held,
) -> Vec<Batch> {
    let mut batches = approach(from, at);
    let presses = count.presses();
    for press in 0..presses {
        let mut down = Vec::new();
        if press == 0 {
            down.extend(held.press());
        }
        down.push(pressed(button));
        batches.push(down);
        let mut up = vec![released(button)];
        if press + 1 == presses {
            up.extend(held.release());
        }
        batches.push(up);
    }
    batches
}

fn drag(
    pointer: Option<Logical<Point>>,
    from: Logical<Point>,
    to: Logical<Point>,
    steps: NonZeroU16,
    held: Held,
) -> Vec<Batch> {
    let mut batches = approach(pointer, from);
    let mut down = held.press();
    down.push(pressed(Button::Left));
    batches.push(down);
    batches.extend(moves(Some(from), to, steps));
    let mut up = vec![released(Button::Left)];
    up.extend(held.release());
    batches.push(up);
    batches
}

/// The modifiers down before a gesture, and the ones it adds for its own length.
#[derive(Debug, Clone, Copy)]
struct Held {
    before: ModifierSet,
    added: ModifierSet,
}

impl Held {
    fn new(before: ModifierSet, wanted: ModifierSet) -> Self {
        Self {
            before,
            added: wanted.iter().filter(|m| !before.has(*m)).collect(),
        }
    }

    /// Everything down while the gesture runs.
    fn during(self) -> ModifierSet {
        self.before.union(self.added)
    }

    /// `ModifiersChanged` then the modifier's own `KeyPressed`, for each added modifier in
    /// order.
    fn press(self) -> Vec<Event> {
        let mut held = self.before;
        let mut events = Vec::new();
        for modifier in self.added.iter() {
            held = held.with(modifier);
            let (key, physical_key, location) = modifier_key(modifier);
            events.push(Event::Keyboard(keyboard::Event::ModifiersChanged(
                held.into(),
            )));
            events.push(Event::Keyboard(keyboard::Event::KeyPressed {
                key: key.clone(),
                modified_key: key,
                physical_key,
                location,
                modifiers: held.into(),
                text: None,
                repeat: false,
            }));
        }
        events
    }

    /// The matching `KeyReleased` events in reverse order, each followed by its
    /// `ModifiersChanged`, ending with only the modifiers held before.
    fn release(self) -> Vec<Event> {
        let added: Vec<Modifier> = self.added.iter().collect();
        let mut events = Vec::new();
        for index in (0..added.len()).rev() {
            let Some(modifier) = added.get(index) else {
                continue;
            };
            let still = self
                .before
                .union(added.iter().take(index + 1).copied().collect());
            let after = self
                .before
                .union(added.iter().take(index).copied().collect());
            let (key, physical_key, location) = modifier_key(*modifier);
            events.push(Event::Keyboard(keyboard::Event::KeyReleased {
                key: key.clone(),
                modified_key: key,
                physical_key,
                location,
                modifiers: still.into(),
            }));
            events.push(Event::Keyboard(keyboard::Event::ModifiersChanged(
                after.into(),
            )));
        }
        events
    }
}

/// The named key, physical key and location of a modifier's own key. The logo key is
/// `Super`, as winit reports it on Linux.
fn modifier_key(modifier: Modifier) -> (Key, Physical, Location) {
    let named = match modifier {
        Modifier::ControlOrMeta if cfg!(target_os = "macos") => NamedKey::Super,
        Modifier::ControlOrMeta => NamedKey::Control,
        Modifier::Meta => NamedKey::Super,
        other => other.key().unwrap_or(NamedKey::Control),
    };
    let (physical, location) = named_physical(named);
    (Key::Named(named.into()), physical, location)
}

/// One key as iced sees it.
struct KeyParts {
    key: Key,
    modified_key: Key,
    physical: Physical,
    location: Location,
    /// The character it types at the held level, before the Control rule.
    typed: Option<char>,
    /// Modifiers the layout needs held to type it.
    implied: ModifierSet,
    alt_gr: bool,
}

fn character(c: char) -> Key {
    Key::Character(SmolStr::new(c.encode_utf8(&mut [0; 4])))
}

fn named_physical(named: NamedKey) -> (Physical, Location) {
    let code = match named {
        NamedKey::Control => Some(Code::ControlLeft),
        NamedKey::Shift => Some(Code::ShiftLeft),
        NamedKey::Alt => Some(Code::AltLeft),
        NamedKey::AltGraph => Some(Code::AltRight),
        NamedKey::Meta | NamedKey::Super => Some(Code::SuperLeft),
        other => KeyCode::from_name(other.name()).map(Code::from),
    };
    let location = match named {
        NamedKey::Control | NamedKey::Shift | NamedKey::Alt | NamedKey::Meta | NamedKey::Super => {
            Location::Left
        }
        NamedKey::AltGraph => Location::Right,
        _ => Location::Standard,
    };
    let physical = code.map_or(
        Physical::Unidentified(NativeCode::Unidentified),
        Physical::Code,
    );
    (physical, location)
}

fn on_code(code: KeyCode, level: Level, layout: &KeyboardLayout) -> KeyParts {
    let base = layout.char_for(code, Level::Base);
    let typed = layout.char_for(code, level).or(base);
    KeyParts {
        key: base.map_or(Key::Unidentified, character),
        modified_key: typed.map_or(Key::Unidentified, character),
        physical: Physical::Code(code.into()),
        location: Location::Standard,
        typed,
        implied: ModifierSet::NONE,
        alt_gr: false,
    }
}

fn key_parts(key: Keystroke, held: ModifierSet, layout: &KeyboardLayout) -> KeyParts {
    let shift = held.has(Modifier::Shift);
    match key {
        Keystroke::Named(named) => {
            let (physical, location) = named_physical(named);
            let iced = Key::Named(named.into());
            KeyParts {
                key: iced.clone(),
                modified_key: iced,
                physical,
                location,
                typed: (named == NamedKey::Space).then_some(' '),
                implied: ModifierSet::NONE,
                alt_gr: false,
            }
        }
        Keystroke::Code(code) => on_code(code, Level::of(shift, false), layout),
        Keystroke::Character(c) => {
            if let Some((code, level)) = layout.locate(c) {
                let mut parts = on_code(
                    code,
                    Level::of(level.shift() || shift, level.alt_gr()),
                    layout,
                );
                if level.shift() && !shift {
                    parts.implied = ModifierSet::SHIFT;
                }
                parts.alt_gr = level.alt_gr();
                return parts;
            }
            if let Some(code) = qwerty_code(c) {
                return on_code(code, Level::of(shift, false), layout);
            }
            KeyParts {
                key: character(c),
                modified_key: character(c),
                physical: Physical::Unidentified(NativeCode::Unidentified),
                location: Location::Standard,
                typed: Some(c),
                implied: ModifierSet::NONE,
                alt_gr: false,
            }
        }
    }
}

fn control_held(held: ModifierSet) -> bool {
    held.has(Modifier::Control) || held.has(Modifier::ControlOrMeta) || held.has(Modifier::Meta)
}

/// The text a key press carries: printable keys without Control or the logo key, or the
/// ASCII control character for Ctrl and a letter when the layout asks for it.
fn key_text(typed: Option<char>, held: ModifierSet, layout: &KeyboardLayout) -> Option<SmolStr> {
    let c = typed?;
    if c.is_control() {
        return None;
    }
    if !control_held(held) {
        return Some(SmolStr::new(c.encode_utf8(&mut [0; 4])));
    }
    let ctrl_only = held.has(Modifier::Control) || held.has(Modifier::ControlOrMeta);
    if layout.control() != ControlText::Ascii || !ctrl_only || !c.is_ascii_alphabetic() {
        return None;
    }
    let Ok(byte) = u8::try_from(c.to_ascii_uppercase()) else {
        return None;
    };
    let control = char::from(byte & 0x1f);
    Some(SmolStr::new(control.encode_utf8(&mut [0; 4])))
}

fn alt_gr_key(down: bool, held: Modifiers) -> Event {
    let key = Key::Named(Named::AltGraph);
    let physical_key = Physical::Code(Code::AltRight);
    Event::Keyboard(if down {
        keyboard::Event::KeyPressed {
            key: key.clone(),
            modified_key: key,
            physical_key,
            location: Location::Right,
            modifiers: held,
            text: None,
            repeat: false,
        }
    } else {
        keyboard::Event::KeyReleased {
            key: key.clone(),
            modified_key: key,
            physical_key,
            location: Location::Right,
            modifiers: held,
        }
    })
}

/// Whether a key is resolved with the modifiers held before it, or only with its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Resolve {
    /// A pressed key, which a held Shift raises, as Playwright's `press` does.
    WithHeld,
    /// A typed character, which stays the character asked for.
    OwnOnly,
}

/// A key pressed and released with `own` added to the modifiers `held` before it, wrapped in
/// the events for the modifiers it adds.
fn stroke(
    key: Keystroke,
    own: ModifierSet,
    held: ModifierSet,
    resolve: Resolve,
    layout: &KeyboardLayout,
) -> Vec<Event> {
    let level_from = match resolve {
        Resolve::WithHeld => held.union(own),
        Resolve::OwnOnly => own,
    };
    let first = key_parts(key, level_from, layout);
    let parts = key_parts(key, level_from.union(first.implied), layout);
    let around = Held::new(held, own.union(first.implied));
    let all = around.during();
    let mut events = around.press();
    let modifiers: Modifiers = all.into();
    if first.alt_gr {
        events.push(alt_gr_key(true, modifiers));
    }
    events.push(Event::Keyboard(keyboard::Event::KeyPressed {
        key: parts.key.clone(),
        modified_key: parts.modified_key.clone(),
        physical_key: parts.physical,
        location: parts.location,
        modifiers,
        text: key_text(first.typed, all, layout),
        repeat: false,
    }));
    events.push(Event::Keyboard(keyboard::Event::KeyReleased {
        key: parts.key,
        modified_key: parts.modified_key,
        physical_key: parts.physical,
        location: parts.location,
        modifiers,
    }));
    if first.alt_gr {
        events.push(alt_gr_key(false, modifiers));
    }
    events.extend(around.release());
    events
}

fn chord_events(chord: Chord, held: ModifierSet, layout: &KeyboardLayout) -> Vec<Event> {
    stroke(
        chord.key(),
        chord.modifiers(),
        held,
        Resolve::WithHeld,
        layout,
    )
}

/// One typed character: a key press through the layout, or an input method commit for a
/// character the layout cannot type.
fn typed(c: char, held: ModifierSet, layout: &KeyboardLayout) -> Vec<Event> {
    let key = match c {
        '\n' => Keystroke::Named(NamedKey::Enter),
        '\t' => Keystroke::Named(NamedKey::Tab),
        _ if layout.locate(c).is_none() => {
            return vec![ime(input_method::Event::Commit(c.to_string()))];
        }
        _ => Keystroke::Character(c),
    };
    stroke(key, ModifierSet::NONE, held, Resolve::OwnOnly, layout)
}
