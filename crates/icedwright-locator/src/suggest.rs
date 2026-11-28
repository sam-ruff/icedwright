//! Locators that find one node, best first, following the ranking in `tooling.md`.

use icedwright_semantics::{NameSource, Node, NodePath, SemanticTree};
use icedwright_types::Role;
use icedwright_types::role::Capabilities;

use crate::engine::resolve_all;
use crate::locator::{
    Locator, Scope, get_by_label, get_by_placeholder, get_by_role_dyn, get_by_test_id, get_by_text,
    get_by_tooltip,
};

/// Which rule produced a suggestion, in ranking order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[non_exhaustive]
pub enum SuggestRule {
    /// A test id.
    TestId,
    /// Role and exact accessible name.
    RoleName,
    /// A label.
    Label,
    /// A placeholder.
    Placeholder,
    /// A tooltip.
    Tooltip,
    /// Unique visible text.
    Text,
    /// Role and name inside the nearest named landmark.
    Scoped,
    /// Role and name with `nth`, which breaks when the order changes.
    Structural,
}

/// A locator that resolves to exactly the node asked about.
#[derive(Debug, Clone, PartialEq)]
pub struct Suggestion {
    /// The locator.
    pub locator: Locator,
    /// The rule that produced it.
    pub rule: SuggestRule,
    /// Set for [`SuggestRule::Structural`].
    pub warning: Option<String>,
}

const LANDMARKS: &[Role] = &[
    Role::Dialog,
    Role::AlertDialog,
    Role::TabPanel,
    Role::Navigation,
    Role::Region,
    Role::List,
    Role::Tree,
    Role::Table,
    Role::Menu,
    Role::Toolbar,
];

/// Whether a name looks generated, so it would change between runs: only digits, a UUID, a
/// long hex hash, or a date or time.
fn looks_generated(name: &str) -> bool {
    let name = name.trim();
    if name.is_empty() {
        return false;
    }
    let digits_only = name.chars().all(|c| c.is_ascii_digit());
    let hex = name.len() > 8 && name.chars().all(|c| c.is_ascii_hexdigit());
    let uuid = name.len() == 36
        && name.char_indices().all(|(i, c)| {
            if matches!(i, 8 | 13 | 18 | 23) {
                c == '-'
            } else {
                c.is_ascii_hexdigit()
            }
        });
    let date_or_time = name.chars().any(|c| c.is_ascii_digit())
        && name
            .chars()
            .all(|c| c.is_ascii_digit() || matches!(c, '-' | ':' | '/' | '.' | ' ' | 'T' | 'Z'));
    digits_only || hex || uuid || date_or_time
}

fn role_and_name(node: &Node) -> Locator {
    let base = get_by_role_dyn(node.role);
    match &node.name {
        Some(name) => base.name(name.as_str()),
        None => base,
    }
}

fn candidates(tree: &SemanticTree, node: &Node) -> Vec<(SuggestRule, Locator)> {
    let mut out = Vec::new();
    if let Some(id) = &node.test_id {
        out.push((SuggestRule::TestId, get_by_test_id(id.as_str())));
    }
    if let Some(name) = node.name.as_deref().filter(|n| !looks_generated(n)) {
        out.push((SuggestRule::RoleName, get_by_role_dyn(node.role).name(name)));
    }
    let caps = node.role.capabilities();
    let input = caps.contains(Capabilities::EDITABLE)
        || caps.contains(Capabilities::CHECKABLE)
        || caps.contains(Capabilities::SELECTABLE)
        || caps.contains(Capabilities::RANGE_VALUE);
    if input
        && let Some(name) = &node.name
        && matches!(
            node.name_source,
            NameSource::LabelledBy | NameSource::LabelFor | NameSource::Annotation
        )
    {
        out.push((SuggestRule::Label, get_by_label(name.as_str())));
    }
    if let Some(placeholder) = &node.placeholder {
        out.push((
            SuggestRule::Placeholder,
            get_by_placeholder(placeholder.as_str()),
        ));
    }
    if let Some(tooltip) = &node.tooltip {
        out.push((SuggestRule::Tooltip, get_by_tooltip(tooltip.as_str())));
    }
    let text = tree.text_content(node.id);
    if !text.is_empty() {
        out.push((SuggestRule::Text, get_by_text(text)));
    }
    let landmark = tree.ancestors(node.id).find_map(|id| {
        let ancestor = tree.get(id)?;
        let named = ancestor.name.is_some() || ancestor.test_id.is_some();
        (LANDMARKS.contains(&ancestor.role) && named).then_some(ancestor)
    });
    if let Some(landmark) = landmark {
        let outer = match &landmark.test_id {
            Some(id) => get_by_test_id(id.as_str()),
            None => role_and_name(landmark),
        };
        out.push((SuggestRule::Scoped, outer.locator(role_and_name(node))));
    }
    out
}

/// Every locator that resolves to exactly the node at `path`, best first. Empty when no node
/// has that path.
#[must_use]
pub fn suggest(tree: &SemanticTree, path: &NodePath) -> Vec<Suggestion> {
    let Some(node) = tree.node_at(path) else {
        return Vec::new();
    };
    let exactly = |locator: &Locator| resolve_all(tree, locator).matches == [node.id];
    let mut kept: Vec<Suggestion> = candidates(tree, node)
        .into_iter()
        .filter(|(_, locator)| exactly(locator))
        .map(|(rule, locator)| Suggestion {
            locator,
            rule,
            warning: None,
        })
        .collect();
    kept.sort_by_key(|s| (s.rule, s.locator.to_string().len()));
    let base = role_and_name(node);
    let position = resolve_all(tree, &base)
        .matches
        .iter()
        .position(|id| *id == node.id);
    if let Some(index) = position {
        let structural = base.nth(index);
        if exactly(&structural) {
            kept.push(Suggestion {
                locator: structural,
                rule: SuggestRule::Structural,
                warning: Some(
                    "breaks when the order changes; give this widget a test id".to_owned(),
                ),
            });
        }
    }
    kept
}

#[cfg(test)]
mod tests {
    use super::looks_generated;

    #[test]
    fn generated_names_are_spotted() {
        for name in [
            "12345",
            "deadbeefcafe",
            "123e4567-e89b-12d3-a456-426614174000",
            "2026-11-27",
            "10:45",
        ] {
            assert!(looks_generated(name), "{name}");
        }
        for name in ["Save", "beef", "Item 3", "Q3 plan"] {
            assert!(!looks_generated(name), "{name}");
        }
    }
}
