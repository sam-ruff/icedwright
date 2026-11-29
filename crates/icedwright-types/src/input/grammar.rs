//! The chord grammar, shared by `str::parse` at run time and the `chord!` macro at compile time.
//!
//! A chord is terms joined by `+`, with optional whitespace around each: any number of
//! modifiers, then exactly one key.
//!
//! - Modifiers: `Shift`, `Ctrl` or `Control`, `Alt` or `Option`, `Meta`, `Super`, `Logo` or
//!   `Command`, and `ControlOrMeta`.
//! - A named key such as `Enter`, `ArrowLeft` or `F5`, or `Key(Shift)` for a key whose name is
//!   also a modifier.
//! - A physical key, `Code(KeyK)`.
//! - A single letter or digit, such as `K` or `1`, meaning that character.
//! - A quoted character such as `"é"`, with the escapes `\"`, `\'`, `\\`, `\n`, `\r`, `\t`,
//!   `\0` and `\u{..}` of one to six hex digits. Rust's `\x..` and `_` inside `\u{..}` are
//!   refused.
//! - `Plus` for the `+` key.
//!
//! Errors carry a byte range into the input, so a macro can point at the offending token.

use core::fmt::{self, Write as _};
use core::ops::Range;

use super::{Chord, KeyCode, Keystroke, Modifier, ModifierSet, NamedKey};
use crate::suggest;

/// Every modifier name the grammar accepts, aliases included.
pub const MODIFIER_NAMES: &[(&str, Modifier)] = &[
    ("Shift", Modifier::Shift),
    ("Ctrl", Modifier::Control),
    ("Control", Modifier::Control),
    ("Alt", Modifier::Alt),
    ("Option", Modifier::Alt),
    ("Meta", Modifier::Meta),
    ("Super", Modifier::Meta),
    ("Logo", Modifier::Meta),
    ("Command", Modifier::Meta),
    ("ControlOrMeta", Modifier::ControlOrMeta),
];

const PLUS: &str = "Plus";

/// The modifier with this name, aliases included.
#[must_use]
pub fn modifier_named(name: &str) -> Option<Modifier> {
    MODIFIER_NAMES
        .iter()
        .find(|(alias, _)| *alias == name)
        .map(|(_, modifier)| *modifier)
}

/// The named keys that can be written bare, which is every one whose name is not also a
/// modifier. The rest are written `Key(..)`.
pub fn bare_key_names() -> impl Iterator<Item = &'static str> {
    NamedKey::ALL
        .iter()
        .map(|key| key.name())
        .filter(|name| modifier_named(name).is_none())
}

/// Parses a chord such as `Control+Shift+K`.
pub fn parse_chord(input: &str) -> Result<Chord, ChordError> {
    let parts = Lexer::new(input)
        .chord_terms()?
        .into_iter()
        .map(|term| term.resolve(input))
        .collect::<Result<Vec<_>, _>>()?;

    let Some((last, held)) = parts.split_last() else {
        return Err(ChordError::new(ChordErrorKind::Empty, 0..input.len()));
    };
    let key = last.as_key()?;

    let mut modifiers = ModifierSet::NONE;
    let mut first_key: Option<&Part> = None;
    for part in held.iter().chain(core::iter::once(last)) {
        if let Some(earlier) = first_key {
            return Err(ChordError::new(
                ChordErrorKind::TwoKeys {
                    first: earlier.text.clone(),
                    second: part.text.clone(),
                },
                part.span.clone(),
            ));
        }
        let PartKind::Modifier(modifier) = part.kind else {
            first_key = Some(part);
            continue;
        };
        if modifiers.has(modifier) {
            return Err(ChordError::new(
                ChordErrorKind::RepeatedModifier { modifier },
                part.span.clone(),
            ));
        }
        modifiers = modifiers.with(modifier);
    }
    Ok(Chord::new(modifiers, key))
}

/// Parses one key with no modifiers, such as `K`, `Enter` or `Key(Shift)`.
pub fn parse_keystroke(input: &str) -> Result<Keystroke, ChordError> {
    let mut lexer = Lexer::new(input);
    lexer.skip_whitespace();
    if lexer.at_end() {
        return Err(ChordError::new(ChordErrorKind::Empty, 0..input.len()));
    }
    let term = lexer.term(None)?;
    lexer.skip_whitespace();
    if let Some(found) = lexer.peek() {
        return Err(ChordError::new(
            ChordErrorKind::ExpectedEnd { found },
            lexer.char_span(),
        ));
    }
    term.resolve(input)?.as_key()
}

/// Writes the canonical form of a key, which [`parse_keystroke`] reads back.
pub(crate) fn write_keystroke(f: &mut fmt::Formatter<'_>, key: Keystroke) -> fmt::Result {
    match key {
        Keystroke::Named(named) if modifier_named(named.name()).is_some() => {
            write!(f, "Key({named})")
        }
        Keystroke::Named(named) => f.write_str(named.name()),
        Keystroke::Code(code) => write!(f, "Code({code})"),
        Keystroke::Character(c @ 'a'..='z') => f.write_char(c.to_ascii_uppercase()),
        Keystroke::Character(c @ '0'..='9') => f.write_char(c),
        Keystroke::Character('+') => f.write_str(PLUS),
        Keystroke::Character(c) => {
            f.write_char('"')?;
            match c {
                '"' => f.write_str("\\\"")?,
                '\\' => f.write_str("\\\\")?,
                c if c.is_control() => write!(f, "\\u{{{:x}}}", u32::from(c))?,
                c => f.write_char(c)?,
            }
            f.write_char('"')
        }
    }
}

/// A chord or keystroke that does not parse, with the byte range of the offending input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChordError {
    kind: ChordErrorKind,
    span: Range<usize>,
}

impl ChordError {
    fn new(kind: ChordErrorKind, span: Range<usize>) -> Self {
        Self { kind, span }
    }

    /// What went wrong.
    #[must_use]
    pub fn kind(&self) -> &ChordErrorKind {
        &self.kind
    }

    /// The byte range of the input at fault. Empty only for an empty input.
    #[must_use]
    pub fn span(&self) -> Range<usize> {
        self.span.clone()
    }
}

impl fmt::Display for ChordError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.kind, f)
    }
}

impl std::error::Error for ChordError {}

/// The ways a chord can fail to parse.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum ChordErrorKind {
    /// Nothing but whitespace.
    Empty,
    /// A `+` with nothing on one side.
    MissingTerm,
    /// Two terms not joined by `+`.
    ExpectedPlus {
        /// The character found instead.
        found: char,
    },
    /// Something after a single keystroke.
    ExpectedEnd {
        /// The character found.
        found: char,
    },
    /// A character that cannot start a term.
    UnexpectedCharacter {
        /// The character.
        found: char,
    },
    /// A quoted character with no closing quote.
    UnterminatedQuote,
    /// Quotes holding no character or more than one.
    QuotedLength {
        /// How many characters the quotes held.
        count: usize,
    },
    /// A backslash escape that is not recognised.
    BadEscape {
        /// The escape as written.
        escape: String,
    },
    /// `Code(` or `Key(` without a name and a closing parenthesis.
    MalformedForm {
        /// `Code` or `Key`.
        head: String,
    },
    /// A name followed by parentheses that is neither `Code` nor `Key`.
    UnknownForm {
        /// The name before the parenthesis.
        name: String,
    },
    /// A bare name that is no modifier or key.
    UnknownName {
        /// The name.
        name: String,
        /// The nearest names, nearest first.
        suggestions: Vec<&'static str>,
    },
    /// A name inside `Code(..)` that is no key code.
    UnknownCode {
        /// The name.
        name: String,
        /// The nearest codes, nearest first.
        suggestions: Vec<&'static str>,
    },
    /// A name inside `Key(..)` that is no named key.
    UnknownNamedKey {
        /// The name.
        name: String,
        /// The nearest named keys, nearest first.
        suggestions: Vec<&'static str>,
    },
    /// A modifier where the key should be.
    ModifierLast {
        /// The modifier as written.
        name: String,
        /// The modifier, whose own key can be written `Key(..)`.
        modifier: Modifier,
    },
    /// A key followed by another term.
    TwoKeys {
        /// The first key as written.
        first: String,
        /// The term after it as written.
        second: String,
    },
    /// A modifier given twice, under any of its names.
    RepeatedModifier {
        /// The modifier.
        modifier: Modifier,
    },
}

impl fmt::Display for ChordErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ChordErrorKind::Empty => {
                f.write_str("empty chord; expected modifiers and a key, such as `Control+S`")
            }
            ChordErrorKind::MissingTerm => f.write_str(
                "expected a modifier or key on both sides of `+`; write `Plus` for the + key",
            ),
            ChordErrorKind::ExpectedPlus { found } => {
                write!(
                    f,
                    "expected `+` between the parts of a chord, found `{found}`"
                )
            }
            ChordErrorKind::ExpectedEnd { found } => {
                write!(f, "a keystroke is a single key, but `{found}` follows it")
            }
            ChordErrorKind::UnexpectedCharacter { found } => write!(
                f,
                "unexpected `{found}`; write a character key in quotes, such as `\"{}\"`",
                found.escape_debug()
            ),
            ChordErrorKind::UnterminatedQuote => {
                f.write_str("quoted character has no closing `\"`")
            }
            ChordErrorKind::QuotedLength { count } => write!(
                f,
                "quotes must hold exactly one character, but these hold {count}"
            ),
            ChordErrorKind::BadEscape { escape } => {
                write!(f, "unknown escape `{escape}` in a quoted character")
            }
            ChordErrorKind::MalformedForm { head } => {
                write!(f, "expected a name and `)` in `{head}(..)`")
            }
            ChordErrorKind::UnknownForm { name } => {
                write!(f, "unknown `{name}(..)`; expected `Code(..)` or `Key(..)`")
            }
            ChordErrorKind::UnknownName { name, suggestions } => write!(
                f,
                "unknown key or modifier `{name}`{}",
                suggest::did_you_mean(suggestions)
            ),
            ChordErrorKind::UnknownCode { name, suggestions } => write!(
                f,
                "unknown key code `{name}`{}",
                suggest::did_you_mean(suggestions)
            ),
            ChordErrorKind::UnknownNamedKey { name, suggestions } => write!(
                f,
                "unknown named key `{name}`{}",
                suggest::did_you_mean(suggestions)
            ),
            ChordErrorKind::ModifierLast { name, modifier } => {
                write!(f, "`{name}` is a modifier, and a chord must end with a key")?;
                // An alias such as `Super` names a key of its own, apart from the modifier's.
                match NamedKey::from_name(name).or_else(|| modifier.key()) {
                    Some(key) => write!(f, "; write `Key({key})` for the {key} key itself"),
                    None => Ok(()),
                }
            }
            ChordErrorKind::TwoKeys { first, second } => write!(
                f,
                "a chord has one key, after its modifiers, but `{second}` follows the key `{first}`"
            ),
            ChordErrorKind::RepeatedModifier { modifier } => {
                write!(f, "the {modifier} modifier is given twice")
            }
        }
    }
}

#[derive(Debug)]
enum Term {
    Ident {
        span: Range<usize>,
    },
    Form {
        head: Range<usize>,
        inner: Range<usize>,
        span: Range<usize>,
    },
    Quoted {
        character: char,
        span: Range<usize>,
    },
}

#[derive(Debug)]
enum PartKind {
    Modifier(Modifier),
    Key(Keystroke),
}

#[derive(Debug)]
struct Part {
    kind: PartKind,
    text: String,
    span: Range<usize>,
}

impl Part {
    fn as_key(&self) -> Result<Keystroke, ChordError> {
        match self.kind {
            PartKind::Key(key) => Ok(key),
            PartKind::Modifier(modifier) => Err(ChordError::new(
                ChordErrorKind::ModifierLast {
                    name: self.text.clone(),
                    modifier,
                },
                self.span.clone(),
            )),
        }
    }
}

impl Term {
    fn resolve(self, input: &str) -> Result<Part, ChordError> {
        let text = |range: &Range<usize>| input.get(range.clone()).unwrap_or_default().to_owned();
        match self {
            Term::Quoted { character, span } => Ok(Part {
                kind: PartKind::Key(Keystroke::Character(character)),
                text: text(&span),
                span,
            }),
            Term::Ident { span } => {
                let name = text(&span);
                let kind = resolve_bare(&name).ok_or_else(|| {
                    ChordError::new(
                        ChordErrorKind::UnknownName {
                            suggestions: suggest::nearest(&name, bare_names()),
                            name: name.clone(),
                        },
                        span.clone(),
                    )
                })?;
                Ok(Part {
                    kind,
                    text: name,
                    span,
                })
            }
            Term::Form { head, inner, span } => {
                let head_name = text(&head);
                let inner_name = text(&inner);
                let key = match head_name.as_str() {
                    "Code" => KeyCode::from_name(&inner_name)
                        .map(Keystroke::Code)
                        .ok_or_else(|| {
                            ChordError::new(
                                ChordErrorKind::UnknownCode {
                                    suggestions: suggest::nearest(
                                        &inner_name,
                                        KeyCode::ALL.iter().map(|code| code.name()),
                                    ),
                                    name: inner_name.clone(),
                                },
                                inner.clone(),
                            )
                        })?,
                    "Key" => NamedKey::from_name(&inner_name)
                        .map(Keystroke::Named)
                        .ok_or_else(|| {
                            ChordError::new(
                                ChordErrorKind::UnknownNamedKey {
                                    suggestions: suggest::nearest(
                                        &inner_name,
                                        NamedKey::ALL.iter().map(|key| key.name()),
                                    ),
                                    name: inner_name.clone(),
                                },
                                inner.clone(),
                            )
                        })?,
                    _ => {
                        return Err(ChordError::new(
                            ChordErrorKind::UnknownForm { name: head_name },
                            head,
                        ));
                    }
                };
                Ok(Part {
                    kind: PartKind::Key(key),
                    text: text(&span),
                    span,
                })
            }
        }
    }
}

fn resolve_bare(name: &str) -> Option<PartKind> {
    if let Some(modifier) = modifier_named(name) {
        return Some(PartKind::Modifier(modifier));
    }
    if name == PLUS {
        return Some(PartKind::Key(Keystroke::Character('+')));
    }
    let mut chars = name.chars();
    if let (Some(only), None) = (chars.next(), chars.next())
        && only.is_ascii_alphanumeric()
    {
        return Some(PartKind::Key(Keystroke::Character(
            only.to_ascii_lowercase(),
        )));
    }
    NamedKey::from_name(name).map(|key| PartKind::Key(Keystroke::Named(key)))
}

fn bare_names() -> impl Iterator<Item = &'static str> {
    MODIFIER_NAMES
        .iter()
        .map(|(name, _)| *name)
        .chain(core::iter::once(PLUS))
        .chain(bare_key_names())
}

struct Lexer<'a> {
    input: &'a str,
    pos: usize,
}

impl<'a> Lexer<'a> {
    fn new(input: &'a str) -> Self {
        Self { input, pos: 0 }
    }

    fn peek(&self) -> Option<char> {
        self.input.get(self.pos..)?.chars().next()
    }

    fn bump(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.pos += c.len_utf8();
        Some(c)
    }

    fn at_end(&self) -> bool {
        self.pos >= self.input.len()
    }

    fn char_span(&self) -> Range<usize> {
        let width = self.peek().map_or(0, char::len_utf8);
        self.pos..self.pos + width
    }

    fn skip_whitespace(&mut self) {
        while self.peek().is_some_and(char::is_whitespace) {
            self.bump();
        }
    }

    fn chord_terms(mut self) -> Result<Vec<Term>, ChordError> {
        self.skip_whitespace();
        if self.at_end() {
            return Err(ChordError::new(ChordErrorKind::Empty, 0..self.input.len()));
        }
        let mut terms = Vec::new();
        let mut last_plus = None;
        loop {
            self.skip_whitespace();
            terms.push(self.term(last_plus.take())?);
            self.skip_whitespace();
            match self.peek() {
                None => return Ok(terms),
                Some('+') => {
                    last_plus = Some(self.char_span());
                    self.bump();
                }
                Some(found) => {
                    return Err(ChordError::new(
                        ChordErrorKind::ExpectedPlus { found },
                        self.char_span(),
                    ));
                }
            }
        }
    }

    /// One term. `after` is the `+` before it, which an error at the end of input points at.
    fn term(&mut self, after: Option<Range<usize>>) -> Result<Term, ChordError> {
        match self.peek() {
            None => Err(ChordError::new(
                ChordErrorKind::MissingTerm,
                after.unwrap_or(self.pos..self.pos),
            )),
            Some('+') => Err(ChordError::new(
                ChordErrorKind::MissingTerm,
                self.char_span(),
            )),
            Some('"') => self.quoted(),
            Some(c) if is_ident(c) => self.ident_or_form(),
            Some(found) => Err(ChordError::new(
                ChordErrorKind::UnexpectedCharacter { found },
                self.char_span(),
            )),
        }
    }

    fn ident(&mut self) -> Range<usize> {
        let start = self.pos;
        while self.peek().is_some_and(is_ident) {
            self.bump();
        }
        start..self.pos
    }

    fn ident_or_form(&mut self) -> Result<Term, ChordError> {
        let head = self.ident();
        let before_paren = self.pos;
        self.skip_whitespace();
        if self.peek() != Some('(') {
            self.pos = before_paren;
            return Ok(Term::Ident { span: head });
        }
        self.bump();
        let malformed = |lexer: &Self| {
            ChordError::new(
                ChordErrorKind::MalformedForm {
                    head: lexer.input.get(head.clone()).unwrap_or_default().to_owned(),
                },
                head.start..lexer.char_span().end.max(lexer.pos),
            )
        };
        self.skip_whitespace();
        if !self.peek().is_some_and(is_ident) {
            return Err(malformed(self));
        }
        let inner = self.ident();
        self.skip_whitespace();
        if self.peek() != Some(')') {
            return Err(malformed(self));
        }
        self.bump();
        Ok(Term::Form {
            span: head.start..self.pos,
            head,
            inner,
        })
    }

    fn quoted(&mut self) -> Result<Term, ChordError> {
        let start = self.pos;
        self.bump();
        let mut characters = Vec::new();
        loop {
            let at = self.pos;
            let Some(c) = self.bump() else {
                return Err(ChordError::new(
                    ChordErrorKind::UnterminatedQuote,
                    start..self.input.len(),
                ));
            };
            match c {
                '"' => break,
                '\\' => characters.push(self.escape(at)?),
                other => characters.push(other),
            }
        }
        let span = start..self.pos;
        match characters.as_slice() {
            [character] => Ok(Term::Quoted {
                character: *character,
                span,
            }),
            _ => Err(ChordError::new(
                ChordErrorKind::QuotedLength {
                    count: characters.len(),
                },
                span,
            )),
        }
    }

    /// The character for an escape whose backslash is at `at`.
    fn escape(&mut self, at: usize) -> Result<char, ChordError> {
        let simple = match self.bump() {
            Some('\\') => Some('\\'),
            Some('"') => Some('"'),
            Some('\'') => Some('\''),
            Some('n') => Some('\n'),
            Some('r') => Some('\r'),
            Some('t') => Some('\t'),
            Some('0') => Some('\0'),
            Some('u') => None,
            _ => return Err(self.bad_escape(at)),
        };
        if let Some(c) = simple {
            return Ok(c);
        }
        if self.bump() != Some('{') {
            return Err(self.bad_escape(at));
        }
        let digits_start = self.pos;
        while self.peek().is_some_and(|c| c.is_ascii_hexdigit()) {
            self.bump();
        }
        let digits = self.input.get(digits_start..self.pos).unwrap_or_default();
        if digits.is_empty() || digits.len() > 6 || self.bump() != Some('}') {
            return Err(self.bad_escape(at));
        }
        u32::from_str_radix(digits, 16)
            .ok()
            .and_then(char::from_u32)
            .ok_or_else(|| self.bad_escape(at))
    }

    fn bad_escape(&self, at: usize) -> ChordError {
        ChordError::new(
            ChordErrorKind::BadEscape {
                escape: self.input.get(at..self.pos).unwrap_or_default().to_owned(),
            },
            at..self.pos,
        )
    }
}

fn is_ident(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

#[cfg(test)]
mod tests {
    use super::*;

    type TestResult = Result<(), ChordError>;

    fn chord(modifiers: ModifierSet, key: impl Into<Keystroke>) -> Chord {
        Chord::new(modifiers, key.into())
    }

    fn error(input: &str) -> Option<ChordError> {
        parse_chord(input).err()
    }

    fn kind(input: &str) -> Option<ChordErrorKind> {
        error(input).map(|e| e.kind().clone())
    }

    fn span(input: &str) -> Option<Range<usize>> {
        error(input).map(|e| e.span())
    }

    #[test]
    fn every_modifier_alias() -> TestResult {
        for (name, modifier) in MODIFIER_NAMES {
            let parsed = parse_chord(&format!("{name}+K"))?;
            assert_eq!(parsed, chord(ModifierSet::only(*modifier), 'k'), "{name}");
        }
        assert_eq!(parse_chord("Ctrl+K")?, parse_chord("Control+K")?);
        assert_eq!(parse_chord("Option+K")?, parse_chord("Alt+K")?);
        for alias in ["Super", "Logo", "Command"] {
            assert_eq!(parse_chord(&format!("{alias}+K"))?, parse_chord("Meta+K")?);
        }
        Ok(())
    }

    #[test]
    fn control_or_meta_stays_symbolic() -> TestResult {
        let parsed = parse_chord("ControlOrMeta+A")?;
        assert_eq!(parsed, chord(ModifierSet::CONTROL_OR_META, 'a'));
        assert_eq!(parsed.to_string(), "ControlOrMeta+A");
        assert_ne!(parsed, parse_chord("Control+A")?);
        assert_eq!(
            parse_chord("ControlOrMeta+Control+A")?.modifiers(),
            ModifierSet::CONTROL_OR_META | ModifierSet::CONTROL
        );
        Ok(())
    }

    #[test]
    fn plus_is_the_plus_key() -> TestResult {
        assert_eq!(parse_chord("Ctrl+Plus")?, chord(ModifierSet::CONTROL, '+'));
        assert_eq!(parse_chord("Ctrl+\"+\"")?, chord(ModifierSet::CONTROL, '+'));
        assert_eq!(parse_chord("Ctrl+Plus")?.to_string(), "Control+Plus");
        Ok(())
    }

    #[test]
    fn named_keys() -> TestResult {
        assert_eq!(
            parse_chord("Enter")?,
            chord(ModifierSet::NONE, NamedKey::Enter)
        );
        assert_eq!(
            parse_chord("ArrowLeft")?,
            chord(ModifierSet::NONE, NamedKey::ArrowLeft)
        );
        assert_eq!(
            parse_chord("Shift+F5")?,
            chord(ModifierSet::SHIFT, NamedKey::F5)
        );
        assert_eq!(
            parse_chord("Escape")?,
            chord(ModifierSet::NONE, NamedKey::Escape)
        );
        assert_eq!(
            parse_chord("Key11")?,
            chord(ModifierSet::NONE, NamedKey::Key11)
        );
        assert_eq!(
            parse_chord("Hyper")?,
            chord(ModifierSet::NONE, NamedKey::Hyper)
        );
        Ok(())
    }

    #[test]
    fn modifier_keys_themselves_use_key_form() -> TestResult {
        assert_eq!(
            parse_chord("Key(Shift)")?,
            chord(ModifierSet::NONE, NamedKey::Shift)
        );
        assert_eq!(
            parse_chord("Ctrl+Key(Shift)")?.to_string(),
            "Control+Key(Shift)"
        );
        assert_eq!(parse_chord("Key(Enter)")?, parse_chord("Enter")?);
        assert_eq!(parse_chord("Key(Enter)")?.to_string(), "Enter");
        Ok(())
    }

    #[test]
    fn codes() -> TestResult {
        assert_eq!(
            parse_chord("Code(KeyK)")?,
            chord(ModifierSet::NONE, KeyCode::KeyK)
        );
        assert_eq!(
            parse_chord("Shift + Code ( Digit1 )")?,
            chord(ModifierSet::SHIFT, KeyCode::Digit1)
        );
        assert_eq!(parse_chord("Code(Digit1)")?.to_string(), "Code(Digit1)");
        Ok(())
    }

    #[test]
    fn letters_and_digits() -> TestResult {
        assert_eq!(parse_chord("K")?, chord(ModifierSet::NONE, 'k'));
        assert_eq!(parse_chord("k")?, chord(ModifierSet::NONE, 'k'));
        assert_eq!(parse_chord("1")?, chord(ModifierSet::NONE, '1'));
        assert_eq!(parse_chord("k")?.to_string(), "K");
        Ok(())
    }

    #[test]
    fn quoted_characters_and_escapes() -> TestResult {
        assert_eq!(parse_chord("Shift+\"é\"")?, chord(ModifierSet::SHIFT, 'é'));
        assert_eq!(parse_chord("\"K\"")?, chord(ModifierSet::NONE, 'K'));
        assert_eq!(parse_chord("\" \"")?, chord(ModifierSet::NONE, ' '));
        for (written, expected) in [
            (r#""\"""#, '"'),
            (r#""\\""#, '\\'),
            (r#""\'""#, '\''),
            (r#""\n""#, '\n'),
            (r#""\r""#, '\r'),
            (r#""\t""#, '\t'),
            (r#""\0""#, '\0'),
            (r#""\u{e9}""#, 'é'),
            (r#""\u{1F600}""#, '\u{1F600}'),
        ] {
            assert_eq!(
                parse_chord(written)?,
                chord(ModifierSet::NONE, expected),
                "{written}"
            );
        }
        assert_eq!(parse_chord("\"K\"")?.to_string(), "\"K\"");
        assert_eq!(parse_chord(r#""\"""#)?.to_string(), r#""\"""#);
        assert_eq!(parse_chord(r#""\n""#)?.to_string(), r#""\u{a}""#);
        Ok(())
    }

    #[test]
    fn whitespace_is_allowed_around_terms() -> TestResult {
        assert_eq!(
            parse_chord("  Ctrl +  Shift+K ")?,
            chord(ModifierSet::CONTROL | ModifierSet::SHIFT, 'k')
        );
        assert_eq!(
            parse_chord("Control+Shift+K")?.to_string(),
            "Control+Shift+K"
        );
        Ok(())
    }

    #[test]
    fn display_orders_modifiers_canonically() -> TestResult {
        assert_eq!(parse_chord("Shift+Ctrl+K")?.to_string(), "Control+Shift+K");
        assert_eq!(
            parse_chord("Meta+Shift+Alt+Ctrl+ControlOrMeta+K")?.to_string(),
            "ControlOrMeta+Control+Alt+Shift+Meta+K"
        );
        Ok(())
    }

    #[test]
    fn empty_input() {
        assert_eq!(kind(""), Some(ChordErrorKind::Empty));
        assert_eq!(kind("   "), Some(ChordErrorKind::Empty));
        assert_eq!(span("   "), Some(0..3));
        assert_eq!(
            error("").map(|e| e.to_string()).as_deref(),
            Some("empty chord; expected modifiers and a key, such as `Control+S`")
        );
    }

    #[test]
    fn empty_and_doubled_plus() {
        assert_eq!(kind("Ctrl++K"), Some(ChordErrorKind::MissingTerm));
        assert_eq!(span("Ctrl++K"), Some(5..6));
        assert_eq!(kind("+K"), Some(ChordErrorKind::MissingTerm));
        assert_eq!(span("+K"), Some(0..1));
        assert_eq!(kind("Ctrl+"), Some(ChordErrorKind::MissingTerm));
        assert_eq!(span("Ctrl+"), Some(4..5));
        assert_eq!(span("Ctrl +  "), Some(5..6));
        assert!(error("Ctrl++K").is_some_and(|e| e.to_string().contains("`Plus`")));
    }

    #[test]
    fn modifier_last() {
        assert_eq!(
            kind("Ctrl+Shift"),
            Some(ChordErrorKind::ModifierLast {
                name: "Shift".into(),
                modifier: Modifier::Shift
            })
        );
        assert_eq!(span("Ctrl+Shift"), Some(5..10));
        assert_eq!(
            error("Ctrl").map(|e| e.to_string()).as_deref(),
            Some(
                "`Ctrl` is a modifier, and a chord must end with a key; write `Key(Control)` for the Control key itself"
            )
        );
        assert_eq!(
            error("ControlOrMeta").map(|e| e.to_string()).as_deref(),
            Some("`ControlOrMeta` is a modifier, and a chord must end with a key")
        );
        // `Super` is a key of its own, apart from `Meta`.
        assert_eq!(
            error("Shift+Super").map(|e| e.to_string()).as_deref(),
            Some(
                "`Super` is a modifier, and a chord must end with a key; write `Key(Super)` for the Super key itself"
            )
        );
    }

    #[test]
    fn two_keys() {
        assert_eq!(
            kind("Ctrl+K+J"),
            Some(ChordErrorKind::TwoKeys {
                first: "K".into(),
                second: "J".into()
            })
        );
        assert_eq!(span("Ctrl+K+J"), Some(7..8));
        assert_eq!(
            error("A+Shift+B").map(|e| e.to_string()).as_deref(),
            Some("a chord has one key, after its modifiers, but `Shift` follows the key `A`")
        );
    }

    #[test]
    fn repeated_modifiers() {
        assert_eq!(
            kind("Ctrl+Control+K"),
            Some(ChordErrorKind::RepeatedModifier {
                modifier: Modifier::Control
            })
        );
        assert_eq!(span("Ctrl+Control+K"), Some(5..12));
        assert_eq!(
            error("Shift+Shift+K").map(|e| e.to_string()).as_deref(),
            Some("the Shift modifier is given twice")
        );
    }

    #[test]
    fn misspelt_names_suggest_the_nearest() {
        assert_eq!(
            kind("Ctrl+Entr"),
            Some(ChordErrorKind::UnknownName {
                name: "Entr".into(),
                suggestions: vec!["Enter"]
            })
        );
        assert_eq!(span("Ctrl+Entr"), Some(5..9));
        assert_eq!(
            error("Shfit+K").map(|e| e.to_string()).as_deref(),
            Some("unknown key or modifier `Shfit`; did you mean `Shift`?")
        );
        assert_eq!(
            error("enter").map(|e| e.to_string()).as_deref(),
            Some("unknown key or modifier `enter`; did you mean `Enter`?")
        );
        assert_eq!(
            error("Qqqqqqqq").map(|e| e.to_string()).as_deref(),
            Some("unknown key or modifier `Qqqqqqqq`")
        );
        assert_eq!(
            kind("Code(KeyKK)"),
            Some(ChordErrorKind::UnknownCode {
                name: "KeyKK".into(),
                suggestions: vec!["KeyK"]
            })
        );
        assert_eq!(span("Code(KeyKK)"), Some(5..10));
        assert_eq!(
            error("Key(Shiftt)").map(|e| e.to_string()).as_deref(),
            Some("unknown named key `Shiftt`; did you mean `Shift`?")
        );
    }

    #[test]
    fn malformed_forms() {
        assert_eq!(
            kind("Code(KeyK"),
            Some(ChordErrorKind::MalformedForm {
                head: "Code".into()
            })
        );
        assert_eq!(
            kind("Code()"),
            Some(ChordErrorKind::MalformedForm {
                head: "Code".into()
            })
        );
        assert_eq!(
            kind("Code(KeyK KeyJ)"),
            Some(ChordErrorKind::MalformedForm {
                head: "Code".into()
            })
        );
        assert_eq!(
            kind("Foo(KeyK)"),
            Some(ChordErrorKind::UnknownForm { name: "Foo".into() })
        );
        assert_eq!(span("Foo(KeyK)"), Some(0..3));
    }

    #[test]
    fn stray_characters() {
        assert_eq!(
            kind("Ctrl-K"),
            Some(ChordErrorKind::ExpectedPlus { found: '-' })
        );
        assert_eq!(span("Ctrl-K"), Some(4..5));
        assert_eq!(
            kind("Ctrl Shift"),
            Some(ChordErrorKind::ExpectedPlus { found: 'S' })
        );
        assert_eq!(
            kind("Ctrl+,"),
            Some(ChordErrorKind::UnexpectedCharacter { found: ',' })
        );
        assert_eq!(
            error("Ctrl+,").map(|e| e.to_string()).as_deref(),
            Some("unexpected `,`; write a character key in quotes, such as `\",\"`")
        );
        assert_eq!(span("Ctrl+é"), Some(5..7));
        assert_eq!(
            error("Ctrl+é").map(|e| e.to_string()).as_deref(),
            Some("unexpected `é`; write a character key in quotes, such as `\"é\"`")
        );
        assert_eq!(
            error("Ctrl+\"\"\"").map(|e| e.to_string()).as_deref(),
            Some("quotes must hold exactly one character, but these hold 0")
        );
    }

    #[test]
    fn bad_quotes() {
        assert_eq!(
            kind("\"ab\""),
            Some(ChordErrorKind::QuotedLength { count: 2 })
        );
        assert_eq!(
            kind("\"\""),
            Some(ChordErrorKind::QuotedLength { count: 0 })
        );
        assert_eq!(kind("Ctrl+\"a"), Some(ChordErrorKind::UnterminatedQuote));
        assert_eq!(span("Ctrl+\"a"), Some(5..7));
        assert_eq!(
            kind("\"\\"),
            Some(ChordErrorKind::BadEscape {
                escape: "\\".into()
            })
        );
        for bad in [
            r#""\q""#,
            r#""\u{}""#,
            r#""\u{d800}""#,
            r#""\u{1234567}""#,
            r#""\u12""#,
        ] {
            assert!(
                matches!(kind(bad), Some(ChordErrorKind::BadEscape { .. })),
                "{bad}"
            );
        }
        assert_eq!(span(r#"A+"\q""#), Some(3..5));
    }

    #[test]
    fn keystrokes() -> TestResult {
        assert_eq!(parse_keystroke("K")?, Keystroke::Character('k'));
        assert_eq!(
            parse_keystroke(" Enter ")?,
            Keystroke::Named(NamedKey::Enter)
        );
        assert_eq!(
            parse_keystroke("Key(Shift)")?,
            Keystroke::Named(NamedKey::Shift)
        );
        assert_eq!(
            "Code(KeyA)".parse::<Keystroke>()?,
            Keystroke::Code(KeyCode::KeyA)
        );
        assert_eq!(Keystroke::Named(NamedKey::Shift).to_string(), "Key(Shift)");
        assert_eq!(
            parse_keystroke("Ctrl+K").err().map(|e| e.kind().clone()),
            Some(ChordErrorKind::ExpectedEnd { found: '+' })
        );
        assert_eq!(
            parse_keystroke("Shift").err().map(|e| e.kind().clone()),
            Some(ChordErrorKind::ModifierLast {
                name: "Shift".into(),
                modifier: Modifier::Shift
            })
        );
        assert_eq!(
            parse_keystroke("").err().map(|e| e.kind().clone()),
            Some(ChordErrorKind::Empty)
        );
        Ok(())
    }

    #[test]
    fn from_str_gives_the_same_message() {
        let via_from_str = "Ctrl+Entr".parse::<Chord>().err().map(|e| e.to_string());
        let via_parse = error("Ctrl+Entr").map(|e| e.to_string());
        assert_eq!(via_from_str, via_parse);
    }

    #[test]
    fn bare_key_names_exclude_modifiers() {
        let names: Vec<&str> = bare_key_names().collect();
        for modifier_name in ["Shift", "Control", "Alt", "Meta", "Super"] {
            assert!(!names.contains(&modifier_name));
        }
        assert!(names.contains(&"Enter"));
        assert_eq!(names.len(), NamedKey::ALL.len() - 5);
    }

    #[test]
    fn every_error_points_inside_the_input() {
        for input in [
            "",
            " ",
            "+",
            "Ctrl+",
            "Ctrl++K",
            "K+J",
            "Ctrl",
            "Entr",
            "Code(X)",
            "Key(X)",
            "Foo(X)",
            "Code(",
            "\"",
            "\"ab\"",
            "\"\\q\"",
            "Ctrl-K",
            ",",
            "Shift+Shift+K",
            "é",
        ] {
            let Some(e) = error(input) else {
                continue;
            };
            assert!(e.span().end <= input.len(), "{input:?} {:?}", e.span());
            assert!(e.span().start <= e.span().end, "{input:?}");
            assert!(
                input.get(e.span()).is_some(),
                "{input:?} splits a character"
            );
            assert!(input.trim().is_empty() || !e.span().is_empty(), "{input:?}");
        }
    }

    mod properties {
        use super::*;
        use proptest::prelude::*;
        use proptest::sample::{select, subsequence};
        use proptest::test_runner::RngSeed;

        /// A fixed seed from the test name, as `icedwright_explore::seeded` gives, which this
        /// crate cannot depend on: FNV-1a of the name.
        fn seeded(name: &str) -> ProptestConfig {
            let seed = name.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
                (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
            });
            ProptestConfig {
                rng_seed: RngSeed::Fixed(seed),
                cases: 1024,
                ..ProptestConfig::default()
            }
        }

        fn keystroke() -> impl Strategy<Value = Keystroke> {
            prop_oneof![
                select(NamedKey::ALL).prop_map(Keystroke::Named),
                select(KeyCode::ALL).prop_map(Keystroke::Code),
                any::<char>().prop_map(Keystroke::Character),
                select(&['a', 'z', 'A', '0', '+', '"', '\\', ' ', '\n'][..])
                    .prop_map(Keystroke::Character),
            ]
        }

        fn chord_strategy() -> impl Strategy<Value = Chord> {
            (
                subsequence(Modifier::ALL, 0..=Modifier::ALL.len()),
                keystroke(),
            )
                .prop_map(|(modifiers, key)| Chord::new(modifiers.into_iter().collect(), key))
        }

        proptest! {
            #![proptest_config(seeded("input::grammar::properties::chords_round_trip"))]
            #[test]
            fn chords_round_trip(chord in chord_strategy()) {
                let printed = chord.to_string();
                prop_assert_eq!(parse_chord(&printed), Ok(chord));
                prop_assert_eq!(parse_keystroke(&chord.key().to_string()), Ok(chord.key()));
            }
        }

        proptest! {
            #![proptest_config(seeded("input::grammar::properties::errors_point_inside_the_input"))]
            #[test]
            fn errors_point_inside_the_input(input in "\\PC{0,12}|[A-Za-z+ \"()\\\\]{0,16}") {
                if let Err(e) = parse_chord(&input) {
                    prop_assert!(input.get(e.span()).is_some());
                    prop_assert!(!e.to_string().is_empty());
                }
                if let Ok(chord) = parse_chord(&input) {
                    prop_assert_eq!(parse_chord(&chord.to_string()), Ok(chord));
                }
            }
        }
    }

    /// Every valid chord in the corpus prints and parses back to an equal chord.
    #[test]
    fn corpus_round_trips() -> TestResult {
        for input in [
            "Control+Shift+K",
            "Ctrl + Shift + K",
            "ControlOrMeta+A",
            "Shift+\"é\"",
            "Ctrl+Plus",
            "Enter",
            "F5",
            "Code(KeyK)",
            "Alt+Code(Digit1)",
            "1",
            "Key(Meta)",
            "\"\\\\\"",
            "\"\\\"\"",
            "\"\\u{7f}\"",
            "Meta+Option+Escape",
        ] {
            let parsed = parse_chord(input)?;
            assert_eq!(parse_chord(&parsed.to_string())?, parsed, "{input}");
        }
        Ok(())
    }
}
