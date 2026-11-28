//! `cargo xtask docs-check`: docs coverage of every public module, snippets and their markers,
//! Rust code blocks, navigation, forward links, generated pages, compile-fail coverage and the
//! upstream ids.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use serde::Deserialize;

use crate::error::{Error, Result};
use crate::gen_docs::{self, Generator};
use crate::milestones::{MILESTONES, Milestones, NAV, Nav};
use crate::rust::{self, has_attr, is_doc_hidden, type_name};
use crate::tree::{self, Tree};
use crate::upstream::{self, UPSTREAM_MD, UPSTREAM_TOML, Upstream};

pub const COVERAGE: &str = "site/coverage.toml";
const TESTING_MD: &str = "docs/plan/testing.md";
const SNIPPET_BASES: &[&str] = &["examples", "crates"];

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CoverageConfig {
    #[serde(rename = "module", default)]
    pub modules: Vec<ModuleMap>,
    #[serde(rename = "exclude", default)]
    pub excludes: Vec<Exclude>,
    #[serde(rename = "exempt", default)]
    pub exempts: Vec<Exempt>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModuleMap {
    pub path: String,
    pub page: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Exclude {
    pub module: String,
    pub reason: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Exempt {
    pub item: String,
    pub reason: String,
}

impl CoverageConfig {
    pub fn parse(text: &str) -> Result<Self> {
        let config: Self =
            toml::from_str(text).map_err(|e| Error::new(format!("{COVERAGE}: {e}")))?;
        let reasons = config
            .excludes
            .iter()
            .map(|e| (&e.module, &e.reason))
            .chain(config.exempts.iter().map(|e| (&e.item, &e.reason)));
        for (name, reason) in reasons {
            if reason.trim().is_empty() {
                return Err(Error::new(format!("{COVERAGE}: `{name}` needs a reason")));
            }
        }
        Ok(config)
    }

    pub fn load(tree: &dyn Tree) -> Result<Self> {
        if !tree.is_file(COVERAGE) {
            return Ok(Self::default());
        }
        Self::parse(&tree.read(COVERAGE)?)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Problem {
    UnmappedModule {
        module: String,
    },
    CoveragePageMissing {
        module: String,
        page: String,
    },
    Unmentioned {
        item: String,
        module: String,
        page: String,
    },
    GeneratedOutOfDate {
        page: String,
        generator: &'static str,
    },
    BadMarkers {
        detail: String,
    },
    MissingSnippet {
        page: String,
        line: usize,
        target: String,
        detail: String,
    },
    SnippetNotAllowed {
        page: String,
        line: usize,
        target: String,
    },
    UnbalancedMarker {
        file: String,
        section: String,
    },
    DuplicateMarker {
        file: String,
        section: String,
    },
    UnusedMarker {
        file: String,
        section: String,
    },
    InlineRust {
        page: String,
        line: usize,
    },
    NotInNav {
        page: String,
    },
    ForwardLink {
        from: String,
        to: String,
        milestone: String,
    },
    UncoveredGuarantee {
        crate_name: String,
        row: String,
    },
    NavTargetMissing {
        entry: String,
        file: String,
    },
    MissingDescription {
        page: String,
    },
    GlobReExport {
        module: String,
    },
    UpstreamMismatch {
        id: String,
        missing_from: String,
    },
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnmappedModule { module } => write!(
                f,
                "module {module} is public but {COVERAGE} neither maps nor excludes it"
            ),
            Self::CoveragePageMissing { module, page } => write!(
                f,
                "{COVERAGE} maps {module} to {page}, which does not exist"
            ),
            Self::Unmentioned { item, module, page } => write!(
                f,
                "`{item}` is public in {module} but {page} never mentions it"
            ),
            Self::GeneratedOutOfDate { page, generator } => write!(
                f,
                "{page} is out of date; run `cargo xtask gen-docs {generator}`"
            ),
            Self::BadMarkers { detail } => f.write_str(detail),
            Self::MissingSnippet {
                page,
                line,
                target,
                detail,
            } => write!(f, "{page}:{line} includes {target}, but {detail}"),
            Self::SnippetNotAllowed { page, line, target } => write!(
                f,
                "{page}:{line} includes {target}; snippets from crates/ must come from a crate's tests/compile_fail/"
            ),
            Self::UnbalancedMarker { file, section } => write!(
                f,
                "{file}: section `{section}` has a start without an end or an end without a start"
            ),
            Self::DuplicateMarker { file, section } => {
                write!(f, "{file}: section `{section}` is declared twice")
            }
            Self::UnusedMarker { file, section } => write!(
                f,
                "{file}: section `{section}` is not used by any page; use it or remove the markers"
            ),
            Self::InlineRust { page, line } => write!(
                f,
                "{page}:{line}: a Rust code block must hold one `--8<--` snippet line and nothing else; tag other blocks with their language"
            ),
            Self::NotInNav { page } => write!(f, "{page} has no entry in {NAV}"),
            Self::ForwardLink {
                from,
                to,
                milestone,
            } => write!(
                f,
                "{from} links to {to}, a page of `{milestone}`, which is not in {MILESTONES}"
            ),
            Self::UncoveredGuarantee { crate_name, row } => write!(
                f,
                "{TESTING_MD} lists compile-time guarantees for {crate_name} (\"{row}\") but crates/{crate_name}/tests/compile_fail/ has no case"
            ),
            Self::NavTargetMissing { entry, file } => write!(
                f,
                "{NAV}: `{entry}` points at site/{file}, which does not exist"
            ),
            Self::MissingDescription { page } => {
                write!(f, "{page} has no `description` in its front matter")
            }
            Self::GlobReExport { module } => write!(
                f,
                "{module} has a glob re-export; name each item so the docs check can see it"
            ),
            Self::UpstreamMismatch { id, missing_from } => {
                write!(f, "upstream id `{id}` is missing from {missing_from}")
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Exclusion {
    pub name: String,
    pub reason: String,
}

#[derive(Debug, Default)]
pub struct Report {
    pub problems: Vec<Problem>,
    pub exclusions: Vec<Exclusion>,
}

pub struct DocsCheck<'a> {
    tree: &'a dyn Tree,
    generators: &'a [&'a dyn Generator],
    config: CoverageConfig,
}

impl fmt::Debug for DocsCheck<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let generators: Vec<&str> = self.generators.iter().map(|g| g.name()).collect();
        f.debug_struct("DocsCheck")
            .field("generators", &generators)
            .field("config", &self.config)
            .finish_non_exhaustive()
    }
}

impl<'a> DocsCheck<'a> {
    pub fn new(
        tree: &'a dyn Tree,
        generators: &'a [&'a dyn Generator],
        config: CoverageConfig,
    ) -> Self {
        Self {
            tree,
            generators,
            config,
        }
    }

    pub fn run(&self) -> Result<Report> {
        let mut report = Report::default();
        let milestones = Milestones::load(self.tree)?;
        let nav = Nav::load(self.tree, &milestones)?;
        let pages = self.pages()?;
        let markers = self.markers(&mut report.problems)?;

        let mut used = BTreeSet::new();
        for (page, text) in &pages {
            self.check_page(page, text, &markers, &mut used, &mut report.problems);
        }
        for (file, sections) in &markers {
            if !file.starts_with("examples/") {
                continue;
            }
            for section in sections {
                if !used.contains(&(file.clone(), section.clone())) {
                    report.problems.push(Problem::UnusedMarker {
                        file: file.clone(),
                        section: section.clone(),
                    });
                }
            }
        }
        self.check_nav(&pages, &nav, &milestones, &mut report.problems);
        self.check_generated(&mut report.problems)?;
        self.check_coverage(&mut report)?;
        self.check_guarantees(&mut report.problems)?;
        self.check_upstream(&mut report.problems)?;
        Ok(report)
    }

    /// Every Markdown page under `site/`, keyed by its repository path.
    fn pages(&self) -> Result<BTreeMap<String, String>> {
        let mut pages = BTreeMap::new();
        for path in self.tree.walk("site")? {
            if path.ends_with(".md") {
                let text = self.tree.read(&path)?;
                pages.insert(path, text);
            }
        }
        Ok(pages)
    }

    /// Section markers in `examples/` and in compile-fail cases, by file.
    fn markers(&self, problems: &mut Vec<Problem>) -> Result<BTreeMap<String, BTreeSet<String>>> {
        let mut files = self.tree.walk("examples")?;
        files.extend(
            self.tree
                .walk("crates")?
                .into_iter()
                .filter(|path| path.contains("/tests/compile_fail/")),
        );
        let mut index = BTreeMap::new();
        for file in files {
            let text = match self.tree.read(&file) {
                Ok(text) => text,
                Err(error) if error.kind() == std::io::ErrorKind::InvalidData => continue,
                Err(error) => return Err(error.into()),
            };
            let sections = scan_markers(&file, &text, problems);
            if !sections.is_empty() {
                index.insert(file, sections);
            }
        }
        Ok(index)
    }

    fn check_page(
        &self,
        page: &str,
        text: &str,
        markers: &BTreeMap<String, BTreeSet<String>>,
        used: &mut BTreeSet<(String, String)>,
        problems: &mut Vec<Problem>,
    ) {
        if !has_description(text) {
            problems.push(Problem::MissingDescription {
                page: page.to_owned(),
            });
        }
        for block in code_blocks(text) {
            if block.is_rust() && !block.is_single_snippet() {
                problems.push(Problem::InlineRust {
                    page: page.to_owned(),
                    line: block.line,
                });
            }
        }
        for (line, target) in snippets(text) {
            let (path, section) = split_target(&target);
            let Some((base, found)) = SNIPPET_BASES
                .iter()
                .map(|base| (*base, tree::join(base, path)))
                .find(|(_, candidate)| self.tree.is_file(candidate))
            else {
                problems.push(Problem::MissingSnippet {
                    page: page.to_owned(),
                    line,
                    target,
                    detail: "that file does not exist".to_owned(),
                });
                continue;
            };
            if base == "crates"
                && !path
                    .split('/')
                    .skip(1)
                    .take(2)
                    .eq(["tests", "compile_fail"])
            {
                problems.push(Problem::SnippetNotAllowed {
                    page: page.to_owned(),
                    line,
                    target,
                });
                continue;
            }
            let Some(section) = section else {
                continue;
            };
            if markers
                .get(&found)
                .is_some_and(|sections| sections.contains(section))
            {
                used.insert((found, section.to_owned()));
            } else {
                problems.push(Problem::MissingSnippet {
                    page: page.to_owned(),
                    line,
                    target: target.clone(),
                    detail: format!("that file has no section `{section}`"),
                });
            }
        }
    }

    fn check_nav(
        &self,
        pages: &BTreeMap<String, String>,
        nav: &Nav,
        milestones: &Milestones,
        problems: &mut Vec<Problem>,
    ) {
        for page in pages.keys() {
            let relative = page.strip_prefix("site/").unwrap_or(page);
            if nav.entry_for(relative).is_none() {
                problems.push(Problem::NotInNav { page: page.clone() });
            }
        }
        for entry in &nav.pages {
            let Some(file) = &entry.file else {
                continue;
            };
            if milestones.is_shipped(&entry.milestone)
                && !pages.contains_key(&format!("site/{file}"))
            {
                problems.push(Problem::NavTargetMissing {
                    entry: entry.title.clone(),
                    file: file.clone(),
                });
            }
        }
        for (page, text) in pages {
            let relative = page.strip_prefix("site/").unwrap_or(page);
            let built = nav
                .entry_for(relative)
                .is_some_and(|entry| milestones.is_built(&entry.milestone));
            if !built {
                continue;
            }
            for link in links(text) {
                let Some(target) = tree::normalise(&tree::join(tree::parent(relative), &link))
                else {
                    continue;
                };
                let Some(entry) = nav.entry_for(&target) else {
                    continue;
                };
                if !milestones.is_built(&entry.milestone) {
                    problems.push(Problem::ForwardLink {
                        from: page.clone(),
                        to: format!("site/{target}"),
                        milestone: entry.milestone.clone(),
                    });
                }
            }
        }
    }

    fn check_generated(&self, problems: &mut Vec<Problem>) -> Result<()> {
        for generator in self.generators {
            match gen_docs::is_fresh(self.tree, *generator) {
                Ok(true) => {}
                Ok(false) => problems.push(Problem::GeneratedOutOfDate {
                    page: generator.page().to_owned(),
                    generator: generator.name(),
                }),
                Err(error) => problems.push(Problem::BadMarkers {
                    detail: error.to_string(),
                }),
            }
        }
        Ok(())
    }

    fn check_coverage(&self, report: &mut Report) -> Result<()> {
        let mapped: BTreeMap<&str, &str> = self
            .config
            .modules
            .iter()
            .map(|m| (m.path.as_str(), m.page.as_str()))
            .collect();
        let excluded: BTreeSet<&str> = self
            .config
            .excludes
            .iter()
            .map(|e| e.module.as_str())
            .collect();
        let exempt: BTreeSet<&str> = self
            .config
            .exempts
            .iter()
            .map(|e| e.item.as_str())
            .collect();
        for (crate_dir, ident) in published_crates(self.tree)? {
            for module in walk_crate(self.tree, &crate_dir, &ident)? {
                if module.glob {
                    report.problems.push(Problem::GlobReExport {
                        module: module.path.clone(),
                    });
                }
                if excluded.contains(module.path.as_str()) {
                    continue;
                }
                let Some(page) = mapped.get(module.path.as_str()) else {
                    report.problems.push(Problem::UnmappedModule {
                        module: module.path.clone(),
                    });
                    continue;
                };
                let page_path = format!("site/{page}");
                let Ok(text) = self.tree.read(&page_path) else {
                    report.problems.push(Problem::CoveragePageMissing {
                        module: module.path.clone(),
                        page: page_path,
                    });
                    continue;
                };
                let spans = code_spans(&text);
                for item in &module.items {
                    if exempt.contains(format!("{}::{item}", module.path).as_str())
                        || is_mentioned(item, &spans)
                    {
                        continue;
                    }
                    report.problems.push(Problem::Unmentioned {
                        item: item.clone(),
                        module: module.path.clone(),
                        page: page_path.clone(),
                    });
                }
            }
        }
        report
            .exclusions
            .extend(self.config.excludes.iter().map(|e| Exclusion {
                name: e.module.clone(),
                reason: e.reason.clone(),
            }));
        report
            .exclusions
            .extend(self.config.exempts.iter().map(|e| Exclusion {
                name: e.item.clone(),
                reason: e.reason.clone(),
            }));
        Ok(())
    }

    fn check_guarantees(&self, problems: &mut Vec<Problem>) -> Result<()> {
        if !self.tree.is_file(TESTING_MD) {
            return Ok(());
        }
        let published: BTreeSet<String> = published_crates(self.tree)?
            .into_iter()
            .filter_map(|(dir, _)| dir.strip_prefix("crates/").map(str::to_owned))
            .collect();
        for (row, crates) in guarantee_rows(&self.tree.read(TESTING_MD)?) {
            for crate_name in crates {
                if !published.contains(&crate_name) {
                    continue;
                }
                let has_case = self
                    .tree
                    .walk(&format!("crates/{crate_name}/tests/compile_fail"))?
                    .iter()
                    .any(|path| path.ends_with(".rs"));
                if !has_case {
                    problems.push(Problem::UncoveredGuarantee {
                        crate_name,
                        row: row.clone(),
                    });
                }
            }
        }
        Ok(())
    }

    fn check_upstream(&self, problems: &mut Vec<Problem>) -> Result<()> {
        let in_toml = Upstream::load(self.tree)?.ids();
        let in_plan = upstream::plan_ids(&self.tree.read(UPSTREAM_MD)?);
        for id in in_plan.difference(&in_toml) {
            problems.push(Problem::UpstreamMismatch {
                id: id.clone(),
                missing_from: UPSTREAM_TOML.to_owned(),
            });
        }
        for id in in_toml.difference(&in_plan) {
            problems.push(Problem::UpstreamMismatch {
                id: id.clone(),
                missing_from: UPSTREAM_MD.to_owned(),
            });
        }
        Ok(())
    }
}

/// `(crate directory, crate identifier)` for each crate under `crates/` whose `publish` is not false.
pub fn published_crates(tree: &dyn Tree) -> Result<Vec<(String, String)>> {
    let mut crates = Vec::new();
    for path in tree.walk("crates")? {
        let parts: Vec<&str> = path.split('/').collect();
        let ["crates", dir, "Cargo.toml"] = parts.as_slice() else {
            continue;
        };
        let manifest: toml::Table =
            toml::from_str(&tree.read(&path)?).map_err(|e| Error::new(format!("{path}: {e}")))?;
        let Some(package) = manifest.get("package").and_then(toml::Value::as_table) else {
            continue;
        };
        let unpublished = match package.get("publish") {
            Some(toml::Value::Boolean(publish)) => !publish,
            Some(toml::Value::Array(registries)) => registries.is_empty(),
            _ => false,
        };
        let Some(name) = package.get("name").and_then(toml::Value::as_str) else {
            continue;
        };
        if !unpublished {
            crates.push((format!("crates/{dir}"), name.replace('-', "_")));
        }
    }
    Ok(crates)
}

#[derive(Debug, Default)]
pub struct ModuleInfo {
    pub path: String,
    pub items: Vec<String>,
    pub glob: bool,
    methods: Vec<(String, String)>,
}

/// Every public module reachable from the crate's `lib.rs` through `pub mod`, with its
/// public items. Binaries without a `lib.rs` have no modules.
pub fn walk_crate(tree: &dyn Tree, crate_dir: &str, ident: &str) -> Result<Vec<ModuleInfo>> {
    let lib = format!("{crate_dir}/src/lib.rs");
    if !tree.is_file(&lib) {
        return Ok(Vec::new());
    }
    let file = rust::parse(&lib, &tree.read(&lib)?)?;
    let mut walker = Walker {
        tree,
        modules: Vec::new(),
        macros: Vec::new(),
    };
    let src = format!("{crate_dir}/src");
    walker.walk(&file.items, ident.to_owned(), &src, &src)?;
    let Walker {
        mut modules,
        macros,
        ..
    } = walker;
    if let Some(root) = modules.first_mut() {
        root.items.extend(macros);
    }
    let public_types: BTreeSet<String> = modules
        .iter()
        .flat_map(|m| m.items.iter().cloned())
        .collect();
    for module in &mut modules {
        let methods = std::mem::take(&mut module.methods);
        module.items.extend(
            methods
                .into_iter()
                .filter(|(ty, _)| public_types.contains(ty))
                .map(|(ty, method)| format!("{ty}::{method}")),
        );
        module.items.sort();
        module.items.dedup();
    }
    Ok(modules)
}

struct Walker<'a> {
    tree: &'a dyn Tree,
    modules: Vec<ModuleInfo>,
    macros: Vec<String>,
}

enum Child<'a> {
    Inline(&'a [syn::Item]),
    File(Option<String>),
}

impl Walker<'_> {
    /// `child_dir` is where `mod x;` files live; `file_dir` is the directory of the source file,
    /// which `#[path]` resolves against.
    fn walk(
        &mut self,
        items: &[syn::Item],
        path: String,
        child_dir: &str,
        file_dir: &str,
    ) -> Result<()> {
        let public = |vis: &syn::Visibility| matches!(vis, syn::Visibility::Public(_));
        let mut module = ModuleInfo {
            path: path.clone(),
            ..ModuleInfo::default()
        };
        let mut children = Vec::new();
        for item in items {
            let (vis, attrs, ident) = match item {
                syn::Item::Fn(i) => (&i.vis, &i.attrs, &i.sig.ident),
                syn::Item::Struct(i) => (&i.vis, &i.attrs, &i.ident),
                syn::Item::Enum(i) => (&i.vis, &i.attrs, &i.ident),
                syn::Item::Union(i) => (&i.vis, &i.attrs, &i.ident),
                syn::Item::Trait(i) => (&i.vis, &i.attrs, &i.ident),
                syn::Item::TraitAlias(i) => (&i.vis, &i.attrs, &i.ident),
                syn::Item::Type(i) => (&i.vis, &i.attrs, &i.ident),
                syn::Item::Const(i) => (&i.vis, &i.attrs, &i.ident),
                syn::Item::Static(i) => (&i.vis, &i.attrs, &i.ident),
                syn::Item::Macro(i) => {
                    if let Some(ident) = &i.ident
                        && has_attr(&i.attrs, "macro_export")
                        && !is_doc_hidden(&i.attrs)
                    {
                        self.macros.push(ident.to_string());
                    }
                    continue;
                }
                syn::Item::Use(i) => {
                    if public(&i.vis) && !is_doc_hidden(&i.attrs) {
                        use_names(&i.tree, &mut module.items, &mut module.glob);
                    }
                    continue;
                }
                syn::Item::Impl(i) => {
                    if i.trait_.is_none() && !is_doc_hidden(&i.attrs) {
                        let ty = type_name(&i.self_ty);
                        for impl_item in &i.items {
                            if let syn::ImplItem::Fn(f) = impl_item
                                && public(&f.vis)
                                && !is_doc_hidden(&f.attrs)
                            {
                                module.methods.push((ty.clone(), f.sig.ident.to_string()));
                            }
                        }
                    }
                    continue;
                }
                syn::Item::Mod(m) => {
                    if public(&m.vis) && !is_doc_hidden(&m.attrs) {
                        let child = match &m.content {
                            Some((_, items)) => Child::Inline(items),
                            None => Child::File(path_attr(&m.attrs)),
                        };
                        children.push((m.ident.to_string(), child));
                    }
                    continue;
                }
                _ => continue,
            };
            if public(vis) && !is_doc_hidden(attrs) {
                module.items.push(ident.to_string());
            }
        }
        self.modules.push(module);
        for (name, child) in children {
            let child_path = format!("{path}::{name}");
            let nested = tree::join(child_dir, &name);
            match child {
                Child::Inline(items) => self.walk(items, child_path, &nested, file_dir)?,
                Child::File(explicit) => {
                    let file = match explicit {
                        Some(relative) => {
                            tree::normalise(&tree::join(file_dir, &relative)).unwrap_or(relative)
                        }
                        None => {
                            let flat = format!("{nested}.rs");
                            if self.tree.is_file(&flat) {
                                flat
                            } else {
                                format!("{nested}/mod.rs")
                            }
                        }
                    };
                    let parsed = rust::parse(
                        &file,
                        &self
                            .tree
                            .read(&file)
                            .map_err(|e| Error::new(format!("{file}: {e}")))?,
                    )?;
                    let dir = tree::parent(&file).to_owned();
                    let next_child_dir = if file.ends_with("/mod.rs") {
                        dir.clone()
                    } else {
                        nested.clone()
                    };
                    self.walk(&parsed.items, child_path, &next_child_dir, &dir)?;
                }
            }
        }
        Ok(())
    }
}

fn path_attr(attrs: &[syn::Attribute]) -> Option<String> {
    attrs.iter().find_map(|attr| {
        let syn::Meta::NameValue(value) = &attr.meta else {
            return None;
        };
        if !value.path.is_ident("path") {
            return None;
        }
        let syn::Expr::Lit(syn::ExprLit {
            lit: syn::Lit::Str(text),
            ..
        }) = &value.value
        else {
            return None;
        };
        Some(text.value())
    })
}

fn use_names(tree: &syn::UseTree, names: &mut Vec<String>, glob: &mut bool) {
    match tree {
        syn::UseTree::Path(path) => use_names(&path.tree, names, glob),
        syn::UseTree::Name(name) if name.ident != "self" => names.push(name.ident.to_string()),
        syn::UseTree::Name(_) => {}
        syn::UseTree::Rename(rename) if rename.rename != "_" => {
            names.push(rename.rename.to_string())
        }
        syn::UseTree::Rename(_) => {}
        syn::UseTree::Glob(_) => *glob = true,
        syn::UseTree::Group(group) => group
            .items
            .iter()
            .for_each(|item| use_names(item, names, glob)),
    }
}

/// Section names declared in one file, reporting doubled and unbalanced markers.
fn scan_markers(file: &str, text: &str, problems: &mut Vec<Problem>) -> BTreeSet<String> {
    let mut started = BTreeSet::new();
    let mut ended = BTreeSet::new();
    for line in text.lines() {
        if let Some(name) = marker_name(line, "start") {
            if !started.insert(name.clone()) {
                problems.push(Problem::DuplicateMarker {
                    file: file.to_owned(),
                    section: name,
                });
            }
        } else if let Some(name) = marker_name(line, "end") {
            ended.insert(name);
        }
    }
    for section in started.symmetric_difference(&ended) {
        problems.push(Problem::UnbalancedMarker {
            file: file.to_owned(),
            section: section.clone(),
        });
    }
    started.intersection(&ended).cloned().collect()
}

fn marker_name(line: &str, kind: &str) -> Option<String> {
    let open = format!("--8<-- [{kind}:");
    let rest = &line[line.find(&open)? + open.len()..];
    Some(rest[..rest.find(']')?].trim().to_owned())
}

#[derive(Debug)]
struct CodeBlock {
    info: String,
    line: usize,
    lines: Vec<String>,
}

impl CodeBlock {
    fn is_rust(&self) -> bool {
        let language = self
            .info
            .split(|c: char| c.is_whitespace() || c == '{')
            .next()
            .unwrap_or_default();
        matches!(language.to_ascii_lowercase().as_str(), "" | "rust" | "rs")
    }

    fn is_single_snippet(&self) -> bool {
        let content: Vec<&str> = self
            .lines
            .iter()
            .map(|line| line.trim())
            .filter(|line| !line.is_empty())
            .collect();
        matches!(content.as_slice(), [only] if snippet_target(only).is_some())
    }
}

/// Fenced code blocks, including indented ones inside tabs and admonitions.
fn code_blocks(text: &str) -> Vec<CodeBlock> {
    let mut blocks = Vec::new();
    let mut open: Option<(char, usize, CodeBlock)> = None;
    for (index, line) in text.lines().enumerate() {
        let trimmed = line.trim_start();
        let fence_char = trimmed.chars().next().filter(|c| *c == '`' || *c == '~');
        let fence_len = fence_char.map_or(0, |c| trimmed.chars().take_while(|x| *x == c).count());
        match &mut open {
            Some((c, len, block)) => {
                if fence_char == Some(*c)
                    && fence_len >= *len
                    && trimmed[fence_len..].trim().is_empty()
                {
                    if let Some((_, _, block)) = open.take() {
                        blocks.push(block);
                    }
                } else {
                    block.lines.push(line.to_owned());
                }
            }
            None if fence_len >= 3 => {
                let Some(c) = fence_char else {
                    continue;
                };
                let info = trimmed[fence_len..].trim().to_owned();
                open = Some((
                    c,
                    fence_len,
                    CodeBlock {
                        info,
                        line: index + 1,
                        lines: Vec::new(),
                    },
                ));
            }
            None => {}
        }
    }
    blocks
}

/// The text outside fenced code blocks, with block lines blanked so line numbers stay put.
fn prose(text: &str) -> String {
    let fenced: BTreeSet<usize> = code_blocks(text)
        .iter()
        .flat_map(|block| block.line..=block.line + block.lines.len() + 1)
        .collect();
    text.lines()
        .enumerate()
        .map(|(index, line)| {
            if fenced.contains(&(index + 1)) {
                ""
            } else {
                line
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn snippet_target(line: &str) -> Option<String> {
    let rest = line.trim().strip_prefix("--8<--")?.trim();
    let inner = rest.strip_prefix('"')?.strip_suffix('"')?;
    Some(inner.to_owned())
}

/// `(line, target)` for every snippet include on a page.
fn snippets(text: &str) -> Vec<(usize, String)> {
    text.lines()
        .enumerate()
        .filter_map(|(index, line)| Some((index + 1, snippet_target(line)?)))
        .collect()
}

/// Splits `path:section`, treating a numeric suffix as a line range rather than a section.
fn split_target(target: &str) -> (&str, Option<&str>) {
    let Some((path, suffix)) = target.split_once(':') else {
        return (target, None);
    };
    if suffix
        .chars()
        .all(|c| c.is_ascii_digit() || c == ':' || c == ',')
    {
        return (path, None);
    }
    (path, Some(suffix))
}

fn has_description(text: &str) -> bool {
    let Some(rest) = text.strip_prefix("---\n") else {
        return false;
    };
    let Some(end) = rest.find("\n---") else {
        return false;
    };
    rest[..end].lines().any(|line| {
        line.strip_prefix("description:")
            .is_some_and(|value| !value.trim().trim_matches(['"', '\'']).is_empty())
    })
}

/// Relative `.md` link targets outside code, without their anchors.
fn links(text: &str) -> Vec<String> {
    let (_, outside) = split_code(&prose(text));
    let mut out = Vec::new();
    let mut rest = outside.as_str();
    while let Some(start) = rest.find("](") {
        rest = &rest[start + 2..];
        let Some(end) = rest.find(')') else {
            break;
        };
        let target = rest[..end]
            .split_whitespace()
            .next()
            .unwrap_or_default()
            .trim_matches(['<', '>']);
        let path = target.split('#').next().unwrap_or_default();
        if !target.contains("://") && !target.starts_with("mailto:") && path.ends_with(".md") {
            out.push(path.to_owned());
        }
        rest = &rest[end..];
    }
    out
}

/// Inline code spans outside fenced blocks.
fn code_spans(text: &str) -> Vec<String> {
    split_code(&prose(text)).0
}

/// Splits prose into its inline code spans and the text outside them.
fn split_code(prose: &str) -> (Vec<String>, String) {
    let chars: Vec<char> = prose.chars().collect();
    let mut spans = Vec::new();
    let mut outside = String::new();
    let mut index = 0;
    while index < chars.len() {
        if chars[index] != '`' {
            outside.push(chars[index]);
            index += 1;
            continue;
        }
        let run = chars[index..].iter().take_while(|c| **c == '`').count();
        let body_start = index + run;
        let mut cursor = body_start;
        let mut closed = None;
        while cursor < chars.len() {
            if chars[cursor] == '`' {
                let close = chars[cursor..].iter().take_while(|c| **c == '`').count();
                if close == run {
                    closed = Some(cursor);
                    break;
                }
                cursor += close;
            } else {
                cursor += 1;
            }
        }
        let Some(end) = closed else {
            outside.extend(&chars[index..body_start]);
            index = body_start;
            continue;
        };
        spans.push(chars[body_start..end].iter().collect());
        outside.push(' ');
        index = end + run;
    }
    (spans, outside)
}

fn contains_word(haystack: &str, word: &str) -> bool {
    let is_ident = |c: char| c.is_alphanumeric() || c == '_';
    haystack.match_indices(word).any(|(at, _)| {
        let before = haystack[..at].chars().next_back();
        let after = haystack[at + word.len()..].chars().next();
        !before.is_some_and(is_ident) && !after.is_some_and(is_ident)
    })
}

fn is_mentioned(item: &str, spans: &[String]) -> bool {
    let method = item.rsplit_once("::").map(|(_, method)| method);
    spans
        .iter()
        .any(|span| contains_word(span, item) || method.is_some_and(|m| contains_word(span, m)))
}

/// `(area, crates)` for each row of testing.md's compile-time table, from its "Crate" column.
fn guarantee_rows(markdown: &str) -> Vec<(String, Vec<String>)> {
    let Some(section) = markdown.split("\n## Compile-time guarantees").nth(1) else {
        return Vec::new();
    };
    let section = section.split("\n## ").next().unwrap_or_default();
    let rows: Vec<Vec<&str>> = section
        .lines()
        .filter(|line| line.trim_start().starts_with('|'))
        .map(|line| {
            line.trim()
                .trim_matches('|')
                .split('|')
                .map(str::trim)
                .collect()
        })
        .collect();
    let Some((header, body)) = rows.split_first() else {
        return Vec::new();
    };
    let Some(column) = header.iter().position(|cell| cell.starts_with("Crate")) else {
        return Vec::new();
    };
    body.iter()
        .filter(|row| {
            !row.iter()
                .all(|cell| cell.chars().all(|c| c == '-' || c == ':'))
        })
        .filter_map(|row| {
            let crates = row
                .get(column)?
                .split('`')
                .skip(1)
                .step_by(2)
                .filter(|name| name.starts_with("icedwright"))
                .map(str::to_owned)
                .collect();
            Some((row.first()?.to_string(), crates))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gen_docs::Generator;
    use crate::tree::memory::MemTree;

    const MILESTONES_TOML: &str = "order = [\"Core\", \"Tasks\"]\nshipped = [\"Core\"]\n";
    const NAV_TOML: &str = r#"
[[page]]
group = "Start here"
title = "Introduction"
file = "index.md"
milestone = "Core"

[[page]]
group = "Reference"
title = "Locator"
file = "reference/locator.md"
milestone = "Core"

[[page]]
group = "Guides"
title = "Multiple windows"
file = "guides/multiple-windows.md"
milestone = "Tasks"
"#;
    const PAGE: &str = "---\ntitle: T\ndescription: One line.\n---\n\nText.\n";
    const UPSTREAM_TOML_TEXT: &str = "[[change]]\nid = \"clock\"\ntitle = \"t\"\nrepository = \"iced\"\nstate = \"proposed\"\nbefore = \"b\"\nafter = \"a\"\n";
    const UPSTREAM_MD_TEXT: &str = "| # | Id |\n|---|---|\n| 1 | `clock` |\n";

    fn base() -> MemTree {
        MemTree::new(&[
            (MILESTONES, MILESTONES_TOML),
            (NAV, NAV_TOML),
            ("site/index.md", PAGE),
            ("site/reference/locator.md", PAGE),
            (UPSTREAM_TOML, UPSTREAM_TOML_TEXT),
            (UPSTREAM_MD, UPSTREAM_MD_TEXT),
        ])
    }

    fn run_with(tree: &MemTree, config: CoverageConfig, generators: &[&dyn Generator]) -> Report {
        DocsCheck::new(tree, generators, config).run().unwrap()
    }

    fn problems(tree: &MemTree) -> Vec<Problem> {
        run_with(tree, CoverageConfig::default(), &[]).problems
    }

    fn with_crate(tree: &mut MemTree, manifest_extra: &str, lib: &str) {
        tree.insert(
            "crates/icedwright-locator/Cargo.toml",
            &format!("[package]\nname = \"icedwright-locator\"\n{manifest_extra}"),
        );
        tree.insert("crates/icedwright-locator/src/lib.rs", lib);
    }

    fn mapped() -> CoverageConfig {
        CoverageConfig::parse(
            "[[module]]\npath = \"icedwright_locator\"\npage = \"reference/locator.md\"\n",
        )
        .unwrap()
    }

    #[test]
    fn a_clean_tree_has_no_problems() {
        assert_eq!(problems(&base()), []);
    }

    #[test]
    fn an_unmapped_module_is_reported_until_excluded_with_a_reason() {
        let mut tree = base();
        with_crate(&mut tree, "", "pub mod fakes { pub fn a() {} }\n");
        let found = problems(&tree);
        assert!(
            found.contains(&Problem::UnmappedModule {
                module: "icedwright_locator".to_owned()
            }),
            "{found:?}"
        );
        assert!(
            found.contains(&Problem::UnmappedModule {
                module: "icedwright_locator::fakes".to_owned()
            }),
            "{found:?}"
        );

        let config = CoverageConfig::parse(
            "[[exclude]]\nmodule = \"icedwright_locator\"\nreason = \"Root re-exports only.\"\n[[exclude]]\nmodule = \"icedwright_locator::fakes\"\nreason = \"Internal.\"\n",
        )
        .unwrap();
        let report = run_with(&tree, config, &[]);
        assert_eq!(report.problems, []);
        assert_eq!(report.exclusions.len(), 2);
        assert_eq!(report.exclusions[1].reason, "Internal.");
    }

    #[test]
    fn an_exclusion_with_an_empty_reason_is_a_config_error() {
        assert!(CoverageConfig::parse("[[exclude]]\nmodule = \"x\"\nreason = \" \"\n").is_err());
        assert!(CoverageConfig::parse("[[exempt]]\nitem = \"x::y\"\nreason = \"\"\n").is_err());
    }

    #[test]
    fn an_unpublished_crate_is_not_walked() {
        let mut tree = base();
        with_crate(&mut tree, "publish = false\n", "pub fn a() {}\n");
        assert_eq!(problems(&tree), []);
    }

    #[test]
    fn an_unmentioned_item_names_the_page() {
        let mut tree = base();
        with_crate(
            &mut tree,
            "",
            "pub fn first() {}\npub fn second() {}\npub fn third() {}\n",
        );
        tree.insert(
            "site/reference/locator.md",
            &format!("{PAGE}`first` and `second()`.\n"),
        );
        let found = run_with(&tree, mapped(), &[]).problems;
        assert_eq!(
            found,
            [Problem::Unmentioned {
                item: "third".to_owned(),
                module: "icedwright_locator".to_owned(),
                page: "site/reference/locator.md".to_owned()
            }]
        );
    }

    #[test]
    fn an_exempt_item_needs_no_mention() {
        let mut tree = base();
        with_crate(&mut tree, "", "pub fn hidden_helper() {}\n");
        let mut config = mapped();
        config.exempts.push(Exempt {
            item: "icedwright_locator::hidden_helper".to_owned(),
            reason: "r".to_owned(),
        });
        assert_eq!(run_with(&tree, config, &[]).problems, []);
    }

    #[test]
    fn private_hidden_and_crate_visible_items_are_not_collected() {
        let tree = MemTree::new(&[(
            "c/src/lib.rs",
            "mod private { pub fn inner() {} }\n#[doc(hidden)] pub fn hidden() {}\npub(crate) fn internal() {}\npub fn visible() {}\n",
        )]);
        let modules = walk_crate(&tree, "c", "c").unwrap();
        assert_eq!(modules.len(), 1);
        assert_eq!(modules[0].items, ["visible"]);
    }

    #[test]
    fn named_re_exports_count_and_globs_are_reported() {
        let tree = MemTree::new(&[(
            "c/src/lib.rs",
            "mod inner { pub struct Thing; }\npub use inner::Thing;\npub mod all { pub use super::inner::*; }\n",
        )]);
        let modules = walk_crate(&tree, "c", "c").unwrap();
        assert_eq!(modules[0].items, ["Thing"]);
        assert!(modules[1].glob);
    }

    #[test]
    fn inherent_methods_are_collected_and_trait_methods_are_not() {
        let source = "pub struct Locator;\nimpl Locator { pub fn nth(&self) {} fn private(&self) {} }\nimpl Clone for Locator { fn clone(&self) -> Self { Locator } }\n";
        let tree = MemTree::new(&[("c/src/lib.rs", source)]);
        let modules = walk_crate(&tree, "c", "c").unwrap();
        assert_eq!(modules[0].items, ["Locator", "Locator::nth"]);
    }

    #[test]
    fn file_modules_are_followed_from_lib_rs() {
        let tree = MemTree::new(&[
            (
                "c/src/lib.rs",
                "pub mod harness;\n#[macro_export]\nmacro_rules! sel { () => {} }\n",
            ),
            ("c/src/harness.rs", "pub struct Harness;\npub mod config;\n"),
            ("c/src/harness/config/mod.rs", "pub struct HarnessConfig;\n"),
        ]);
        let modules = walk_crate(&tree, "c", "c").unwrap();
        let summary: Vec<(&str, Vec<&str>)> = modules
            .iter()
            .map(|m| {
                (
                    m.path.as_str(),
                    m.items.iter().map(String::as_str).collect(),
                )
            })
            .collect();
        assert_eq!(
            summary,
            [
                ("c", vec!["sel"]),
                ("c::harness", vec!["Harness"]),
                ("c::harness::config", vec!["HarnessConfig"])
            ]
        );
    }

    struct Stub {
        body: &'static str,
    }

    impl Generator for Stub {
        fn name(&self) -> &'static str {
            "stub"
        }
        fn page(&self) -> &str {
            "site/index.md"
        }
        fn render(&self) -> String {
            self.body.to_owned()
        }
    }

    #[test]
    fn a_stale_generated_page_is_reported() {
        let mut tree = base();
        tree.insert(
            "site/index.md",
            &format!("{PAGE}<!-- generated:stub:start -->\nold\n<!-- generated:stub:end -->\n"),
        );
        let stale = Stub { body: "new\n" };
        let found = run_with(&tree, CoverageConfig::default(), &[&stale]).problems;
        assert_eq!(
            found,
            [Problem::GeneratedOutOfDate {
                page: "site/index.md".to_owned(),
                generator: "stub"
            }]
        );
        let fresh = Stub { body: "old\n" };
        assert_eq!(
            run_with(&tree, CoverageConfig::default(), &[&fresh]).problems,
            []
        );
    }

    #[test]
    fn missing_generator_markers_name_the_generator() {
        let stub = Stub { body: "x\n" };
        let found = run_with(&base(), CoverageConfig::default(), &[&stub]).problems;
        let [Problem::BadMarkers { detail }] = found.as_slice() else {
            panic!("{found:?}");
        };
        assert!(detail.contains("`stub`"), "{detail}");
    }

    fn page_with(body: &str) -> MemTree {
        let mut tree = base();
        tree.insert("site/index.md", &format!("{PAGE}{body}"));
        tree
    }

    #[test]
    fn snippet_problems_each_have_their_own_report_and_line() {
        let mut tree = page_with(
            "```rust\n--8<-- \"todo/tests/missing.rs:add\"\n```\n```rust\n--8<-- \"todo/tests/first_test.rs:nope\"\n```\n```rust\n--8<-- \"todo/tests/first_test.rs:add\"\n```\n",
        );
        tree.insert(
            "examples/todo/tests/first_test.rs",
            "// --8<-- [start:add]\nfn a() {}\n// --8<-- [end:add]\n// --8<-- [start:open]\n// --8<-- [start:twice]\n// --8<-- [end:twice]\n// --8<-- [start:twice]\n",
        );
        let found = problems(&tree);
        let file = "examples/todo/tests/first_test.rs".to_owned();
        assert!(
            found.contains(&Problem::DuplicateMarker {
                file: file.clone(),
                section: "twice".to_owned()
            }),
            "{found:?}"
        );
        assert!(
            found.contains(&Problem::UnbalancedMarker {
                file: file.clone(),
                section: "open".to_owned()
            }),
            "{found:?}"
        );
        assert!(found.iter().any(|p| matches!(p, Problem::MissingSnippet { line: 8, detail, .. } if detail.contains("does not exist"))), "{found:?}");
        assert!(found.iter().any(|p| matches!(p, Problem::MissingSnippet { line: 11, detail, .. } if detail.contains("no section `nope`"))), "{found:?}");
        assert!(
            !found
                .iter()
                .any(|p| matches!(p, Problem::UnusedMarker { section, .. } if section == "add")),
            "{found:?}"
        );
    }

    #[test]
    fn an_unused_section_is_reported() {
        let mut tree = base();
        tree.insert(
            "examples/todo/tests/a.rs",
            "// --8<-- [start:lonely]\n// --8<-- [end:lonely]\n",
        );
        assert_eq!(
            problems(&tree),
            [Problem::UnusedMarker {
                file: "examples/todo/tests/a.rs".to_owned(),
                section: "lonely".to_owned()
            }]
        );
    }

    #[test]
    fn snippets_from_crates_must_be_compile_fail_cases() {
        let mut tree = page_with(
            "```rust\n--8<-- \"icedwright/src/lib.rs\"\n```\n```rust\n--8<-- \"icedwright/tests/compile_fail/case.rs\"\n```\n",
        );
        tree.insert("crates/icedwright/src/lib.rs", "");
        tree.insert("crates/icedwright/tests/compile_fail/case.rs", "");
        let found = problems(&tree);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(
            matches!(&found[0], Problem::SnippetNotAllowed { line: 8, .. }),
            "{found:?}"
        );
    }

    #[test]
    fn rust_blocks_hold_one_snippet_line_only() {
        let mut tree = page_with(
            "```rust\n--8<-- \"a.rs\"\nlet x = 1;\n```\n\n```rs\nfn main() {}\n```\n\n```\nuntagged\n```\n\n```sh\ncargo test\ncargo xtask docs-check\n```\n\n    ```rust\n    --8<-- \"a.rs\"\n    ```\n",
        );
        tree.insert("examples/a.rs", "");
        let lines: Vec<usize> = problems(&tree)
            .iter()
            .filter_map(|p| match p {
                Problem::InlineRust { line, .. } => Some(*line),
                _ => None,
            })
            .collect();
        assert_eq!(lines, [7, 12, 16]);
    }

    #[test]
    fn nav_problems_are_reported() {
        let mut tree = base();
        tree.insert("site/orphan.md", PAGE);
        tree.insert("site/index.md", "No front matter.\n");
        tree.insert(NAV, &format!("{NAV_TOML}\n[[page]]\ngroup = \"Guides\"\ntitle = \"Time\"\nfile = \"guides/time.md\"\nmilestone = \"Core\"\n"));
        let found = problems(&tree);
        assert!(
            found.contains(&Problem::NotInNav {
                page: "site/orphan.md".to_owned()
            }),
            "{found:?}"
        );
        assert!(
            found.contains(&Problem::NavTargetMissing {
                entry: "Time".to_owned(),
                file: "guides/time.md".to_owned()
            }),
            "{found:?}"
        );
        assert!(
            found.contains(&Problem::MissingDescription {
                page: "site/index.md".to_owned()
            }),
            "{found:?}"
        );
    }

    #[test]
    fn a_preview_page_may_be_missing() {
        let mut tree = base();
        tree.insert(
            MILESTONES,
            "order = [\"Core\", \"Tasks\"]\npreview = [\"Core\"]\n",
        );
        tree.insert(NAV, &format!("{NAV_TOML}\n[[page]]\ngroup = \"Guides\"\ntitle = \"Time\"\nfile = \"guides/time.md\"\nmilestone = \"Core\"\n"));
        assert_eq!(problems(&tree), []);
    }

    #[test]
    fn a_link_to_an_unshipped_page_is_a_forward_link_until_it_ships() {
        let mut tree = page_with(
            "See [windows](guides/multiple-windows.md#focus) and `[not a link](guides/multiple-windows.md)`.\n",
        );
        tree.insert("site/guides/multiple-windows.md", PAGE);
        assert_eq!(
            problems(&tree),
            [Problem::ForwardLink {
                from: "site/index.md".to_owned(),
                to: "site/guides/multiple-windows.md".to_owned(),
                milestone: "Tasks".to_owned()
            }]
        );
        tree.insert(
            MILESTONES,
            "order = [\"Core\", \"Tasks\"]\nshipped = [\"Core\", \"Tasks\"]\n",
        );
        assert_eq!(problems(&tree), []);
    }

    #[test]
    fn an_unshipped_page_may_link_anywhere() {
        let mut tree = base();
        tree.insert(
            "site/guides/multiple-windows.md",
            &format!("{PAGE}[x](../index.md)\n"),
        );
        assert_eq!(problems(&tree), []);
    }

    #[test]
    fn a_guarantee_row_without_a_case_is_reported() {
        let mut tree = base();
        with_crate(&mut tree, "", "");
        tree.insert(
            TESTING_MD,
            "# T\n\n## Compile-time guarantees\n\n| Area | Cases | Crate (home) | From |\n|---|---|---|---|\n| roles | `get_by_role(Role::Button)` | `icedwright-locator` | x |\n| audits | x | `icedwright-audit` | y |\n\n## Next\n",
        );
        let config =
            CoverageConfig::parse("[[exclude]]\nmodule = \"icedwright_locator\"\nreason = \"r\"\n")
                .unwrap();
        let found = run_with(&tree, config.clone(), &[]).problems;
        assert_eq!(
            found,
            [Problem::UncoveredGuarantee {
                crate_name: "icedwright-locator".to_owned(),
                row: "roles".to_owned()
            }]
        );
        tree.insert(
            "crates/icedwright-locator/tests/compile_fail/role_enum.rs",
            "",
        );
        assert_eq!(run_with(&tree, config, &[]).problems, []);
    }

    #[test]
    fn upstream_ids_must_match_both_ways() {
        let mut tree = base();
        tree.insert(UPSTREAM_MD, "| 1 | `clock` |\n| 2 | `track-caller` |\n");
        tree.insert(
            UPSTREAM_TOML,
            &UPSTREAM_TOML_TEXT.replace("clock", "accesskit"),
        );
        let found = problems(&tree);
        assert!(found.contains(&Problem::UpstreamMismatch {
            id: "track-caller".to_owned(),
            missing_from: UPSTREAM_TOML.to_owned()
        }));
        assert!(found.contains(&Problem::UpstreamMismatch {
            id: "accesskit".to_owned(),
            missing_from: UPSTREAM_MD.to_owned()
        }));
    }

    #[test]
    fn report_paths_use_forward_slashes() {
        let mut tree = base();
        tree.insert("site/guides/deep/orphan.md", PAGE);
        let rendered: Vec<String> = problems(&tree).iter().map(ToString::to_string).collect();
        assert_eq!(
            rendered,
            ["site/guides/deep/orphan.md has no entry in site/nav.toml"]
        );
    }

    #[test]
    fn code_spans_and_words() {
        let spans = code_spans("Use `Locator::nth` and ``a `b` c``.\n```rust\n`inside`\n```\n");
        assert_eq!(spans, ["Locator::nth", "a `b` c"]);
        assert!(is_mentioned("Locator::nth", &spans));
        assert!(!is_mentioned("Locator::n", &spans));
        assert!(contains_word("h.nth(2)", "nth"));
        assert!(!contains_word("nth_child", "nth"));
    }
}
