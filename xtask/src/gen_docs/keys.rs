//! The key-name table in "Clicking and typing", from the chord grammar's own lists, the
//! same ones `chord!` checks against.

use icedwright_types::input::grammar::{MODIFIER_NAMES, bare_key_names, modifier_named};
use icedwright_types::input::{KeyCode, Modifier, NamedKey};

use super::{Generator, code, table};

/// What a chord may name, each list in the grammar's own order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyNames {
    /// Each modifier's canonical name with every alias the grammar accepts for it.
    pub modifiers: Vec<(&'static str, Vec<&'static str>)>,
    pub bare: Vec<&'static str>,
    /// Named keys that are also modifier names, written `Key(..)`.
    pub wrapped: Vec<&'static str>,
    /// Physical keys, written `Code(..)`.
    pub codes: Vec<&'static str>,
}

impl KeyNames {
    pub fn from_grammar() -> Self {
        let modifiers = Modifier::ALL
            .iter()
            .map(|modifier| {
                let aliases = MODIFIER_NAMES
                    .iter()
                    .filter(|(_, m)| m == modifier)
                    .map(|(alias, _)| *alias)
                    .collect();
                (modifier.name(), aliases)
            })
            .collect();
        Self {
            modifiers,
            bare: bare_key_names().collect(),
            wrapped: NamedKey::ALL
                .iter()
                .map(|key| key.name())
                .filter(|name| modifier_named(name).is_some())
                .collect(),
            codes: KeyCode::ALL.iter().map(|code| code.name()).collect(),
        }
    }
}

#[derive(Debug)]
pub struct KeysGenerator {
    names: KeyNames,
}

impl KeysGenerator {
    pub const PAGE: &str = "site/guides/clicking-and-typing.md";

    pub fn new(names: KeyNames) -> Self {
        Self { names }
    }
}

fn list(names: &[&str], wrap: impl Fn(&str) -> String) -> String {
    names
        .iter()
        .map(|name| code(&wrap(name)))
        .collect::<Vec<_>>()
        .join(", ")
}

impl Generator for KeysGenerator {
    fn name(&self) -> &'static str {
        "keys"
    }

    fn page(&self) -> &str {
        Self::PAGE
    }

    fn render(&self) -> String {
        let modifiers: Vec<Vec<String>> = self
            .names
            .modifiers
            .iter()
            .map(|(name, aliases)| vec![code(name), list(aliases, str::to_owned)])
            .collect();
        let mut out = table(&["Modifier", "Written"], &modifiers);
        out.push('\n');
        let keys = vec![
            vec![
                "Named keys, bare".to_owned(),
                list(&self.names.bare, str::to_owned),
            ],
            vec![
                "Named keys that are also modifiers".to_owned(),
                list(&self.names.wrapped, |name| format!("Key({name})")),
            ],
            vec![
                "Physical keys".to_owned(),
                list(&self.names.codes, |name| format!("Code({name})")),
            ],
        ];
        out.push_str(&table(&["Kind", "Names"], &keys));
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_render_modifiers_then_each_kind_of_key() {
        let names = KeyNames {
            modifiers: vec![
                ("Control", vec!["Ctrl", "Control"]),
                ("Shift", vec!["Shift"]),
            ],
            bare: vec!["Enter", "Tab"],
            wrapped: vec!["Shift"],
            codes: vec!["KeyA", "KeyB"],
        };
        assert_eq!(
            KeysGenerator::new(names).render(),
            "| Modifier | Written |\n|---|---|\n\
             | `Control` | `Ctrl`, `Control` |\n\
             | `Shift` | `Shift` |\n\
             \n\
             | Kind | Names |\n|---|---|\n\
             | Named keys, bare | `Enter`, `Tab` |\n\
             | Named keys that are also modifiers | `Key(Shift)` |\n\
             | Physical keys | `Code(KeyA)`, `Code(KeyB)` |\n"
        );
    }

    #[test]
    fn the_grammar_lists_are_disjoint_and_complete() {
        let names = KeyNames::from_grammar();
        assert_eq!(names.bare.len() + names.wrapped.len(), NamedKey::ALL.len());
        assert!(names.bare.contains(&"Enter"));
        assert!(names.wrapped.contains(&"Shift"));
        assert!(
            names
                .modifiers
                .iter()
                .all(|(_, aliases)| !aliases.is_empty())
        );
    }
}
