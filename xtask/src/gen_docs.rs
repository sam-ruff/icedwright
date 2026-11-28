//! `cargo xtask gen-docs`: the generators that write tables mirroring data elsewhere in the
//! repository. Each writes only between its markers on one page.

mod audit;
mod env;
mod errors;
mod keys;
mod matchers;
mod mcp;
mod roles;

use std::collections::BTreeSet;

use crate::error::{Error, Result};
use crate::markers::{self, Style};
use crate::milestones::{Milestones, Nav};
use crate::tree::{self, DiskTree, Tree};
use crate::upstream::{Change, Upstream};

pub trait Generator {
    fn name(&self) -> &'static str;
    /// The page it writes, relative to the repository root.
    fn page(&self) -> &str;
    /// The text between the page's markers.
    fn render(&self) -> String;
}

/// Files that live under `site/` but are inputs to the build rather than pages.
const NEVER_PUBLISHED: &[&str] = &["hooks/", "*.toml"];

/// The navigation inputs: `site/nav.toml`, `site/milestones.toml` and the page files that exist.
/// Built milestones' pages appear once their file exists; every page of a milestone that is
/// not built is excluded, so Zensical neither builds nor indexes it.
#[derive(Debug, Clone)]
pub struct SiteNav {
    nav: Nav,
    milestones: Milestones,
    existing: BTreeSet<String>,
}

/// A nav entry that will be built: its title, its target, and whether that target is a page.
struct Built<'a> {
    title: &'a str,
    target: &'a str,
    is_page: bool,
}

impl SiteNav {
    pub fn new(nav: Nav, milestones: Milestones, existing: BTreeSet<String>) -> Self {
        Self {
            nav,
            milestones,
            existing,
        }
    }

    /// Built entries grouped in nav order, and the page files to exclude.
    fn select(&self) -> (Vec<(&str, Vec<Built<'_>>)>, Vec<&str>) {
        let mut groups: Vec<(&str, Vec<Built<'_>>)> = Vec::new();
        let mut excluded = Vec::new();
        for entry in &self.nav.pages {
            let built = self.milestones.is_built(&entry.milestone);
            let item = match (&entry.file, &entry.url) {
                (Some(file), _) if !built => {
                    excluded.push(file.as_str());
                    continue;
                }
                (Some(file), _) if !self.existing.contains(file) => continue,
                (Some(file), _) => Built {
                    title: &entry.title,
                    target: file,
                    is_page: true,
                },
                (None, Some(url)) if built => Built {
                    title: &entry.title,
                    target: url,
                    is_page: false,
                },
                _ => continue,
            };
            match groups.iter_mut().find(|(name, _)| *name == entry.group) {
                Some((_, items)) => items.push(item),
                None => groups.push((&entry.group, vec![item])),
            }
        }
        (groups, excluded)
    }
}

/// The `nav` array and `exclude_docs` block in `zensical.toml`.
#[derive(Debug)]
pub struct NavGenerator {
    site: SiteNav,
}

impl NavGenerator {
    pub const PAGE: &str = "zensical.toml";

    pub fn new(site: SiteNav) -> Self {
        Self { site }
    }
}

impl Generator for NavGenerator {
    fn name(&self) -> &'static str {
        "nav"
    }

    fn page(&self) -> &str {
        Self::PAGE
    }

    fn render(&self) -> String {
        let (groups, excluded) = self.site.select();
        let mut out = String::from("nav = [\n");
        for (group, items) in groups {
            let items: Vec<String> = items
                .iter()
                .map(|item| {
                    format!(
                        "{{ {} = {} }}",
                        toml_string(item.title),
                        toml_string(item.target)
                    )
                })
                .collect();
            out.push_str(&format!(
                "  {{ {} = [{}] }},\n",
                toml_string(group),
                items.join(", ")
            ));
        }
        out.push_str("]\nexclude_docs = \"\"\"\n");
        for pattern in NEVER_PUBLISHED.iter().copied().chain(excluded) {
            out.push_str(pattern);
            out.push('\n');
        }
        out.push_str("\"\"\"\n");
        out
    }
}

/// The llmstxt plugin's sections in `zensical.toml`: the built pages, grouped and ordered as
/// the nav is. The plugin fails a strict build on a section entry with no page, so the
/// sections follow the nav rather than being written by hand.
#[derive(Debug)]
pub struct LlmsGenerator {
    site: SiteNav,
}

impl LlmsGenerator {
    pub fn new(site: SiteNav) -> Self {
        Self { site }
    }
}

impl Generator for LlmsGenerator {
    fn name(&self) -> &'static str {
        "llms"
    }

    fn page(&self) -> &str {
        NavGenerator::PAGE
    }

    fn render(&self) -> String {
        let (groups, _) = self.site.select();
        let mut out = String::new();
        for (group, items) in groups {
            let pages: Vec<String> = items
                .iter()
                .filter(|item| item.is_page)
                .map(|item| toml_string(item.target))
                .collect();
            if !pages.is_empty() {
                out.push_str(&format!(
                    "{} = [{}]\n",
                    toml_string(group),
                    pages.join(", ")
                ));
            }
        }
        out
    }
}

fn toml_string(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

/// The upstream table on the Status page, from `upstream.toml`.
#[derive(Debug)]
pub struct StatusGenerator {
    changes: Vec<Change>,
}

impl StatusGenerator {
    pub const PAGE: &str = "site/status.md";

    pub fn new(changes: Vec<Change>) -> Self {
        Self { changes }
    }
}

impl Generator for StatusGenerator {
    fn name(&self) -> &'static str {
        "status"
    }

    fn page(&self) -> &str {
        Self::PAGE
    }

    fn render(&self) -> String {
        let mut out = String::from(
            "| Change | In | State | Until it lands | Once it lands |\n|---|---|---|---|---|\n",
        );
        for change in &self.changes {
            let title = if change.upstream.is_empty() {
                cell(&change.title)
            } else {
                format!("[{}]({})", cell(&change.title), change.upstream)
            };
            out.push_str(&format!(
                "| {title} (`{}`) | {} | {} | {} | {} |\n",
                change.id,
                cell(&change.repository),
                change.state.as_str(),
                cell(&change.before),
                cell(&change.after)
            ));
        }
        out
    }
}

fn cell(text: &str) -> String {
    text.replace('|', "\\|").replace('\n', " ")
}

/// Text as an inline code span.
pub(crate) fn code(text: &str) -> String {
    if text.contains('`') {
        return format!("`` {text} ``");
    }
    format!("`{text}`")
}

/// A Markdown table. An empty cell is written `| |`.
pub(crate) fn table(header: &[&str], rows: &[Vec<String>]) -> String {
    let mut out = format!("| {} |\n|", header.join(" | "));
    out.push_str(&"---|".repeat(header.len()));
    out.push('\n');
    for row in rows {
        out.push('|');
        for value in row {
            if value.is_empty() {
                out.push_str(" |");
            } else {
                out.push_str(&format!(" {} |", cell(value)));
            }
        }
        out.push('\n');
    }
    out
}

/// A compile-fail case: `crates/<crate_dir>/tests/compile_fail/<name>.rs`, where `name` may
/// include subdirectories for cases that need a feature, such as `control/fail_not_result`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Case {
    pub crate_dir: String,
    pub name: String,
    pub has_stderr: bool,
}

impl Case {
    pub fn find(tree: &dyn Tree) -> Result<Vec<Self>> {
        let mut cases = Vec::new();
        for path in tree.walk("crates")? {
            let parts: Vec<&str> = path.split('/').collect();
            let ["crates", crate_dir, "tests", "compile_fail", rest @ ..] = parts.as_slice() else {
                continue;
            };
            let Some((file, dirs)) = rest.split_last() else {
                continue;
            };
            let Some(stem) = file.strip_suffix(".rs") else {
                continue;
            };
            if stem.starts_with("pass_") {
                continue;
            }
            let has_stderr =
                tree.is_file(&tree::join(tree::parent(&path), &format!("{stem}.stderr")));
            let name = dirs
                .iter()
                .copied()
                .chain(std::iter::once(stem))
                .collect::<Vec<_>>()
                .join("/");
            cases.push(Self {
                crate_dir: (*crate_dir).to_owned(),
                name,
                has_stderr,
            });
        }
        cases.sort();
        Ok(cases)
    }
}

/// The Compile errors reference page: every case in every crate with its compiler output.
#[derive(Debug)]
pub struct CompileFailGenerator {
    cases: Vec<Case>,
}

impl CompileFailGenerator {
    pub const PAGE: &str = "site/reference/compile-errors.md";

    pub fn new(cases: Vec<Case>) -> Self {
        Self { cases }
    }
}

impl Generator for CompileFailGenerator {
    fn name(&self) -> &'static str {
        "compile-fail"
    }

    fn page(&self) -> &str {
        Self::PAGE
    }

    fn render(&self) -> String {
        if self.cases.is_empty() {
            return "No compile-fail cases exist yet.\n".to_owned();
        }
        let mut out = String::new();
        for case in &self.cases {
            let base = format!("{}/tests/compile_fail/{}", case.crate_dir, case.name);
            out.push_str(&format!(
                "\n### `{}`: `{}`\n\n```rust\n--8<-- \"{base}.rs\"\n```\n",
                case.crate_dir, case.name
            ));
            if case.has_stderr {
                out.push_str(&format!("\n```text\n--8<-- \"{base}.stderr\"\n```\n"));
            }
        }
        out.push('\n');
        out
    }
}

/// Every generator, reading its inputs from the repository.
pub fn production(tree: &dyn Tree) -> Result<Vec<Box<dyn Generator>>> {
    let milestones = Milestones::load(tree)?;
    let nav = Nav::load(tree, &milestones)?;
    let existing: BTreeSet<String> = tree
        .walk("site")?
        .iter()
        .filter_map(|path| path.strip_prefix("site/").map(str::to_owned))
        .collect();
    let site = SiteNav::new(nav, milestones, existing);
    let states = roles::StateRow::load(tree)?;
    let expect = matchers::ExpectApi::load(tree)?;
    Ok(vec![
        Box::new(NavGenerator::new(site.clone())),
        Box::new(LlmsGenerator::new(site)),
        Box::new(StatusGenerator::new(Upstream::load(tree)?.changes)),
        Box::new(CompileFailGenerator::new(Case::find(tree)?)),
        Box::new(roles::RolesGenerator::new(roles::RoleRow::all())),
        Box::new(roles::CapabilitiesGenerator::new(
            roles::CapabilityRow::load(tree)?,
        )),
        Box::new(roles::StatesGenerator::new(states.clone())),
        Box::new(roles::YamlGenerator::new(states)),
        Box::new(keys::KeysGenerator::new(keys::KeyNames::from_grammar())),
        Box::new(audit::AuditGenerator::new(audit::RuleRow::all())),
        Box::new(matchers::MatchersGenerator::new(expect.widget)),
        Box::new(matchers::HarnessMatchersGenerator::new(expect.harness)),
        Box::new(env::EnvGenerator::new(env::load(tree)?)),
        Box::new(mcp::McpGenerator::new(mcp::load(tree)?)),
        Box::new(errors::ErrorsGenerator::load(tree, "errors", "Error")?),
        Box::new(errors::ErrorsGenerator::load(
            tree,
            "harness-errors",
            "HarnessError",
        )?),
    ])
}

/// Whether the committed page matches what the generator would write.
pub fn is_fresh(tree: &dyn Tree, generator: &dyn Generator) -> Result<bool> {
    let page = generator.page();
    let text = tree.read(page).map_err(|e| {
        Error::new(format!(
            "{page}: {e}; run `cargo xtask gen-docs {}`",
            generator.name()
        ))
    })?;
    let current = markers::extract(&text, generator.name(), Style::for_page(page), page)?;
    Ok(current == generator.render())
}

/// Rewrites the page's generated text. Returns whether anything changed.
pub fn write(tree: &DiskTree, generator: &dyn Generator) -> Result<bool> {
    let page = generator.page();
    let text = tree.read(page)?;
    let updated = markers::replace(
        &text,
        generator.name(),
        Style::for_page(page),
        page,
        &generator.render(),
    )?;
    if updated == text {
        return Ok(false);
    }
    tree.write(page, &updated)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tree::memory::MemTree;
    use crate::upstream::State;

    const MILESTONES: &str = "order = [\"Core\", \"Tasks\"]\nshipped = [\"Core\"]\n";
    const NAV: &str = r#"
[[page]]
group = "Start here"
title = "Introduction"
file = "index.md"
milestone = "Core"

[[page]]
group = "Guides"
title = "Time"
file = "guides/time.md"
milestone = "Core"

[[page]]
group = "Guides"
title = "Multiple windows"
file = "guides/multiple-windows.md"
milestone = "Tasks"

[[page]]
group = "Project"
title = "Changelog"
url = "https://example.com/CHANGELOG.md"
milestone = "Core"
"#;

    fn site(milestones: &str, existing: &[&str]) -> SiteNav {
        let milestones = Milestones::parse(milestones).unwrap();
        let nav = Nav::parse(NAV, &milestones).unwrap();
        SiteNav::new(
            nav,
            milestones,
            existing.iter().map(|s| (*s).to_owned()).collect(),
        )
    }

    fn nav_generator(milestones: &str, existing: &[&str]) -> NavGenerator {
        NavGenerator::new(site(milestones, existing))
    }

    #[test]
    fn llms_sections_follow_the_built_nav_without_links() {
        let generator = LlmsGenerator::new(site(
            MILESTONES,
            &["index.md", "guides/multiple-windows.md"],
        ));
        assert_eq!(generator.render(), "\"Start here\" = [\"index.md\"]\n");
    }

    #[test]
    fn nav_lists_built_pages_and_excludes_the_rest() {
        let generator = nav_generator(
            MILESTONES,
            &["index.md", "guides/time.md", "guides/multiple-windows.md"],
        );
        assert_eq!(
            generator.render(),
            r#"nav = [
  { "Start here" = [{ "Introduction" = "index.md" }] },
  { "Guides" = [{ "Time" = "guides/time.md" }] },
  { "Project" = [{ "Changelog" = "https://example.com/CHANGELOG.md" }] },
]
exclude_docs = """
hooks/
*.toml
guides/multiple-windows.md
"""
"#
        );
    }

    #[test]
    fn a_built_page_without_a_file_is_left_out_of_nav() {
        let rendered = nav_generator(MILESTONES, &["index.md"]).render();
        assert!(!rendered.contains("guides/time.md"), "{rendered}");
    }

    #[test]
    fn shipping_a_milestone_adds_its_pages() {
        let rendered = nav_generator(
            "order = [\"Core\", \"Tasks\"]\nshipped = [\"Core\", \"Tasks\"]\n",
            &["index.md", "guides/time.md", "guides/multiple-windows.md"],
        )
        .render();
        assert!(
            rendered.contains("{ \"Multiple windows\" = \"guides/multiple-windows.md\" }"),
            "{rendered}"
        );
        assert!(
            !rendered.contains("\nguides/multiple-windows.md\n"),
            "{rendered}"
        );
    }

    #[test]
    fn status_renders_one_row_per_change() {
        let change = |id: &str, upstream: &str| Change {
            id: id.to_owned(),
            title: format!("{id} title"),
            repository: "iced".to_owned(),
            upstream: upstream.to_owned(),
            state: State::Proposed,
            before: "Before | now.".to_owned(),
            after: "After.".to_owned(),
        };
        let generator = StatusGenerator::new(vec![
            change("clock", ""),
            change("accesskit", "https://example.com/1"),
        ]);
        assert_eq!(
            generator.render(),
            "| Change | In | State | Until it lands | Once it lands |\n|---|---|---|---|---|\n\
             | clock title (`clock`) | iced | proposed | Before \\| now. | After. |\n\
             | [accesskit title](https://example.com/1) (`accesskit`) | iced | proposed | Before \\| now. | After. |\n"
        );
    }

    #[test]
    fn compile_fail_cases_are_found_per_crate_without_pass_cases() {
        let tree = MemTree::new(&[
            (
                "crates/icedwright/tests/compile_fail/check_on_button.rs",
                "",
            ),
            (
                "crates/icedwright/tests/compile_fail/check_on_button.stderr",
                "",
            ),
            ("crates/icedwright/tests/compile_fail/pass_check.rs", ""),
            (
                "crates/icedwright-types/tests/compile_fail/add_units.rs",
                "",
            ),
            ("crates/icedwright/tests/compile_fail.rs", ""),
        ]);
        let cases = Case::find(&tree).unwrap();
        let names: Vec<(&str, &str, bool)> = cases
            .iter()
            .map(|c| (c.crate_dir.as_str(), c.name.as_str(), c.has_stderr))
            .collect();
        assert_eq!(
            names,
            [
                ("icedwright", "check_on_button", true),
                ("icedwright-types", "add_units", false)
            ]
        );
        let rendered = CompileFailGenerator::new(cases).render();
        assert!(
            rendered.contains("--8<-- \"icedwright/tests/compile_fail/check_on_button.stderr\""),
            "{rendered}"
        );
        assert!(!rendered.contains("add_units.stderr"), "{rendered}");
    }

    #[test]
    fn compile_fail_cases_in_feature_subdirectories_are_found() {
        let tree = MemTree::new(&[
            (
                "crates/icedwright-probe/tests/compile_fail/control/fail_not_result.rs",
                "",
            ),
            (
                "crates/icedwright-probe/tests/compile_fail/control/fail_not_result.stderr",
                "",
            ),
            (
                "crates/icedwright-probe/tests/compile_fail/remote/pass_resolvable.rs",
                "",
            ),
            (
                "crates/icedwright-probe/tests/compile_fail/role_twice.rs",
                "",
            ),
        ]);
        let cases = Case::find(&tree).unwrap();
        let names: Vec<(&str, bool)> = cases
            .iter()
            .map(|c| (c.name.as_str(), c.has_stderr))
            .collect();
        assert_eq!(
            names,
            [("control/fail_not_result", true), ("role_twice", false)]
        );
        let rendered = CompileFailGenerator::new(cases).render();
        assert!(
            rendered.contains(
                "--8<-- \"icedwright-probe/tests/compile_fail/control/fail_not_result.stderr\""
            ),
            "{rendered}"
        );
        assert!(
            rendered.contains("### `icedwright-probe`: `control/fail_not_result`"),
            "{rendered}"
        );
    }

    #[test]
    fn no_cases_is_still_a_valid_page() {
        assert_eq!(
            CompileFailGenerator::new(Vec::new()).render(),
            "No compile-fail cases exist yet.\n"
        );
    }

    #[test]
    fn tables_escape_pipes_and_leave_empty_cells_blank() {
        assert_eq!(
            table(&["A", "B"], &[vec!["x | y".to_owned(), String::new()]]),
            "| A | B |\n|---|---|\n| x \\| y | |\n"
        );
        assert_eq!(code("a"), "`a`");
        assert_eq!(code("a `b`"), "`` a `b` ``");
    }

    #[test]
    fn every_production_generator_loads_from_the_repository_with_a_unique_name() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .to_path_buf();
        let generators = production(&DiskTree::new(root)).unwrap();
        let names: BTreeSet<&str> = generators.iter().map(|g| g.name()).collect();
        assert_eq!(names.len(), generators.len());
    }

    #[test]
    fn freshness_compares_only_the_generated_body() {
        let page = "# Compile errors\n\n<!-- generated:compile-fail:start -->\nNo compile-fail cases exist yet.\n<!-- generated:compile-fail:end -->\n";
        let mut tree = MemTree::new(&[(CompileFailGenerator::PAGE, page)]);
        let generator = CompileFailGenerator::new(Vec::new());
        assert!(is_fresh(&tree, &generator).unwrap());
        tree.insert(CompileFailGenerator::PAGE, &page.replace("yet.", "yet!"));
        assert!(!is_fresh(&tree, &generator).unwrap());
    }
}
