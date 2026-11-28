//! Where the list is kept: a [`Store`] trait, a file-backed store and an in-memory one.

use std::fmt;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use serde::{Deserialize, Serialize};

icedwright_probe::task_name! {
    /// Loads the list from the store.
    pub LoadTodos: Result<Vec<Item>, StoreError>;
    /// Writes the list to the store.
    pub SaveTodos: Result<(), StoreError>;
}

/// An item's stable id.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ItemId(pub u32);

impl fmt::Display for ItemId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// One thing to do.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Item {
    /// Its id.
    pub id: ItemId,
    /// What to do.
    pub title: String,
    /// Whether it is done.
    pub done: bool,
}

impl Item {
    /// An open item.
    #[must_use]
    pub fn new(id: u32, title: impl Into<String>) -> Self {
        Self {
            id: ItemId(id),
            title: title.into(),
            done: false,
        }
    }
}

/// Why the store could not load or save.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum StoreError {
    /// Reading or writing failed.
    #[error("could not reach the store: {0}")]
    Io(String),
    /// The stored list could not be read back.
    #[error("the stored list is damaged: {0}")]
    Format(String),
}

/// Somewhere the list is kept.
#[cfg_attr(test, mockall::automock)]
pub trait Store: Send + Sync {
    /// The stored list, empty when nothing has been saved yet.
    ///
    /// # Errors
    ///
    /// When the store cannot be read or holds something that is not a list.
    fn load(&self) -> Result<Vec<Item>, StoreError>;

    /// Replaces the stored list.
    ///
    /// # Errors
    ///
    /// When the store cannot be written.
    fn save(&self, items: &[Item]) -> Result<(), StoreError>;
}

/// A store writing `todos.json` in a directory.
#[derive(Debug, Clone)]
pub struct FileStore {
    path: PathBuf,
}

impl FileStore {
    /// The file name inside the directory.
    pub const FILE: &'static str = "todos.json";

    /// A store in `dir`, which must exist.
    #[must_use]
    pub fn new(dir: impl AsRef<Path>) -> Self {
        Self {
            path: dir.as_ref().join(Self::FILE),
        }
    }

    /// The file it reads and writes.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Store for FileStore {
    fn load(&self) -> Result<Vec<Item>, StoreError> {
        let text = match fs::read_to_string(&self.path) {
            Ok(text) => text,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(StoreError::Io(error.to_string())),
        };
        serde_json::from_str(&text).map_err(|error| StoreError::Format(error.to_string()))
    }

    fn save(&self, items: &[Item]) -> Result<(), StoreError> {
        let text = serde_json::to_string_pretty(items)
            .map_err(|error| StoreError::Format(error.to_string()))?;
        fs::write(&self.path, text).map_err(|error| StoreError::Io(error.to_string()))
    }
}

/// A store in memory, for tests and demos.
#[derive(Debug, Default)]
pub struct MemoryStore {
    items: Mutex<Vec<Item>>,
}

impl MemoryStore {
    /// A store holding `items`.
    #[must_use]
    pub fn new(items: Vec<Item>) -> Self {
        Self {
            items: Mutex::new(items),
        }
    }

    /// A store holding one open item per title, with ids from 1.
    #[must_use]
    pub fn with_titles<'a>(titles: impl IntoIterator<Item = &'a str>) -> Self {
        Self::new(
            titles
                .into_iter()
                .zip(1..)
                .map(|(title, id)| Item::new(id, title))
                .collect(),
        )
    }

    /// What it holds now.
    #[must_use]
    pub fn items(&self) -> Vec<Item> {
        self.items
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

impl Store for MemoryStore {
    fn load(&self) -> Result<Vec<Item>, StoreError> {
        Ok(self.items())
    }

    fn save(&self, items: &[Item]) -> Result<(), StoreError> {
        *self.items.lock().unwrap_or_else(PoisonError::into_inner) = items.to_vec();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_store_with_no_file_loads_nothing() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(FileStore::new(dir.path()).load(), Ok(Vec::new()));
    }

    #[test]
    fn a_file_store_reads_back_what_it_saved() {
        let dir = tempfile::tempdir().unwrap();
        let store = FileStore::new(dir.path());
        let mut done = Item::new(2, "Sow the leeks");
        done.done = true;
        let items = vec![Item::new(1, "Water the beans"), done];
        store.save(&items).unwrap();
        assert_eq!(store.load(), Ok(items));
        assert!(store.path().ends_with(FileStore::FILE));
    }

    #[test]
    fn a_damaged_file_is_a_format_error() {
        let dir = tempfile::tempdir().unwrap();
        let store = FileStore::new(dir.path());
        fs::write(store.path(), "not json").unwrap();
        assert!(matches!(store.load(), Err(StoreError::Format(_))));
    }

    #[test]
    fn a_missing_directory_is_an_io_error_on_save() {
        let dir = tempfile::tempdir().unwrap();
        let store = FileStore::new(dir.path().join("missing"));
        assert!(matches!(store.save(&[]), Err(StoreError::Io(_))));
    }

    #[test]
    fn a_memory_store_numbers_titles_from_one() {
        let store = MemoryStore::with_titles(["a", "b"]);
        let ids: Vec<_> = store.items().iter().map(|item| item.id).collect();
        assert_eq!(ids, vec![ItemId(1), ItemId(2)]);
    }

    #[test]
    fn task_names_carry_the_module_path() {
        use icedwright_probe::TaskName;
        assert_eq!(LoadTodos::NAME, "todo::store::LoadTodos");
        assert_eq!(SaveTodos::NAME, "todo::store::SaveTodos");
    }
}
