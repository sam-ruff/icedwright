//! The locator picker's decisions: which node is under a point, the locators that find it,
//! and what a typed locator matches. The ranking is `icedwright_locator::suggest`'s.

use icedwright_locator::{Locator, Suggestion, resolve_all, suggest};
use icedwright_semantics::{NodeId, SemanticTree};
use icedwright_types::{Point, Rect, Role};

/// One locator for a picked node.
#[derive(Debug, Clone, PartialEq)]
pub struct Candidate {
    /// The suggestion.
    pub suggestion: Suggestion,
    /// How many nodes it matches in the tree it was made from.
    pub matches: usize,
}

/// A node and every locator that finds exactly it, best first.
#[derive(Debug, Clone, PartialEq)]
pub struct Picked {
    /// The node.
    pub node: NodeId,
    /// Its bounds, for the outline.
    pub bounds: Rect,
    /// Its path, printed.
    pub path: String,
    /// Recommended first, then the alternatives.
    pub candidates: Vec<Candidate>,
}

impl Picked {
    /// The recommended locator, printed as Rust.
    #[must_use]
    pub fn recommended(&self) -> Option<String> {
        self.candidates
            .first()
            .map(|c| c.suggestion.locator.to_rust_string(""))
    }
}

/// The node `id` of `tree` with its locators.
#[must_use]
pub fn picked(tree: &SemanticTree, id: NodeId) -> Option<Picked> {
    let node = tree.get(id)?;
    let candidates = suggest(tree, &node.path)
        .into_iter()
        .map(|suggestion| Candidate {
            matches: suggestion.locator.count(tree),
            suggestion,
        })
        .collect();
    Some(Picked {
        node: id,
        bounds: node.bounds,
        path: node.path.to_string(),
        candidates,
    })
}

/// The node under `point` that a locator can name, with its locators.
#[must_use]
pub fn pick(tree: &SemanticTree, point: Point) -> Option<Picked> {
    let (id, _) = findable_at(tree, point)?;
    picked(tree, id)
}

/// The node drawn on top at `point` in the first window, as `SemanticTree::hit_test` finds it
/// but passing over unnamed generics: a `stack` layer that spans the window is one, and
/// would otherwise hide everything under it.
fn hit(tree: &SemanticTree, point: Point) -> Option<NodeId> {
    let window = tree.get(*tree.roots().first()?)?.window;
    tree.iter()
        .filter(|n| n.window == window && !n.states.hidden && !n.ignored)
        .filter(|n| n.visible_bounds.is_some_and(|b| b.contains(point)))
        .max_by_key(|n| (n.layer, n.order))
        .map(|n| n.id)
}

/// The node to name for `point`, with its recommended locator: the hit node, or its nearest
/// interactive ancestor, or failing that the nearest one a locator can find, since unnamed
/// generics share their parent's path.
#[must_use]
pub fn findable_at(tree: &SemanticTree, point: Point) -> Option<(NodeId, Option<Suggestion>)> {
    let hit = hit(tree, point)?;
    let candidates: Vec<NodeId> = std::iter::once(hit)
        .chain(tree.ancestors(hit))
        .filter(|id| {
            tree.get(*id)
                .is_some_and(|n| !n.ignored && n.role != Role::Window)
        })
        .collect();
    let interactive = candidates
        .iter()
        .copied()
        .find(|id| tree.get(*id).is_some_and(|n| n.role.is_interactive()));
    let chosen = match interactive {
        Some(id) => Some(id),
        None => candidates.iter().copied().find(|id| {
            tree.get(*id)
                .is_some_and(|n| !suggest(tree, &n.path).is_empty())
        }),
    }
    .or_else(|| candidates.first().copied())?;
    let suggestion = tree
        .get(chosen)
        .and_then(|n| suggest(tree, &n.path).into_iter().next());
    Some((chosen, suggestion))
}

/// What a typed locator matches.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Query {
    /// The matching nodes' bounds.
    pub matches: Vec<Rect>,
    /// Why the text does not parse.
    pub error: Option<String>,
}

/// Parses `text` as a selector and resolves it against `tree`.
#[must_use]
pub fn query(tree: &SemanticTree, text: &str) -> Query {
    query_nodes(tree, text).map_or_else(
        |error| Query {
            matches: Vec::new(),
            error: Some(error),
        },
        |ids| Query {
            matches: ids
                .iter()
                .filter_map(|id| tree.get(*id).map(|n| n.bounds))
                .collect(),
            error: None,
        },
    )
}

/// The nodes a typed selector matches in `tree`, in tree order, or why it does not parse.
/// Blank text matches nothing.
pub fn query_nodes(tree: &SemanticTree, text: &str) -> Result<Vec<NodeId>, String> {
    if text.trim().is_empty() {
        return Ok(Vec::new());
    }
    let locator: Locator = text.parse().map_err(|error| format!("{error}"))?;
    Ok(resolve_all(tree, &locator).matches)
}

#[cfg(test)]
pub(crate) mod tests {
    use std::sync::Arc;

    use icedwright_semantics::TreeBuilder;
    use icedwright_types::role;

    use super::*;

    pub(crate) fn tree() -> Arc<SemanticTree> {
        let builder = TreeBuilder::window("Todo")
            .size(400.0, 300.0)
            .child(role::TextBox, "New todo", |t| {
                t.value("").bounds(10.0, 10.0, 200.0, 24.0)
            })
            .child(role::Button, "Add", |b| b.bounds(220.0, 10.0, 60.0, 24.0))
            .child(role::CheckBox, "Buy milk", |c| {
                c.checked(false).bounds(10.0, 50.0, 120.0, 20.0)
            })
            .child(role::Button, "Delete", |b| {
                b.bounds(300.0, 50.0, 60.0, 20.0)
            })
            .child(role::Button, "Delete", |b| {
                b.bounds(300.0, 80.0, 60.0, 20.0)
            });
        Arc::new(builder.build())
    }

    #[test]
    fn the_node_under_the_pointer_gets_its_role_and_name_first() {
        let tree = tree();
        let picked = pick(&tree, Point::new(230.0, 20.0));
        assert_eq!(
            picked.as_ref().and_then(Picked::recommended).as_deref(),
            Some("get_by_role(role::Button).name(\"Add\")")
        );
        assert!(picked.is_some_and(|p| p.candidates.iter().all(|c| c.matches == 1)));
    }

    #[test]
    fn a_duplicated_name_falls_back_with_a_warning() {
        let tree = tree();
        let picked = pick(&tree, Point::new(320.0, 90.0));
        let first = picked.and_then(|p| p.candidates.into_iter().next());
        assert!(first.is_some_and(|c| c.suggestion.warning.is_some()));
    }

    #[test]
    fn a_typed_selector_finds_every_match() {
        let tree = tree();
        assert_eq!(
            query(&tree, "role=button[name=\"Delete\"]").matches.len(),
            2
        );
        assert_eq!(query(&tree, "").matches.len(), 0);
        let bad = query(&tree, "role=nonsense");
        assert!(bad.error.is_some(), "{bad:?}");
        assert!(query_nodes(&tree, "role=nonsense").is_err());
    }

    #[test]
    fn nothing_under_the_pointer_picks_nothing() {
        assert_eq!(pick(&SemanticTree::default(), Point::new(1.0, 1.0)), None);
    }
}
