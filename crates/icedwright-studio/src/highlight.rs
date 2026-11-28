//! Rust highlighting for studio's code views: the Source tab and the recorder. It splits one
//! line into tokens by kind; a line comment, string or char runs to its end on that line.

use iced::{Color, Theme};
use iced_cube::theme::Tokens;

use crate::style::{Tone, muted_ink};

/// What a token is, which decides its colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A keyword such as `fn` or `let`.
    Keyword,
    /// A string or char literal.
    Literal,
    /// A number.
    Number,
    /// A comment.
    Comment,
    /// A macro's name, such as `sel!`.
    Macro,
    /// A type or variant, which starts with a capital.
    Type,
    /// Anything else.
    Plain,
}

const KEYWORDS: &[&str] = &[
    "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum", "false",
    "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub", "ref",
    "return", "self", "Self", "static", "struct", "super", "trait", "true", "type", "unsafe",
    "use", "where", "while",
];

/// `line` as tokens, in order; joined they give the line back.
#[must_use]
pub fn tokens(line: &str) -> Vec<(Kind, String)> {
    let chars: Vec<char> = line.chars().collect();
    let mut out: Vec<(Kind, String)> = Vec::new();
    let mut push = |kind: Kind, text: String| match out.last_mut() {
        Some((last, existing)) if *last == kind && kind == Kind::Plain => existing.push_str(&text),
        _ => out.push((kind, text)),
    };
    let mut i = 0;
    while let Some(&c) = chars.get(i) {
        let rest: String = chars.get(i..).unwrap_or_default().iter().collect();
        if rest.starts_with("//") {
            push(Kind::Comment, rest);
            break;
        }
        if c == '"' {
            let end = (i + 1..chars.len())
                .find(|&j| chars.get(j) == Some(&'"') && chars.get(j - 1) != Some(&'\\'))
                .map_or(chars.len(), |j| j + 1);
            push(
                Kind::Literal,
                chars.get(i..end).unwrap_or_default().iter().collect(),
            );
            i = end;
            continue;
        }
        if c.is_ascii_digit() {
            let end = (i..chars.len())
                .find(|&j| {
                    !chars
                        .get(j)
                        .is_some_and(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '.')
                })
                .unwrap_or(chars.len());
            push(
                Kind::Number,
                chars.get(i..end).unwrap_or_default().iter().collect(),
            );
            i = end;
            continue;
        }
        if c.is_alphabetic() || c == '_' {
            let end = (i..chars.len())
                .find(|&j| {
                    !chars
                        .get(j)
                        .is_some_and(|c| c.is_alphanumeric() || *c == '_')
                })
                .unwrap_or(chars.len());
            let word: String = chars.get(i..end).unwrap_or_default().iter().collect();
            let kind = if chars.get(end) == Some(&'!') {
                Kind::Macro
            } else if KEYWORDS.contains(&word.as_str()) {
                Kind::Keyword
            } else if word.starts_with(|c: char| c.is_uppercase()) {
                Kind::Type
            } else {
                Kind::Plain
            };
            push(kind, word);
            i = end;
            continue;
        }
        push(Kind::Plain, c.to_string());
        i += 1;
    }
    out
}

/// The colour of `kind` in `theme`, each readable on the code block.
#[must_use]
pub fn colour(kind: Kind, theme: &Theme) -> Color {
    let tokens = Tokens::of(theme);
    match kind {
        Kind::Keyword => Tone::Info.colour(theme),
        Kind::Literal => Tone::Success.colour(theme),
        Kind::Number | Kind::Macro => Tone::Warning.colour(theme),
        Kind::Comment => muted_ink(&tokens),
        Kind::Type => Tone::Danger.colour(theme),
        Kind::Plain => tokens.foreground,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_splits_into_kinds_and_joins_back() {
        let line = r#"    let n = ui.locate(&sel!("role=button")).count(); // 3 Buttons"#;
        let split = tokens(line);
        let joined: String = split.iter().map(|(_, t)| t.as_str()).collect();
        assert_eq!(joined, line);
        let kind_of = |word: &str| split.iter().find(|(_, t)| t == word).map(|(k, _)| *k);
        assert_eq!(kind_of("let"), Some(Kind::Keyword));
        assert_eq!(kind_of("sel"), Some(Kind::Macro));
        assert_eq!(kind_of("\"role=button\""), Some(Kind::Literal));
        assert_eq!(kind_of("// 3 Buttons"), Some(Kind::Comment));
        let typed = tokens("let x: Harness<Todo> = 42;");
        assert!(typed.contains(&(Kind::Type, "Harness".to_owned())));
        assert!(typed.contains(&(Kind::Number, "42".to_owned())));
    }
}
