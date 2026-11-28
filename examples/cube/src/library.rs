//! Where the tree's nodes and the documents come from.

use std::collections::BTreeMap;

/// A node's id, unique across the library.
pub type NodeId = u32;

/// One node as the library describes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub id: NodeId,
    pub label: String,
    /// A folder has children that load when it is first expanded.
    pub folder: bool,
}

impl Entry {
    #[must_use]
    pub fn folder(id: NodeId, label: impl Into<String>) -> Self {
        Self {
            id,
            label: label.into(),
            folder: true,
        }
    }

    #[must_use]
    pub fn document(id: NodeId, label: impl Into<String>) -> Self {
        Self {
            id,
            label: label.into(),
            folder: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum LibraryError {
    #[error("no node with id {0}")]
    NotFound(NodeId),
    #[error("the library is unavailable")]
    Unavailable,
}

/// The source of the tree and its documents.
#[cfg_attr(test, mockall::automock)]
pub trait Library: Send + Sync {
    /// The children of `parent`, or the roots when `parent` is `None`.
    fn children(&self, parent: Option<NodeId>) -> Result<Vec<Entry>, LibraryError>;

    /// The text of a document.
    fn document(&self, id: NodeId) -> Result<String, LibraryError>;
}

icedwright_probe::task_name! {
    pub LoadRoots: Result<Vec<Entry>, LibraryError>;
    pub LoadChildren: Result<Vec<Entry>, LibraryError>;
    pub LoadDocument: Result<String, LibraryError>;
}

/// A library held in memory.
#[derive(Debug, Clone, Default)]
pub struct InMemoryLibrary {
    roots: Vec<Entry>,
    children: BTreeMap<NodeId, Vec<Entry>>,
    documents: BTreeMap<NodeId, String>,
}

impl InMemoryLibrary {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a root node.
    #[must_use]
    pub fn root(mut self, entry: Entry) -> Self {
        self.roots.push(entry);
        self
    }

    /// Adds a child under `parent`.
    #[must_use]
    pub fn child(mut self, parent: NodeId, entry: Entry) -> Self {
        self.children.entry(parent).or_default().push(entry);
        self
    }

    /// Sets the text of a document.
    #[must_use]
    pub fn text(mut self, id: NodeId, body: impl Into<String>) -> Self {
        self.documents.insert(id, body.into());
        self
    }

    /// A small workspace of projects and notes.
    #[must_use]
    pub fn sample() -> Self {
        Self::new()
            .root(Entry::folder(1, "Projects"))
            .root(Entry::folder(2, "Notes"))
            .root(Entry::document(3, "Readme"))
            .root(Entry::document(4, "Changelog"))
            .child(1, Entry::document(10, "Roadmap"))
            .child(1, Entry::document(11, "Budget"))
            .child(1, Entry::folder(12, "Drafts"))
            .child(12, Entry::document(20, "Launch plan"))
            .child(2, Entry::document(30, "Meeting notes"))
            .child(2, Entry::document(31, "Ideas"))
            .text(3, "Welcome to the library. Open a document from the tree.")
            .text(4, "Version one shipped the tree, the tabs and the palette.")
            .text(10, "The roadmap lists what ships this quarter.")
            .text(11, "The budget covers hosting and design work.")
            .text(20, "The launch plan is still a draft.")
            .text(30, "Notes from the weekly meeting.")
            .text(31, "Ideas worth trying next.")
    }
}

impl Library for InMemoryLibrary {
    fn children(&self, parent: Option<NodeId>) -> Result<Vec<Entry>, LibraryError> {
        let Some(parent) = parent else {
            return Ok(self.roots.clone());
        };
        Ok(self.children.get(&parent).cloned().unwrap_or_default())
    }

    fn document(&self, id: NodeId) -> Result<String, LibraryError> {
        self.documents
            .get(&id)
            .cloned()
            .ok_or(LibraryError::NotFound(id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roots_and_children_come_from_the_sample() {
        let library = InMemoryLibrary::sample();
        let roots = library.children(None).unwrap();
        assert_eq!(roots.len(), 4);
        assert!(roots[0].folder);
        let drafts = library.children(Some(12)).unwrap();
        assert_eq!(drafts, vec![Entry::document(20, "Launch plan")]);
        assert!(library.children(Some(3)).unwrap().is_empty());
    }

    #[test]
    fn a_missing_document_is_not_found() {
        let library = InMemoryLibrary::sample();
        assert_eq!(library.document(999), Err(LibraryError::NotFound(999)));
        assert!(library.document(10).unwrap().contains("roadmap"));
    }

    #[test]
    fn task_names_carry_the_module_path() {
        use icedwright_probe::TaskName;
        assert_eq!(LoadChildren::NAME, "cube::library::LoadChildren");
        assert_eq!(LoadRoots::NAME, "cube::library::LoadRoots");
    }
}
