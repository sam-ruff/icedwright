//! The tree's model: nodes, which are expanded, which are loading, and their order.

use std::collections::BTreeMap;

use crate::library::{Entry, NodeId};

#[derive(Debug, Clone, PartialEq, Eq)]
enum Children {
    /// A folder that has never been expanded.
    Unloaded,
    Loading,
    Loaded(Vec<NodeId>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Node {
    label: String,
    folder: bool,
    parent: Option<NodeId>,
    expanded: bool,
    children: Children,
}

/// One rendered line of the tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub id: NodeId,
    pub label: String,
    /// From 1 for a root.
    pub level: u16,
    pub folder: bool,
    pub expanded: bool,
    pub busy: bool,
    /// Counted from 1 among its siblings.
    pub position: u32,
    pub siblings: u32,
}

/// What expanding a node asks of the app.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Toggled {
    /// Nothing to fetch.
    Done,
    /// The node's children have to be loaded.
    Load(NodeId),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Outline {
    roots: Vec<NodeId>,
    nodes: BTreeMap<NodeId, Node>,
}

impl Outline {
    /// Replaces every node with these roots.
    pub fn set_roots(&mut self, roots: Vec<Entry>) {
        self.nodes.clear();
        self.roots = self.insert(None, roots);
    }

    fn insert(&mut self, parent: Option<NodeId>, entries: Vec<Entry>) -> Vec<NodeId> {
        entries
            .into_iter()
            .map(|entry| {
                let children = if entry.folder {
                    Children::Unloaded
                } else {
                    Children::Loaded(Vec::new())
                };
                self.nodes.insert(
                    entry.id,
                    Node {
                        label: entry.label,
                        folder: entry.folder,
                        parent,
                        expanded: false,
                        children,
                    },
                );
                entry.id
            })
            .collect()
    }

    #[must_use]
    pub fn label(&self, id: NodeId) -> Option<&str> {
        self.nodes.get(&id).map(|node| node.label.as_str())
    }

    #[must_use]
    pub fn is_folder(&self, id: NodeId) -> bool {
        self.nodes.get(&id).is_some_and(|node| node.folder)
    }

    #[must_use]
    pub fn is_loading(&self, id: NodeId) -> bool {
        self.nodes
            .get(&id)
            .is_some_and(|node| node.children == Children::Loading)
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.roots.is_empty()
    }

    /// Expands a collapsed folder or collapses an expanded one. The first expansion of a
    /// folder marks it as loading and asks for its children.
    pub fn toggle(&mut self, id: NodeId) -> Toggled {
        let Some(node) = self.nodes.get_mut(&id) else {
            return Toggled::Done;
        };
        if !node.folder {
            return Toggled::Done;
        }
        node.expanded = !node.expanded;
        if node.expanded && node.children == Children::Unloaded {
            node.children = Children::Loading;
            return Toggled::Load(id);
        }
        Toggled::Done
    }

    /// Attaches children that arrived for `parent`.
    pub fn attach(&mut self, parent: NodeId, entries: Vec<Entry>) {
        if !self.nodes.contains_key(&parent) {
            return;
        }
        let ids = self.insert(Some(parent), entries);
        if let Some(node) = self.nodes.get_mut(&parent) {
            node.children = Children::Loaded(ids);
        }
    }

    /// A load failed: the folder collapses and loads again when next expanded.
    pub fn load_failed(&mut self, parent: NodeId) {
        let Some(node) = self.nodes.get_mut(&parent) else {
            return;
        };
        node.children = Children::Unloaded;
        node.expanded = false;
    }

    fn siblings_mut(&mut self, parent: Option<NodeId>) -> Option<&mut Vec<NodeId>> {
        let Some(parent) = parent else {
            return Some(&mut self.roots);
        };
        match &mut self.nodes.get_mut(&parent)?.children {
            Children::Loaded(ids) => Some(ids),
            Children::Unloaded | Children::Loading => None,
        }
    }

    /// Moves `dragged` to where `target` is among their shared siblings. Returns whether
    /// anything moved; nodes with different parents stay where they are.
    pub fn reorder(&mut self, dragged: NodeId, target: NodeId) -> bool {
        if dragged == target {
            return false;
        }
        let (Some(from), Some(to)) = (self.nodes.get(&dragged), self.nodes.get(&target)) else {
            return false;
        };
        if from.parent != to.parent {
            return false;
        }
        let parent = from.parent;
        let Some(siblings) = self.siblings_mut(parent) else {
            return false;
        };
        let (Some(from), Some(to)) = (
            siblings.iter().position(|id| *id == dragged),
            siblings.iter().position(|id| *id == target),
        ) else {
            return false;
        };
        let moved = siblings.remove(from);
        siblings.insert(to, moved);
        true
    }

    /// Removes a node and everything under it.
    pub fn remove(&mut self, id: NodeId) {
        let Some(node) = self.nodes.remove(&id) else {
            return;
        };
        if let Some(siblings) = self.siblings_mut(node.parent) {
            siblings.retain(|sibling| *sibling != id);
        }
        if let Children::Loaded(children) = node.children {
            for child in children {
                self.remove(child);
            }
        }
    }

    /// The order of a parent's loaded children, or of the roots.
    #[must_use]
    pub fn order(&self, parent: Option<NodeId>) -> Vec<NodeId> {
        let Some(parent) = parent else {
            return self.roots.clone();
        };
        match self.nodes.get(&parent).map(|node| &node.children) {
            Some(Children::Loaded(ids)) => ids.clone(),
            _ => Vec::new(),
        }
    }

    /// The lines on screen: roots, and the children of expanded nodes, in order.
    #[must_use]
    pub fn lines(&self) -> Vec<Line> {
        let mut lines = Vec::new();
        self.push_lines(&self.roots, 1, &mut lines);
        lines
    }

    fn push_lines(&self, ids: &[NodeId], level: u16, lines: &mut Vec<Line>) {
        let siblings = u32::try_from(ids.len()).unwrap_or(u32::MAX);
        for (index, id) in ids.iter().enumerate() {
            let Some(node) = self.nodes.get(id) else {
                continue;
            };
            lines.push(Line {
                id: *id,
                label: node.label.clone(),
                level,
                folder: node.folder,
                expanded: node.expanded,
                busy: node.children == Children::Loading,
                position: u32::try_from(index + 1).unwrap_or(u32::MAX),
                siblings,
            });
            if !node.expanded {
                continue;
            }
            if let Children::Loaded(children) = &node.children {
                self.push_lines(children, level.saturating_add(1), lines);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn outline() -> Outline {
        let mut outline = Outline::default();
        outline.set_roots(vec![
            Entry::folder(1, "Projects"),
            Entry::document(2, "Readme"),
            Entry::document(3, "Changelog"),
        ]);
        outline
    }

    fn labels(outline: &Outline) -> Vec<String> {
        outline.lines().into_iter().map(|line| line.label).collect()
    }

    #[test]
    fn the_first_expansion_asks_for_children_and_shows_busy() {
        let mut outline = outline();
        assert_eq!(outline.toggle(1), Toggled::Load(1));
        assert!(outline.is_loading(1));
        assert!(outline.lines()[0].busy);
        assert!(outline.lines()[0].expanded);
    }

    #[test]
    fn attached_children_show_one_level_down() {
        let mut outline = outline();
        let _ = outline.toggle(1);
        outline.attach(1, vec![Entry::document(10, "Roadmap")]);
        let lines = outline.lines();
        assert_eq!(lines[1].label, "Roadmap");
        assert_eq!(lines[1].level, 2);
        assert!(!lines[0].busy);
    }

    #[test]
    fn collapsing_and_expanding_again_does_not_reload() {
        let mut outline = outline();
        let _ = outline.toggle(1);
        outline.attach(1, vec![Entry::document(10, "Roadmap")]);
        assert_eq!(outline.toggle(1), Toggled::Done);
        assert_eq!(labels(&outline), ["Projects", "Readme", "Changelog"]);
        assert_eq!(outline.toggle(1), Toggled::Done);
        assert_eq!(labels(&outline).len(), 4);
    }

    #[test]
    fn a_document_does_not_toggle() {
        let mut outline = outline();
        assert_eq!(outline.toggle(2), Toggled::Done);
        assert!(!outline.lines()[1].expanded);
    }

    #[test]
    fn a_failed_load_collapses_and_retries_next_time() {
        let mut outline = outline();
        let _ = outline.toggle(1);
        outline.load_failed(1);
        assert!(!outline.lines()[0].expanded);
        assert_eq!(outline.toggle(1), Toggled::Load(1));
    }

    #[test]
    fn reorder_moves_a_node_to_its_targets_place() {
        let mut outline = outline();
        assert!(outline.reorder(3, 1));
        assert_eq!(labels(&outline), ["Changelog", "Projects", "Readme"]);
        assert!(outline.reorder(3, 2));
        assert_eq!(labels(&outline), ["Projects", "Readme", "Changelog"]);
    }

    #[test]
    fn reorder_refuses_other_parents_and_itself() {
        let mut outline = outline();
        let _ = outline.toggle(1);
        outline.attach(1, vec![Entry::document(10, "Roadmap")]);
        assert!(!outline.reorder(10, 2));
        assert!(!outline.reorder(2, 2));
        assert!(!outline.reorder(99, 2));
        assert_eq!(outline.order(None), [1, 2, 3]);
    }

    #[test]
    fn remove_drops_the_node_and_its_children() {
        let mut outline = outline();
        let _ = outline.toggle(1);
        outline.attach(1, vec![Entry::document(10, "Roadmap")]);
        outline.remove(1);
        assert_eq!(labels(&outline), ["Readme", "Changelog"]);
        assert_eq!(outline.label(10), None);
    }

    #[test]
    fn positions_count_from_one_among_siblings() {
        let lines = outline().lines();
        assert_eq!((lines[2].position, lines[2].siblings), (3, 3));
    }
}
