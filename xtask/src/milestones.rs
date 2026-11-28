//! The site's milestone list and navigation source: `site/milestones.toml` and `site/nav.toml`.

use std::collections::BTreeSet;

use serde::Deserialize;

use crate::error::{Error, Result};
use crate::tree::Tree;

pub const MILESTONES: &str = "site/milestones.toml";
pub const NAV: &str = "site/nav.toml";

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Milestones {
    /// Every milestone, in roadmap order, by its roadmap heading.
    pub order: Vec<String>,
    /// Milestones that have shipped. Their pages are built, and each must exist.
    #[serde(default)]
    pub shipped: Vec<String>,
    /// Milestones whose existing pages are built before they ship, so they can be checked.
    #[serde(default)]
    pub preview: Vec<String>,
}

impl Milestones {
    pub fn parse(text: &str) -> Result<Self> {
        let milestones: Self =
            toml::from_str(text).map_err(|e| Error::new(format!("{MILESTONES}: {e}")))?;
        for name in milestones.shipped.iter().chain(&milestones.preview) {
            if !milestones.order.contains(name) {
                return Err(Error::new(format!(
                    "{MILESTONES}: `{name}` is not in `order`"
                )));
            }
        }
        Ok(milestones)
    }

    pub fn load(tree: &dyn Tree) -> Result<Self> {
        Self::parse(&tree.read(MILESTONES)?)
    }

    pub fn is_shipped(&self, milestone: &str) -> bool {
        self.shipped.iter().any(|name| name == milestone)
    }

    pub fn is_built(&self, milestone: &str) -> bool {
        self.is_shipped(milestone) || self.preview.iter().any(|name| name == milestone)
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Nav {
    #[serde(rename = "page", default)]
    pub pages: Vec<NavEntry>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NavEntry {
    pub group: String,
    pub title: String,
    /// The page source, relative to `site/`.
    pub file: Option<String>,
    /// An external link, for entries such as the changelog that are not pages.
    pub url: Option<String>,
    pub milestone: String,
}

impl Nav {
    pub fn parse(text: &str, milestones: &Milestones) -> Result<Self> {
        let nav: Self = toml::from_str(text).map_err(|e| Error::new(format!("{NAV}: {e}")))?;
        let mut files = BTreeSet::new();
        for entry in &nav.pages {
            if entry.file.is_some() == entry.url.is_some() {
                return Err(Error::new(format!(
                    "{NAV}: `{}` needs exactly one of `file` and `url`",
                    entry.title
                )));
            }
            if !milestones.order.contains(&entry.milestone) {
                return Err(Error::new(format!(
                    "{NAV}: `{}` names milestone `{}`, which is not in {MILESTONES}",
                    entry.title, entry.milestone
                )));
            }
            if let Some(file) = &entry.file
                && !files.insert(file.clone())
            {
                return Err(Error::new(format!("{NAV}: `{file}` appears twice")));
            }
        }
        Ok(nav)
    }

    pub fn load(tree: &dyn Tree, milestones: &Milestones) -> Result<Self> {
        Self::parse(&tree.read(NAV)?, milestones)
    }

    pub fn entry_for(&self, file: &str) -> Option<&NavEntry> {
        self.pages
            .iter()
            .find(|entry| entry.file.as_deref() == Some(file))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn milestones() -> Milestones {
        Milestones::parse("order = [\"Core\", \"Tasks\"]\nshipped = [\"Core\"]\n").unwrap()
    }

    #[test]
    fn shipped_and_preview_milestones_are_built() {
        let m = Milestones::parse("order = [\"Core\", \"Tasks\", \"Later\"]\nshipped = [\"Core\"]\npreview = [\"Tasks\"]\n").unwrap();
        assert!(m.is_built("Core") && m.is_shipped("Core"));
        assert!(m.is_built("Tasks") && !m.is_shipped("Tasks"));
        assert!(!m.is_built("Later"));
    }

    #[test]
    fn an_unknown_shipped_milestone_is_an_error() {
        assert!(Milestones::parse("order = [\"Core\"]\nshipped = [\"Snapshots\"]\n").is_err());
    }

    #[test]
    fn nav_entries_need_one_target_and_a_known_milestone() {
        let both = "[[page]]\ngroup = \"G\"\ntitle = \"T\"\nfile = \"a.md\"\nurl = \"https://x\"\nmilestone = \"Core\"\n";
        assert!(Nav::parse(both, &milestones()).is_err());
        let unknown =
            "[[page]]\ngroup = \"G\"\ntitle = \"T\"\nfile = \"a.md\"\nmilestone = \"Never\"\n";
        assert!(Nav::parse(unknown, &milestones()).is_err());
        let twice = "[[page]]\ngroup = \"G\"\ntitle = \"A\"\nfile = \"a.md\"\nmilestone = \"Core\"\n[[page]]\ngroup = \"G\"\ntitle = \"B\"\nfile = \"a.md\"\nmilestone = \"Core\"\n";
        assert!(Nav::parse(twice, &milestones()).is_err());
    }
}
