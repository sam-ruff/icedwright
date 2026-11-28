//! The draft file, written when the main window closes with unsaved changes and restored at
//! the next launch, and Markdown files read for import.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

pub const DRAFT_FILE: &str = "draft.json";

/// An unsaved note.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Draft {
    pub note_id: String,
    pub title: String,
    pub body: String,
}

pub fn path(data_dir: &Path) -> PathBuf {
    data_dir.join(DRAFT_FILE)
}

/// The draft left by the last run. A missing or unreadable file is no draft.
pub async fn load(data_dir: PathBuf) -> Option<Draft> {
    let bytes = tokio::fs::read(path(&data_dir)).await.ok()?;
    serde_json::from_slice(&bytes).ok()
}

/// Writes `draft`, or removes the file when there is nothing unsaved.
pub async fn store(data_dir: PathBuf, draft: Option<Draft>) -> Result<(), String> {
    let file = path(&data_dir);
    let Some(draft) = draft else {
        return match tokio::fs::remove_file(&file).await {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error.to_string()),
            _ => Ok(()),
        };
    };
    let bytes = serde_json::to_vec_pretty(&draft).map_err(|error| error.to_string())?;
    tokio::fs::create_dir_all(&data_dir)
        .await
        .map_err(|error| error.to_string())?;
    tokio::fs::write(&file, bytes)
        .await
        .map_err(|error| error.to_string())
}

/// A Markdown file ready to become a note.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Imported {
    pub id: String,
    pub title: String,
    pub body: String,
}

/// Reads a Markdown file. Its title is its first `# ` heading, or the file name.
pub async fn import(file: PathBuf) -> Result<Imported, String> {
    let body = tokio::fs::read_to_string(&file)
        .await
        .map_err(|error| format!("{}: {error}", file.display()))?;
    let stem = file
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("imported")
        .to_owned();
    Ok(imported(&stem, body))
}

fn imported(stem: &str, body: String) -> Imported {
    let heading = body
        .lines()
        .find_map(|line| line.strip_prefix("# "))
        .map(str::trim)
        .filter(|heading| !heading.is_empty());
    Imported {
        id: format!("import-{stem}"),
        title: heading.unwrap_or(stem).to_owned(),
        body,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draft() -> Draft {
        Draft {
            note_id: "n1".to_owned(),
            title: "Garden plan".to_owned(),
            body: "Dig the beds. Then water.".to_owned(),
        }
    }

    #[tokio::test]
    async fn a_stored_draft_loads_back() {
        let dir = tempfile::tempdir().unwrap();
        store(dir.path().to_owned(), Some(draft())).await.unwrap();
        assert_eq!(load(dir.path().to_owned()).await, Some(draft()));
    }

    #[tokio::test]
    async fn storing_nothing_removes_the_draft() {
        let dir = tempfile::tempdir().unwrap();
        store(dir.path().to_owned(), Some(draft())).await.unwrap();
        store(dir.path().to_owned(), None).await.unwrap();
        assert_eq!(load(dir.path().to_owned()).await, None);
        store(dir.path().to_owned(), None).await.unwrap();
    }

    #[tokio::test]
    async fn a_damaged_draft_is_no_draft() {
        let dir = tempfile::tempdir().unwrap();
        tokio::fs::write(path(dir.path()), b"{").await.unwrap();
        assert_eq!(load(dir.path().to_owned()).await, None);
    }

    #[test]
    fn the_first_heading_is_the_title() {
        let note = imported("plan", "Intro\n# Vegetables \nCarrots".to_owned());
        assert_eq!(note.title, "Vegetables");
        assert_eq!(note.id, "import-plan");
    }

    #[test]
    fn without_a_heading_the_file_name_is_the_title() {
        assert_eq!(imported("plan", "Carrots".to_owned()).title, "plan");
    }

    #[tokio::test]
    async fn a_missing_file_names_itself_in_the_error() {
        let dir = tempfile::tempdir().unwrap();
        let error = import(dir.path().join("gone.md")).await.unwrap_err();
        assert!(error.contains("gone.md"));
    }
}
