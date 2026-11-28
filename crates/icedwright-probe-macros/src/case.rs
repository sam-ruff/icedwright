//! `PascalCase` to `kebab-case`.

/// Splits before an upper-case letter that follows a lower-case letter or digit, and before
/// the last capital of an acronym followed by lower case, so `HTTPServer` is `http-server`.
pub(crate) fn kebab(ident: &str) -> String {
    let chars: Vec<char> = ident.chars().collect();
    let mut out = String::with_capacity(ident.len() + 4);
    for (i, &c) in chars.iter().enumerate() {
        if c == '_' {
            if !out.is_empty() && !out.ends_with('-') {
                out.push('-');
            }
            continue;
        }
        let previous = i.checked_sub(1).and_then(|p| chars.get(p)).copied();
        let next = chars.get(i + 1).copied();
        let starts_word = c.is_uppercase()
            && previous.is_some_and(|p| {
                p.is_lowercase()
                    || p.is_ascii_digit()
                    || (p.is_uppercase() && next.is_some_and(char::is_lowercase))
            });
        if starts_word && !out.ends_with('-') {
            out.push('-');
        }
        out.extend(c.to_lowercase());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::kebab;

    #[test]
    fn kebab_cases_pascal_names() {
        assert_eq!(kebab("TodoList"), "todo-list");
        assert_eq!(kebab("NewItem"), "new-item");
        assert_eq!(kebab("Save"), "save");
        assert_eq!(kebab("HTTPServer"), "http-server");
        assert_eq!(kebab("Item2Name"), "item2-name");
        assert_eq!(kebab("Snake_Case"), "snake-case");
    }
}
