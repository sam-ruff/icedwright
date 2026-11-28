//! The inspector's decisions: which node is under a point, the locators that find it, and
//! what a typed locator matches. The ranking is `icedwright_locator::suggest`'s.

use std::sync::Arc;

use icedwright_locator::{Locator, Suggestion, resolve_all, suggest};
use icedwright_semantics::{NodeId, SemanticTree};
use icedwright_types::{Point, Rect};

use crate::frame::FrameImage;
use crate::recorder::gesture::findable_at;

/// A running app's tree and frame at one moment.
#[derive(Debug, Clone)]
pub struct Inspection {
    /// The tree.
    pub tree: Arc<SemanticTree>,
    /// The frame, when the app sent one.
    pub frame: Option<FrameImage>,
}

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
    if text.trim().is_empty() {
        return Query::default();
    }
    let locator: Locator = match text.parse() {
        Ok(locator) => locator,
        Err(error) => {
            return Query {
                matches: Vec::new(),
                error: Some(format!("{error}")),
            };
        }
    };
    let matches = resolve_all(tree, &locator)
        .matches
        .iter()
        .filter_map(|id| tree.get(*id).map(|n| n.bounds))
        .collect();
    Query {
        matches,
        error: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::recorder::gesture::tests::tree;

    #[test]
    fn the_node_under_the_pointer_gets_its_role_and_name_first() {
        let tree = tree("", false);
        let picked = pick(&tree, Point::new(230.0, 20.0));
        assert_eq!(
            picked.as_ref().and_then(Picked::recommended).as_deref(),
            Some("get_by_role(role::Button).name(\"Add\")")
        );
        assert!(picked.is_some_and(|p| p.candidates.iter().all(|c| c.matches == 1)));
    }

    #[test]
    fn a_duplicated_name_falls_back_with_a_warning() {
        let tree = tree("", false);
        let picked = pick(&tree, Point::new(320.0, 90.0));
        let first = picked.and_then(|p| p.candidates.into_iter().next());
        assert!(first.is_some_and(|c| c.suggestion.warning.is_some()));
    }

    #[test]
    fn a_typed_selector_highlights_every_match() {
        let tree = tree("", false);
        assert_eq!(
            query(&tree, "role=button[name=\"Delete\"]").matches.len(),
            2
        );
        assert_eq!(query(&tree, "").matches.len(), 0);
        let bad = query(&tree, "role=nonsense");
        assert!(bad.error.is_some(), "{bad:?}");
    }

    #[test]
    fn nothing_under_the_pointer_picks_nothing() {
        assert_eq!(pick(&SemanticTree::default(), Point::new(1.0, 1.0)), None);
    }
}
