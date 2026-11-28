//! `upstream.toml`, the state of each change icedwright has asked of iced and iced-cube, and
//! the ids `docs/plan/upstream.md` gives them.

use std::collections::BTreeSet;

use serde::Deserialize;

use crate::error::{Error, Result};
use crate::tree::Tree;

pub const UPSTREAM_TOML: &str = "upstream.toml";
pub const UPSTREAM_MD: &str = "docs/plan/upstream.md";

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Upstream {
    #[serde(rename = "change", default)]
    pub changes: Vec<Change>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Change {
    pub id: String,
    pub title: String,
    pub repository: String,
    /// The issue or pull request, once one exists.
    #[serde(default)]
    pub upstream: String,
    pub state: State,
    pub before: String,
    pub after: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    Proposed,
    Open,
    Merged,
    Released,
}

impl State {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Proposed => "proposed",
            Self::Open => "open",
            Self::Merged => "merged",
            Self::Released => "released",
        }
    }
}

impl Upstream {
    pub fn parse(text: &str) -> Result<Self> {
        let upstream: Self =
            toml::from_str(text).map_err(|e| Error::new(format!("{UPSTREAM_TOML}: {e}")))?;
        let mut ids = BTreeSet::new();
        for change in &upstream.changes {
            if !ids.insert(change.id.as_str()) {
                return Err(Error::new(format!(
                    "{UPSTREAM_TOML}: id `{}` appears twice",
                    change.id
                )));
            }
        }
        Ok(upstream)
    }

    pub fn load(tree: &dyn Tree) -> Result<Self> {
        Self::parse(&tree.read(UPSTREAM_TOML)?)
    }

    pub fn ids(&self) -> BTreeSet<String> {
        self.changes
            .iter()
            .map(|change| change.id.clone())
            .collect()
    }
}

/// The ids in the numbered table at the top of `upstream.md`: rows shaped `| 3 | `clock` | ...`.
pub fn plan_ids(markdown: &str) -> BTreeSet<String> {
    markdown
        .lines()
        .filter_map(|line| {
            let mut cells = line.trim().strip_prefix('|')?.split('|').map(str::trim);
            let number = cells.next()?;
            let id = cells.next()?;
            if number.is_empty() || !number.chars().all(|c| c.is_ascii_digit()) {
                return None;
            }
            Some(id.strip_prefix('`')?.strip_suffix('`')?.to_owned())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plan_ids_come_from_numbered_rows_only() {
        let md = "| # | Id | Change |\n|---|---|---|\n| 1 | `clock` | a clock |\n| 2 | `track-caller` | x |\n\n| Id | Repository |\n| `clock` | iced |\n";
        let ids: Vec<String> = plan_ids(md).into_iter().collect();
        assert_eq!(ids, ["clock", "track-caller"]);
    }

    #[test]
    fn duplicate_ids_and_unknown_states_are_errors() {
        let change = "[[change]]\nid = \"clock\"\ntitle = \"t\"\nrepository = \"iced\"\nstate = \"proposed\"\nbefore = \"b\"\nafter = \"a\"\n";
        assert!(Upstream::parse(change).is_ok());
        assert!(Upstream::parse(&format!("{change}{change}")).is_err());
        assert!(Upstream::parse(&change.replace("proposed", "pending")).is_err());
    }
}
