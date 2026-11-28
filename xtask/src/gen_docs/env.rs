//! The Environment variables reference. The variable names and the crates that read them come
//! from scanning every crate's non-test source with `syn`; what each one takes and does comes
//! from `site/env.toml`. A variable in one and not the other is an error, so a new variable
//! cannot ship undocumented.

use std::collections::{BTreeMap, BTreeSet};

use proc_macro2::{TokenStream, TokenTree};
use serde::Deserialize;
use syn::visit::{self, Visit};

use super::{Generator, code, table};
use crate::error::{Error, Result};
use crate::rust;
use crate::tree::Tree;

pub const DESCRIPTIONS: &str = "site/env.toml";
const PREFIX: &str = "ICEDWRIGHT_";

/// One variable as `site/env.toml` describes it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Described {
    pub name: String,
    pub values: String,
    pub default: String,
    pub does: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct DescriptionFile {
    var: Vec<Described>,
}

/// One row: the description and the crates whose source names the variable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnvRow {
    pub described: Described,
    pub crates: Vec<String>,
}

/// Every `ICEDWRIGHT_*` string literal in non-test source under `crates/*/src`, with the
/// crates it appears in.
pub fn scan(tree: &dyn Tree) -> Result<BTreeMap<String, BTreeSet<String>>> {
    let files = rust::rust_files(tree, &["crates"], |path| {
        let parts: Vec<&str> = path.split('/').collect();
        matches!(parts.as_slice(), ["crates", _, "src", ..]) && !path.ends_with("/tests.rs")
    })?;
    let mut found: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for path in files {
        let Some(crate_name) = path.split('/').nth(1) else {
            continue;
        };
        let file = rust::parse(&path, &tree.read(&path)?)?;
        let mut names = Names::default();
        names.visit_file(&file);
        for name in names.0 {
            found.entry(name).or_default().insert(crate_name.to_owned());
        }
    }
    Ok(found)
}

/// Joins the scanned names with their descriptions, in the descriptions' order.
pub fn rows(
    descriptions: &str,
    scanned: &BTreeMap<String, BTreeSet<String>>,
) -> Result<Vec<EnvRow>> {
    let file: DescriptionFile =
        toml::from_str(descriptions).map_err(|e| Error::new(format!("{DESCRIPTIONS}: {e}")))?;
    let described: BTreeSet<&str> = file.var.iter().map(|var| var.name.as_str()).collect();
    if let Some(missing) = scanned
        .keys()
        .find(|name| !described.contains(name.as_str()))
    {
        return Err(Error::new(format!(
            "{missing} is read in {} but {DESCRIPTIONS} does not describe it",
            scanned[missing]
                .iter()
                .map(|c| format!("crates/{c}"))
                .collect::<Vec<_>>()
                .join(", ")
        )));
    }
    file.var
        .into_iter()
        .map(|described| {
            let crates = scanned.get(&described.name).ok_or_else(|| {
                Error::new(format!(
                    "{DESCRIPTIONS} describes {} but no crate reads it",
                    described.name
                ))
            })?;
            Ok(EnvRow {
                crates: crates.iter().cloned().collect(),
                described,
            })
        })
        .collect()
}

pub fn load(tree: &dyn Tree) -> Result<Vec<EnvRow>> {
    rows(&tree.read(DESCRIPTIONS)?, &scan(tree)?)
}

#[derive(Default)]
struct Names(BTreeSet<String>);

impl Names {
    fn add(&mut self, text: &str) {
        let is_name = text
            .strip_prefix(PREFIX)
            .is_some_and(|rest| !rest.is_empty() && rest.chars().all(is_name_char));
        if is_name {
            self.0.insert(text.to_owned());
        }
    }

    fn tokens(&mut self, tokens: &TokenStream) {
        for token in tokens.clone() {
            match token {
                TokenTree::Literal(literal) => {
                    let text = literal.to_string();
                    if let Some(inner) = text.strip_prefix('"').and_then(|t| t.strip_suffix('"')) {
                        self.add(inner);
                    }
                }
                TokenTree::Group(group) => self.tokens(&group.stream()),
                _ => {}
            }
        }
    }
}

fn is_name_char(c: char) -> bool {
    c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_'
}

fn is_test_only(attrs: &[syn::Attribute]) -> bool {
    attrs.iter().any(|attr| {
        if rust::attr_named(attr, "test") {
            return true;
        }
        let syn::Meta::List(list) = &attr.meta else {
            return false;
        };
        list.path.is_ident("cfg") && list.tokens.to_string() == "test"
    })
}

impl<'ast> Visit<'ast> for Names {
    fn visit_item_mod(&mut self, item: &'ast syn::ItemMod) {
        if !is_test_only(&item.attrs) {
            visit::visit_item_mod(self, item);
        }
    }

    fn visit_item_fn(&mut self, item: &'ast syn::ItemFn) {
        if !is_test_only(&item.attrs) {
            visit::visit_item_fn(self, item);
        }
    }

    fn visit_impl_item_fn(&mut self, item: &'ast syn::ImplItemFn) {
        if !is_test_only(&item.attrs) {
            visit::visit_impl_item_fn(self, item);
        }
    }

    fn visit_lit_str(&mut self, literal: &'ast syn::LitStr) {
        self.add(&literal.value());
    }

    fn visit_macro(&mut self, mac: &'ast syn::Macro) {
        self.tokens(&mac.tokens);
    }
}

#[derive(Debug)]
pub struct EnvGenerator {
    rows: Vec<EnvRow>,
}

impl EnvGenerator {
    pub const PAGE: &str = "site/reference/environment-variables.md";

    pub fn new(rows: Vec<EnvRow>) -> Self {
        Self { rows }
    }
}

impl Generator for EnvGenerator {
    fn name(&self) -> &'static str {
        "env"
    }

    fn page(&self) -> &str {
        Self::PAGE
    }

    fn render(&self) -> String {
        let rows: Vec<Vec<String>> = self
            .rows
            .iter()
            .map(|row| {
                vec![
                    code(&row.described.name),
                    row.described.values.clone(),
                    row.described.default.clone(),
                    row.crates
                        .iter()
                        .map(|name| code(name))
                        .collect::<Vec<_>>()
                        .join(", "),
                    row.described.does.clone(),
                ]
            })
            .collect();
        table(
            &["Variable", "Values", "Default", "Read by", "What it does"],
            &rows,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tree::memory::MemTree;

    const SOURCE: &str = r#"
const TRACE: &str = "ICEDWRIGHT_TRACE";
fn seed() -> Option<String> {
    std::env::var("ICEDWRIGHT_SEED").ok()
}
fn message() -> String {
    format!("{}", "ICEDWRIGHT_OUT_DIR")
}
fn prefix(name: &str) -> bool {
    name.starts_with("ICEDWRIGHT_")
}
#[cfg(test)]
mod tests {
    const MISSPELT: &str = "ICEDWRIGHT_TRACES";
}
#[test]
fn reads() {
    let _ = "ICEDWRIGHT_NOT_REAL";
}
"#;

    fn tree() -> MemTree {
        MemTree::new(&[
            ("crates/icedwright/src/config.rs", SOURCE),
            (
                "crates/icedwright-cli/src/system.rs",
                "fn out() { get(\"ICEDWRIGHT_OUT_DIR\"); }",
            ),
            (
                "crates/icedwright/src/expect/tests.rs",
                "const X: &str = \"ICEDWRIGHT_IN_TESTS\";",
            ),
            (
                "crates/icedwright/tests/env.rs",
                "const X: &str = \"ICEDWRIGHT_INTEGRATION\";",
            ),
        ])
    }

    #[test]
    fn scanning_finds_names_outside_tests_and_their_crates() {
        let found = scan(&tree()).unwrap();
        let names: Vec<(&str, Vec<&str>)> = found
            .iter()
            .map(|(name, crates)| (name.as_str(), crates.iter().map(String::as_str).collect()))
            .collect();
        assert_eq!(
            names,
            [
                ("ICEDWRIGHT_OUT_DIR", vec!["icedwright", "icedwright-cli"]),
                ("ICEDWRIGHT_SEED", vec!["icedwright"]),
                ("ICEDWRIGHT_TRACE", vec!["icedwright"]),
            ]
        );
    }

    const DESCRIBED: &str = r#"
[[var]]
name = "ICEDWRIGHT_OUT_DIR"
values = "a directory path"
default = "`target/icedwright`"
does = "where output goes"

[[var]]
name = "ICEDWRIGHT_TRACE"
values = "`off`, `always`"
default = "`off`"
does = "when a trace is written"
"#;

    #[test]
    fn rows_follow_the_descriptions_and_render_a_table() {
        let mut scanned = scan(&tree()).unwrap();
        scanned.remove("ICEDWRIGHT_SEED");
        let rows = rows(DESCRIBED, &scanned).unwrap();
        assert_eq!(
            EnvGenerator::new(rows).render(),
            "| Variable | Values | Default | Read by | What it does |\n|---|---|---|---|---|\n\
             | `ICEDWRIGHT_OUT_DIR` | a directory path | `target/icedwright` | `icedwright`, `icedwright-cli` | where output goes |\n\
             | `ICEDWRIGHT_TRACE` | `off`, `always` | `off` | `icedwright` | when a trace is written |\n"
        );
    }

    #[test]
    fn an_undescribed_variable_is_an_error() {
        let Err(error) = rows(DESCRIBED, &scan(&tree()).unwrap()) else {
            panic!("an undescribed variable passed");
        };
        assert!(error.to_string().contains("ICEDWRIGHT_SEED"), "{error}");
    }

    #[test]
    fn a_described_variable_nothing_reads_is_an_error() {
        let mut scanned = scan(&tree()).unwrap();
        scanned.remove("ICEDWRIGHT_SEED");
        scanned.remove("ICEDWRIGHT_TRACE");
        let Err(error) = rows(DESCRIBED, &scanned) else {
            panic!("a stale description passed");
        };
        assert!(error.to_string().contains("ICEDWRIGHT_TRACE"), "{error}");
    }
}
