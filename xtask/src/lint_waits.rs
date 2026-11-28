//! `cargo xtask lint-waits`: every `#[expect(clippy::disallowed_methods, ..)]` in the workspace
//! has a reason and an entry in `xtask/allowed-waits.txt`, and no entry is stale.

use std::collections::BTreeSet;

use syn::visit::{self, Visit};

use crate::error::Result;
use crate::rust::{self, Finding, attr_named, contains_ident, line_of, type_name};
use crate::tree::Tree;

pub const ALLOWLIST: &str = "xtask/allowed-waits.txt";

/// One `disallowed_methods` exception, keyed by its file and the item path that carries it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Exception {
    pub file: String,
    pub item: String,
    pub line: usize,
    pub kind: Kind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Expect { has_reason: bool },
    Allow,
}

pub fn find_exceptions(file: &str, source: &str) -> Result<Vec<Exception>> {
    let parsed = rust::parse(file, source)?;
    let mut finder = Finder {
        file,
        stack: Vec::new(),
        found: Vec::new(),
    };
    finder.visit_file(&parsed);
    Ok(finder.found)
}

/// Reads the allowlist: one `<file> <item>` pair per line, `#` starting a comment.
pub fn parse_allowlist(text: &str) -> BTreeSet<(String, String)> {
    text.lines()
        .map(|line| line.split('#').next().unwrap_or_default().trim())
        .filter(|line| !line.is_empty())
        .filter_map(|line| {
            let (file, item) = line.split_once(char::is_whitespace)?;
            Some((file.to_owned(), item.trim().to_owned()))
        })
        .collect()
}

pub fn check(exceptions: &[Exception], allowed: &BTreeSet<(String, String)>) -> Vec<Finding> {
    let mut findings = Vec::new();
    let mut seen = BTreeSet::new();
    for exception in exceptions {
        let finding = |message: String| Finding {
            file: exception.file.clone(),
            line: exception.line,
            message,
        };
        match exception.kind {
            Kind::Allow => findings.push(finding(
                "use #[expect(clippy::disallowed_methods, reason = \"...\")] rather than allow, so a stale exception fails".to_owned(),
            )),
            Kind::Expect { has_reason: false } => {
                findings.push(finding("the disallowed_methods expectation needs a reason".to_owned()));
            }
            Kind::Expect { has_reason: true } => {}
        }
        let key = (exception.file.clone(), exception.item.clone());
        if !allowed.contains(&key) {
            findings.push(finding(format!(
                "`{}` reads the real clock or sleeps; add `{} {}` to {ALLOWLIST} only if it runs on the virtual clock",
                exception.item, exception.file, exception.item
            )));
        }
        seen.insert(key);
    }
    for (file, item) in allowed.difference(&seen) {
        findings.push(Finding {
            file: ALLOWLIST.to_owned(),
            line: 0,
            message: format!(
                "`{file} {item}` is listed but no such exception exists; remove the line"
            ),
        });
    }
    findings
}

pub fn run(tree: &dyn Tree) -> Result<Vec<Finding>> {
    let files = rust::rust_files(tree, &["crates", "examples", "xtask"], |path| {
        !path.starts_with("examples/leaky/")
    })?;
    let mut exceptions = Vec::new();
    for file in files {
        exceptions.extend(find_exceptions(&file, &tree.read(&file)?)?);
    }
    let allowed = if tree.is_file(ALLOWLIST) {
        parse_allowlist(&tree.read(ALLOWLIST)?)
    } else {
        BTreeSet::new()
    };
    Ok(check(&exceptions, &allowed))
}

struct Finder<'a> {
    file: &'a str,
    stack: Vec<String>,
    found: Vec<Exception>,
}

impl Finder<'_> {
    fn scoped(&mut self, name: String, walk: impl FnOnce(&mut Self)) {
        self.stack.push(name);
        walk(self);
        self.stack.pop();
    }
}

impl<'ast> Visit<'ast> for Finder<'_> {
    fn visit_attribute(&mut self, attr: &'ast syn::Attribute) {
        let kind = if attr_named(attr, "expect") {
            Kind::Expect { has_reason: false }
        } else if attr_named(attr, "allow") {
            Kind::Allow
        } else {
            return;
        };
        let syn::Meta::List(list) = &attr.meta else {
            return;
        };
        if !contains_ident(&list.tokens, "disallowed_methods") {
            return;
        }
        let kind = match kind {
            Kind::Expect { .. } => Kind::Expect {
                has_reason: contains_ident(&list.tokens, "reason"),
            },
            Kind::Allow => Kind::Allow,
        };
        let item = if self.stack.is_empty() {
            "(file)".to_owned()
        } else {
            self.stack.join("::")
        };
        self.found.push(Exception {
            file: self.file.to_owned(),
            item,
            line: line_of(attr),
            kind,
        });
    }

    fn visit_item_fn(&mut self, node: &'ast syn::ItemFn) {
        self.scoped(node.sig.ident.to_string(), |v| {
            visit::visit_item_fn(v, node)
        });
    }

    fn visit_impl_item_fn(&mut self, node: &'ast syn::ImplItemFn) {
        self.scoped(node.sig.ident.to_string(), |v| {
            visit::visit_impl_item_fn(v, node)
        });
    }

    fn visit_trait_item_fn(&mut self, node: &'ast syn::TraitItemFn) {
        self.scoped(node.sig.ident.to_string(), |v| {
            visit::visit_trait_item_fn(v, node)
        });
    }

    fn visit_item_impl(&mut self, node: &'ast syn::ItemImpl) {
        self.scoped(type_name(&node.self_ty), |v| {
            visit::visit_item_impl(v, node)
        });
    }

    fn visit_item_mod(&mut self, node: &'ast syn::ItemMod) {
        self.scoped(node.ident.to_string(), |v| visit::visit_item_mod(v, node));
    }

    fn visit_item_trait(&mut self, node: &'ast syn::ItemTrait) {
        self.scoped(node.ident.to_string(), |v| visit::visit_item_trait(v, node));
    }

    fn visit_item_struct(&mut self, node: &'ast syn::ItemStruct) {
        self.scoped(node.ident.to_string(), |v| {
            visit::visit_item_struct(v, node)
        });
    }

    fn visit_item_enum(&mut self, node: &'ast syn::ItemEnum) {
        self.scoped(node.ident.to_string(), |v| visit::visit_item_enum(v, node));
    }

    fn visit_item_const(&mut self, node: &'ast syn::ItemConst) {
        self.scoped(node.ident.to_string(), |v| visit::visit_item_const(v, node));
    }

    fn visit_item_static(&mut self, node: &'ast syn::ItemStatic) {
        self.scoped(node.ident.to_string(), |v| {
            visit::visit_item_static(v, node)
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tree::memory::MemTree;

    const CLOCK: &str = r#"
pub struct Clock;

impl Clock {
    #[expect(clippy::disallowed_methods, reason = "the hang detector runs on real time")]
    pub fn real_now() -> std::time::Instant {
        std::time::Instant::now()
    }
}
"#;

    #[test]
    fn an_exception_is_named_by_its_impl_and_method() {
        let found = find_exceptions("crates/a/src/clock.rs", CLOCK).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].item, "Clock::real_now");
        assert_eq!(found[0].kind, Kind::Expect { has_reason: true });
        assert_eq!(found[0].line, 5);
    }

    #[test]
    fn a_listed_exception_passes() {
        let tree = MemTree::new(&[
            ("crates/a/src/clock.rs", CLOCK),
            (
                ALLOWLIST,
                "# file item\ncrates/a/src/clock.rs Clock::real_now\n",
            ),
        ]);
        assert_eq!(run(&tree).unwrap(), []);
    }

    #[test]
    fn an_unlisted_exception_fails() {
        let tree = MemTree::new(&[("crates/a/src/clock.rs", CLOCK), (ALLOWLIST, "")]);
        let findings = run(&tree).unwrap();
        assert_eq!(findings.len(), 1);
        assert!(
            findings[0].message.contains("Clock::real_now"),
            "{}",
            findings[0]
        );
    }

    #[test]
    fn a_stale_entry_fails() {
        let tree = MemTree::new(&[(ALLOWLIST, "crates/a/src/gone.rs Gone::now\n")]);
        let findings = run(&tree).unwrap();
        assert_eq!(findings.len(), 1);
        assert!(findings[0].message.contains("no such exception"));
    }

    #[test]
    fn allow_and_a_missing_reason_fail_even_when_listed() {
        let source = "#[allow(clippy::disallowed_methods)] fn a() {}\n#[expect(clippy::disallowed_methods)] fn b() {}\n";
        let found = find_exceptions("x.rs", source).unwrap();
        let allowed = parse_allowlist("x.rs a\nx.rs b\n");
        let findings = check(&found, &allowed);
        assert_eq!(findings.len(), 2);
        assert!(findings[0].message.contains("rather than allow"));
        assert!(findings[1].message.contains("needs a reason"));
    }

    #[test]
    fn other_expectations_are_ignored() {
        let found =
            find_exceptions("x.rs", "#[expect(dead_code, reason = \"x\")] fn a() {}").unwrap();
        assert_eq!(found, []);
    }

    #[test]
    fn the_leaky_workspace_and_compile_fail_cases_are_not_scanned() {
        let tree = MemTree::new(&[
            ("examples/leaky/src/lib.rs", CLOCK),
            ("crates/a/tests/compile_fail/case.rs", CLOCK),
        ]);
        assert_eq!(run(&tree).unwrap(), []);
    }
}
