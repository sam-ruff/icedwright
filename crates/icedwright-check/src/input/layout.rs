//! Keyboard layouts: the characters each physical key types at each level, and back.

use std::collections::BTreeMap;

use icedwright_types::input::KeyCode;

/// A level of a key: which of Shift and AltGr are held.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Level {
    /// Neither.
    Base,
    /// Shift.
    Shift,
    /// AltGr.
    AltGr,
    /// Shift and AltGr.
    ShiftAltGr,
}

impl Level {
    /// Every level, lowest first.
    pub const ALL: [Level; 4] = [Level::Base, Level::Shift, Level::AltGr, Level::ShiftAltGr];

    /// Whether Shift is held at this level.
    #[must_use]
    pub const fn shift(self) -> bool {
        matches!(self, Level::Shift | Level::ShiftAltGr)
    }

    /// Whether AltGr is held at this level.
    #[must_use]
    pub const fn alt_gr(self) -> bool {
        matches!(self, Level::AltGr | Level::ShiftAltGr)
    }

    /// The level with these keys held.
    #[must_use]
    pub const fn of(shift: bool, alt_gr: bool) -> Level {
        match (shift, alt_gr) {
            (false, false) => Level::Base,
            (true, false) => Level::Shift,
            (false, true) => Level::AltGr,
            (true, true) => Level::ShiftAltGr,
        }
    }

    const fn index(self) -> usize {
        match self {
            Level::Base => 0,
            Level::Shift => 1,
            Level::AltGr => 2,
            Level::ShiftAltGr => 3,
        }
    }
}

/// What a printable key sends as `text` while Control is held.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ControlText {
    /// No text, as Wayland and Windows send.
    #[default]
    None,
    /// The ASCII control character, as X11 sends for Ctrl and a letter.
    Ascii,
}

const NO: char = '\0';

/// The characters each physical key types, and the key and level that type each character.
#[derive(Debug, Clone, PartialEq, Eq)]
#[must_use]
pub struct KeyboardLayout {
    name: &'static str,
    keys: BTreeMap<KeyCode, [char; 4]>,
    control_text: ControlText,
}

impl Default for KeyboardLayout {
    fn default() -> Self {
        Self::uk()
    }
}

const LETTERS: [(KeyCode, char); 26] = [
    (KeyCode::KeyA, 'a'),
    (KeyCode::KeyB, 'b'),
    (KeyCode::KeyC, 'c'),
    (KeyCode::KeyD, 'd'),
    (KeyCode::KeyE, 'e'),
    (KeyCode::KeyF, 'f'),
    (KeyCode::KeyG, 'g'),
    (KeyCode::KeyH, 'h'),
    (KeyCode::KeyI, 'i'),
    (KeyCode::KeyJ, 'j'),
    (KeyCode::KeyK, 'k'),
    (KeyCode::KeyL, 'l'),
    (KeyCode::KeyM, 'm'),
    (KeyCode::KeyN, 'n'),
    (KeyCode::KeyO, 'o'),
    (KeyCode::KeyP, 'p'),
    (KeyCode::KeyQ, 'q'),
    (KeyCode::KeyR, 'r'),
    (KeyCode::KeyS, 's'),
    (KeyCode::KeyT, 't'),
    (KeyCode::KeyU, 'u'),
    (KeyCode::KeyV, 'v'),
    (KeyCode::KeyW, 'w'),
    (KeyCode::KeyX, 'x'),
    (KeyCode::KeyY, 'y'),
    (KeyCode::KeyZ, 'z'),
];

const DIGITS: [KeyCode; 10] = [
    KeyCode::Digit0,
    KeyCode::Digit1,
    KeyCode::Digit2,
    KeyCode::Digit3,
    KeyCode::Digit4,
    KeyCode::Digit5,
    KeyCode::Digit6,
    KeyCode::Digit7,
    KeyCode::Digit8,
    KeyCode::Digit9,
];

/// The key a Latin letter sits on in QWERTY, which chords fall back to on layouts that have
/// no such letter.
#[must_use]
pub fn qwerty_code(letter: char) -> Option<KeyCode> {
    let lower = letter.to_ascii_lowercase();
    LETTERS
        .iter()
        .find(|(_, c)| *c == lower)
        .map(|(code, _)| *code)
}

impl KeyboardLayout {
    fn with_letters(name: &'static str, letters: &[(KeyCode, char)]) -> Self {
        let mut keys = BTreeMap::new();
        for (code, letter) in letters {
            keys.insert(*code, [*letter, upper(*letter), NO, NO]);
        }
        keys.insert(KeyCode::Space, [' ', ' ', NO, NO]);
        Self {
            name,
            keys,
            control_text: ControlText::None,
        }
    }

    fn set(mut self, code: KeyCode, chars: &[char]) -> Self {
        let mut levels = [NO; 4];
        for (slot, c) in levels.iter_mut().zip(chars) {
            *slot = *c;
        }
        self.keys.insert(code, levels);
        self
    }

    fn digit_row(mut self, base: [char; 10], shifted: [char; 10]) -> Self {
        for ((code, b), s) in DIGITS.iter().zip(base).zip(shifted) {
            self = self.set(*code, &[b, s]);
        }
        self
    }

    /// British QWERTY, the default.
    pub fn uk() -> Self {
        Self::with_letters("uk", &LETTERS)
            .digit_row(
                ['0', '1', '2', '3', '4', '5', '6', '7', '8', '9'],
                [')', '!', '"', '£', '$', '%', '^', '&', '*', '('],
            )
            .set(KeyCode::Digit4, &['4', '$', '€'])
            .set(KeyCode::Backquote, &['`', '¬', '¦'])
            .set(KeyCode::Minus, &['-', '_'])
            .set(KeyCode::Equal, &['=', '+'])
            .set(KeyCode::BracketLeft, &['[', '{'])
            .set(KeyCode::BracketRight, &[']', '}'])
            .set(KeyCode::Semicolon, &[';', ':'])
            .set(KeyCode::Quote, &['\'', '@'])
            .set(KeyCode::Backslash, &['#', '~'])
            .set(KeyCode::IntlBackslash, &['\\', '|'])
            .set(KeyCode::Comma, &[',', '<'])
            .set(KeyCode::Period, &['.', '>'])
            .set(KeyCode::Slash, &['/', '?'])
    }

    /// American QWERTY.
    pub fn us() -> Self {
        Self::with_letters("us", &LETTERS)
            .digit_row(
                ['0', '1', '2', '3', '4', '5', '6', '7', '8', '9'],
                [')', '!', '@', '#', '$', '%', '^', '&', '*', '('],
            )
            .set(KeyCode::Backquote, &['`', '~'])
            .set(KeyCode::Minus, &['-', '_'])
            .set(KeyCode::Equal, &['=', '+'])
            .set(KeyCode::BracketLeft, &['[', '{'])
            .set(KeyCode::BracketRight, &[']', '}'])
            .set(KeyCode::Backslash, &['\\', '|'])
            .set(KeyCode::Semicolon, &[';', ':'])
            .set(KeyCode::Quote, &['\'', '"'])
            .set(KeyCode::Comma, &[',', '<'])
            .set(KeyCode::Period, &['.', '>'])
            .set(KeyCode::Slash, &['/', '?'])
    }

    /// German QWERTZ: Y and Z swapped, umlauts where the brackets and punctuation are.
    pub fn de() -> Self {
        Self::with_letters("de", &LETTERS)
            .set(KeyCode::KeyY, &['z', 'Z'])
            .set(KeyCode::KeyZ, &['y', 'Y'])
            .digit_row(
                ['0', '1', '2', '3', '4', '5', '6', '7', '8', '9'],
                ['=', '!', '"', '§', '$', '%', '&', '/', '(', ')'],
            )
            .set(KeyCode::Digit2, &['2', '"', '²'])
            .set(KeyCode::Digit3, &['3', '§', '³'])
            .set(KeyCode::Digit7, &['7', '/', '{'])
            .set(KeyCode::Digit8, &['8', '(', '['])
            .set(KeyCode::Digit9, &['9', ')', ']'])
            .set(KeyCode::Digit0, &['0', '=', '}'])
            .set(KeyCode::KeyQ, &['q', 'Q', '@'])
            .set(KeyCode::KeyE, &['e', 'E', '€'])
            .set(KeyCode::KeyM, &['m', 'M', 'µ'])
            .set(KeyCode::Backquote, &['^', '°'])
            .set(KeyCode::Minus, &['ß', '?', '\\'])
            .set(KeyCode::Equal, &['´', '`'])
            .set(KeyCode::BracketLeft, &['ü', 'Ü'])
            .set(KeyCode::BracketRight, &['+', '*', '~'])
            .set(KeyCode::Semicolon, &['ö', 'Ö'])
            .set(KeyCode::Quote, &['ä', 'Ä'])
            .set(KeyCode::Backslash, &['#', '\''])
            .set(KeyCode::IntlBackslash, &['<', '>', '|'])
            .set(KeyCode::Comma, &[',', ';'])
            .set(KeyCode::Period, &['.', ':'])
            .set(KeyCode::Slash, &['-', '_'])
    }

    /// French AZERTY: A and Q, Z and W swapped, M beside L, symbols on the digit row.
    pub fn fr() -> Self {
        Self::with_letters("fr", &LETTERS)
            .set(KeyCode::KeyQ, &['a', 'A'])
            .set(KeyCode::KeyA, &['q', 'Q'])
            .set(KeyCode::KeyW, &['z', 'Z'])
            .set(KeyCode::KeyZ, &['w', 'W'])
            .set(KeyCode::KeyE, &['e', 'E', '€'])
            .set(KeyCode::Semicolon, &['m', 'M'])
            .set(KeyCode::KeyM, &[',', '?'])
            .set(KeyCode::Digit1, &['&', '1'])
            .set(KeyCode::Digit2, &['é', '2', '~'])
            .set(KeyCode::Digit3, &['"', '3', '#'])
            .set(KeyCode::Digit4, &['\'', '4', '{'])
            .set(KeyCode::Digit5, &['(', '5', '['])
            .set(KeyCode::Digit6, &['-', '6', '|'])
            .set(KeyCode::Digit7, &['è', '7', '`'])
            .set(KeyCode::Digit8, &['_', '8', '\\'])
            .set(KeyCode::Digit9, &['ç', '9', '^'])
            .set(KeyCode::Digit0, &['à', '0', '@'])
            .set(KeyCode::Backquote, &['²'])
            .set(KeyCode::Minus, &[')', '°', ']'])
            .set(KeyCode::Equal, &['=', '+', '}'])
            .set(KeyCode::BracketLeft, &['^', '¨'])
            .set(KeyCode::BracketRight, &['$', '£', '¤'])
            .set(KeyCode::Quote, &['ù', '%'])
            .set(KeyCode::Backslash, &['*', 'µ'])
            .set(KeyCode::IntlBackslash, &['<', '>'])
            .set(KeyCode::Comma, &[';', '.'])
            .set(KeyCode::Period, &[':', '/'])
            .set(KeyCode::Slash, &['!', '§'])
    }

    /// Russian ЙЦУКЕН, where no key types a Latin letter.
    pub fn ru() -> Self {
        let letters = [
            (KeyCode::KeyQ, 'й'),
            (KeyCode::KeyW, 'ц'),
            (KeyCode::KeyE, 'у'),
            (KeyCode::KeyR, 'к'),
            (KeyCode::KeyT, 'е'),
            (KeyCode::KeyY, 'н'),
            (KeyCode::KeyU, 'г'),
            (KeyCode::KeyI, 'ш'),
            (KeyCode::KeyO, 'щ'),
            (KeyCode::KeyP, 'з'),
            (KeyCode::BracketLeft, 'х'),
            (KeyCode::BracketRight, 'ъ'),
            (KeyCode::KeyA, 'ф'),
            (KeyCode::KeyS, 'ы'),
            (KeyCode::KeyD, 'в'),
            (KeyCode::KeyF, 'а'),
            (KeyCode::KeyG, 'п'),
            (KeyCode::KeyH, 'р'),
            (KeyCode::KeyJ, 'о'),
            (KeyCode::KeyK, 'л'),
            (KeyCode::KeyL, 'д'),
            (KeyCode::Semicolon, 'ж'),
            (KeyCode::Quote, 'э'),
            (KeyCode::KeyZ, 'я'),
            (KeyCode::KeyX, 'ч'),
            (KeyCode::KeyC, 'с'),
            (KeyCode::KeyV, 'м'),
            (KeyCode::KeyB, 'и'),
            (KeyCode::KeyN, 'т'),
            (KeyCode::KeyM, 'ь'),
            (KeyCode::Comma, 'б'),
            (KeyCode::Period, 'ю'),
            (KeyCode::Backquote, 'ё'),
        ];
        Self::with_letters("ru", &letters)
            .digit_row(
                ['0', '1', '2', '3', '4', '5', '6', '7', '8', '9'],
                [')', '!', '"', '№', ';', '%', ':', '?', '*', '('],
            )
            .set(KeyCode::Minus, &['-', '_'])
            .set(KeyCode::Equal, &['=', '+'])
            .set(KeyCode::Backslash, &['\\', '/'])
            .set(KeyCode::Slash, &['.', ','])
    }

    /// The same layout with Control text sent as `control`.
    pub fn control_text(mut self, control: ControlText) -> Self {
        self.control_text = control;
        self
    }

    /// Its name, such as `uk`.
    #[must_use]
    pub fn name(&self) -> &'static str {
        self.name
    }

    /// What Control and a printable key send as text.
    #[must_use]
    pub fn control(&self) -> ControlText {
        self.control_text
    }

    /// The character `code` types at `level`, if any.
    #[must_use]
    pub fn char_for(&self, code: KeyCode, level: Level) -> Option<char> {
        let c = *self.keys.get(&code)?.get(level.index())?;
        (c != NO).then_some(c)
    }

    /// The key and lowest level that type `c`, if this layout can type it.
    #[must_use]
    pub fn locate(&self, c: char) -> Option<(KeyCode, Level)> {
        Level::ALL.iter().find_map(|level| {
            self.keys
                .iter()
                .find(|(_, chars)| chars.get(level.index()) == Some(&c))
                .map(|(code, _)| (*code, *level))
        })
    }

    /// Every key this layout maps, in key code order.
    pub fn codes(&self) -> impl Iterator<Item = KeyCode> + '_ {
        self.keys.keys().copied()
    }
}

fn upper(c: char) -> char {
    let mut upper = c.to_uppercase();
    match (upper.next(), upper.next()) {
        (Some(u), None) => u,
        _ => c,
    }
}
