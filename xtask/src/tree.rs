//! Repository access behind a trait, so every check runs against an in-memory tree in tests.
//! Paths are relative to the repository root and always use forward slashes.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

pub trait Tree {
    fn read_bytes(&self, path: &str) -> io::Result<Vec<u8>>;

    /// Every file under `root`, sorted. A missing root gives an empty list.
    fn walk(&self, root: &str) -> io::Result<Vec<String>>;

    fn is_file(&self, path: &str) -> bool;

    fn read(&self, path: &str) -> io::Result<String> {
        String::from_utf8(self.read_bytes(path)?)
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, format!("{path} is not UTF-8")))
    }
}

/// Directories no check looks inside.
const SKIPPED_DIRS: &[&str] = &["target", "node_modules", ".git", "site-build", ".venv"];

#[derive(Debug)]
pub struct DiskTree {
    root: PathBuf,
}

impl DiskTree {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn absolute(&self, path: &str) -> PathBuf {
        self.root.join(path)
    }

    pub fn write(&self, path: &str, contents: &str) -> io::Result<()> {
        let full = self.absolute(path);
        if let Some(parent) = full.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(full, contents)
    }

    fn walk_into(&self, dir: &Path, relative: &str, out: &mut Vec<String>) -> io::Result<()> {
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().into_owned();
            let child = join(relative, &name);
            let kind = entry.file_type()?;
            if kind.is_dir() {
                if SKIPPED_DIRS.contains(&name.as_str()) {
                    continue;
                }
                self.walk_into(&entry.path(), &child, out)?;
            } else if kind.is_file() {
                out.push(child);
            }
        }
        Ok(())
    }
}

impl Tree for DiskTree {
    fn read_bytes(&self, path: &str) -> io::Result<Vec<u8>> {
        fs::read(self.absolute(path))
    }

    fn walk(&self, root: &str) -> io::Result<Vec<String>> {
        let dir = self.absolute(root);
        if !dir.is_dir() {
            return Ok(Vec::new());
        }
        let mut out = Vec::new();
        self.walk_into(&dir, root.trim_end_matches('/'), &mut out)?;
        out.sort();
        Ok(out)
    }

    fn is_file(&self, path: &str) -> bool {
        self.absolute(path).is_file()
    }
}

/// Joins two repository paths with a forward slash.
pub fn join(dir: &str, name: &str) -> String {
    if dir.is_empty() || dir == "." {
        return name.to_owned();
    }
    format!("{}/{}", dir.trim_end_matches('/'), name)
}

/// The directory part of a path, or an empty string at the root.
pub fn parent(path: &str) -> &str {
    path.rfind('/').map_or("", |index| &path[..index])
}

/// Resolves `.` and `..` components. Returns `None` for a path that climbs above its root.
pub fn normalise(path: &str) -> Option<String> {
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            other => parts.push(other),
        }
    }
    Some(parts.join("/"))
}

#[cfg(test)]
pub mod memory {
    use super::Tree;
    use std::collections::BTreeMap;
    use std::io;

    #[derive(Debug, Default, Clone)]
    pub struct MemTree {
        files: BTreeMap<String, Vec<u8>>,
    }

    impl MemTree {
        pub fn new(files: &[(&str, &str)]) -> Self {
            let mut tree = Self::default();
            for (path, contents) in files {
                tree.insert(path, contents);
            }
            tree
        }

        pub fn insert(&mut self, path: &str, contents: &str) {
            self.files
                .insert(path.to_owned(), contents.as_bytes().to_vec());
        }
    }

    impl Tree for MemTree {
        fn read_bytes(&self, path: &str) -> io::Result<Vec<u8>> {
            self.files
                .get(path)
                .cloned()
                .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, path.to_owned()))
        }

        fn walk(&self, root: &str) -> io::Result<Vec<String>> {
            let prefix = format!("{}/", root.trim_end_matches('/'));
            Ok(self
                .files
                .keys()
                .filter(|path| root.is_empty() || path.starts_with(&prefix))
                .cloned()
                .collect())
        }

        fn is_file(&self, path: &str) -> bool {
            self.files.contains_key(path)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalise_resolves_parent_components() {
        assert_eq!(
            normalise("guides/../status.md").as_deref(),
            Some("status.md")
        );
        assert_eq!(normalise("./a/./b.md").as_deref(), Some("a/b.md"));
        assert_eq!(normalise("../outside.md"), None);
    }

    #[test]
    fn path_helpers_use_forward_slashes() {
        assert_eq!(join("site", "index.md"), "site/index.md");
        assert_eq!(join("", "index.md"), "index.md");
        assert_eq!(parent("site/guides/time.md"), "site/guides");
        assert_eq!(parent("index.md"), "");
    }
}
