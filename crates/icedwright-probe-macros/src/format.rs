//! The format strings `#[test_id("...")]` accepts.

/// One piece of a test id template.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Piece {
    Literal(String),
    /// A field by index or name, with any `:spec` kept as written.
    Field {
        name: String,
        spec: String,
    },
}

/// Splits a template into literal text and field references.
pub(crate) fn parse(template: &str) -> Result<Vec<Piece>, String> {
    let mut pieces = Vec::new();
    let mut literal = String::new();
    let mut chars = template.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '{' if chars.peek() == Some(&'{') => {
                chars.next();
                literal.push('{');
            }
            '}' if chars.peek() == Some(&'}') => {
                chars.next();
                literal.push('}');
            }
            '{' => {
                let mut inner = String::new();
                let mut closed = false;
                for c in chars.by_ref() {
                    if c == '}' {
                        closed = true;
                        break;
                    }
                    inner.push(c);
                }
                if !closed {
                    return Err("unclosed `{` in the test id".to_owned());
                }
                let (name, spec) = inner.split_once(':').unwrap_or((inner.as_str(), ""));
                let name = name.trim();
                if name.is_empty() {
                    return Err("`{}` does not say which field; write `{0}` or `{name}`".to_owned());
                }
                if !is_field_name(name) {
                    return Err(format!("`{{{name}}}` is not a field index or name"));
                }
                if !literal.is_empty() {
                    pieces.push(Piece::Literal(std::mem::take(&mut literal)));
                }
                pieces.push(Piece::Field {
                    name: name.to_owned(),
                    spec: spec.to_owned(),
                });
            }
            '}' => return Err("unmatched `}` in the test id".to_owned()),
            c => literal.push(c),
        }
    }
    if !literal.is_empty() {
        pieces.push(Piece::Literal(literal));
    }
    Ok(pieces)
}

fn is_field_name(name: &str) -> bool {
    let all_digits = name.chars().all(|c| c.is_ascii_digit());
    let identifier = name
        .chars()
        .next()
        .is_some_and(|c| c == '_' || c.is_alphabetic())
        && name.chars().all(|c| c == '_' || c.is_alphanumeric());
    all_digits || identifier
}

/// The first character a test id may not contain, if any.
pub(crate) fn invalid_char(text: &str) -> Option<char> {
    text.chars()
        .find(|c| !matches!(c, 'a'..='z' | '0'..='9' | '.' | '_' | '-'))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field(name: &str) -> Piece {
        Piece::Field {
            name: name.to_owned(),
            spec: String::new(),
        }
    }

    #[test]
    fn splits_literals_and_fields() {
        assert_eq!(
            parse("delete-{0}"),
            Ok(vec![Piece::Literal("delete-".to_owned()), field("0")])
        );
        assert_eq!(
            parse("{a}.{b:>3}"),
            Ok(vec![
                field("a"),
                Piece::Literal(".".to_owned()),
                Piece::Field {
                    name: "b".to_owned(),
                    spec: ">3".to_owned()
                },
            ])
        );
        assert_eq!(parse("{{x}}"), Ok(vec![Piece::Literal("{x}".to_owned())]));
    }

    #[test]
    fn rejects_malformed_templates() {
        assert!(parse("row-{}").is_err());
        assert!(parse("row-{0").is_err());
        assert!(parse("row}").is_err());
        assert!(parse("row-{a b}").is_err());
    }

    #[test]
    fn finds_characters_outside_the_allowed_set() {
        assert_eq!(invalid_char("todo-list.2_x"), None);
        assert_eq!(invalid_char("Todo"), Some('T'));
        assert_eq!(invalid_char("a b"), Some(' '));
    }
}
