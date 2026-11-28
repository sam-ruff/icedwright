//! `cargo xtask lint-must-use`: every public `*Handle`, `*Builder`, `Expect*`, `*Report` and
//! `*Config` type carries `#[must_use]`, and no impl block does, since it has no effect there.

use syn::visit::{self, Visit};

use crate::error::Result;
use crate::rust::{self, Finding, has_attr, line_of, type_name};
use crate::tree::Tree;

const SUFFIXES: &[&str] = &["Handle", "Builder", "Report", "Config"];
const PREFIXES: &[&str] = &["Expect"];

pub fn needs_must_use(name: &str) -> bool {
    SUFFIXES.iter().any(|suffix| name.ends_with(suffix))
        || PREFIXES.iter().any(|prefix| name.starts_with(prefix))
}

pub fn check_source(file: &str, source: &str) -> Result<Vec<Finding>> {
    let parsed = rust::parse(file, source)?;
    let mut finder = Finder {
        file,
        findings: Vec::new(),
    };
    finder.visit_file(&parsed);
    Ok(finder.findings)
}

pub fn run(tree: &dyn Tree) -> Result<Vec<Finding>> {
    let files = rust::rust_files(tree, &["crates"], |path| {
        path.split('/').nth(2) == Some("src")
    })?;
    let mut findings = Vec::new();
    for file in files {
        findings.extend(check_source(&file, &tree.read(&file)?)?);
    }
    Ok(findings)
}

struct Finder<'a> {
    file: &'a str,
    findings: Vec<Finding>,
}

impl Finder<'_> {
    fn check_type(&mut self, vis: &syn::Visibility, ident: &syn::Ident, attrs: &[syn::Attribute]) {
        let public = matches!(vis, syn::Visibility::Public(_));
        let name = ident.to_string();
        if public && needs_must_use(&name) && !has_attr(attrs, "must_use") {
            self.findings.push(Finding {
                file: self.file.to_owned(),
                line: line_of(ident),
                message: format!("public type `{name}` needs #[must_use]"),
            });
        }
    }
}

impl<'ast> Visit<'ast> for Finder<'_> {
    fn visit_item_struct(&mut self, node: &'ast syn::ItemStruct) {
        self.check_type(&node.vis, &node.ident, &node.attrs);
        visit::visit_item_struct(self, node);
    }

    fn visit_item_enum(&mut self, node: &'ast syn::ItemEnum) {
        self.check_type(&node.vis, &node.ident, &node.attrs);
        visit::visit_item_enum(self, node);
    }

    fn visit_item_union(&mut self, node: &'ast syn::ItemUnion) {
        self.check_type(&node.vis, &node.ident, &node.attrs);
        visit::visit_item_union(self, node);
    }

    fn visit_item_impl(&mut self, node: &'ast syn::ItemImpl) {
        if has_attr(&node.attrs, "must_use") {
            self.findings.push(Finding {
                file: self.file.to_owned(),
                line: line_of(&node.impl_token),
                message: format!(
                    "#[must_use] on the impl block for `{}` does nothing; put it on the type or each function",
                    type_name(&node.self_ty)
                ),
            });
        }
        visit::visit_item_impl(self, node);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tree::memory::MemTree;

    #[test]
    fn names_follow_the_plan() {
        for name in [
            "Handle",
            "LocatorHandle",
            "HarnessBuilder",
            "ExpectLocator",
            "Expectation",
            "AuditReport",
            "HarnessConfig",
        ] {
            assert!(needs_must_use(name), "{name}");
        }
        for name in ["Harness", "Handler", "Configure", "Unexpected"] {
            assert!(!needs_must_use(name), "{name}");
        }
    }

    #[test]
    fn a_public_handle_without_must_use_fails() {
        let findings = check_source(
            "a.rs",
            "pub struct RemoteHandle;\n#[must_use]\npub struct Handle;\n",
        )
        .unwrap();
        assert_eq!(findings.len(), 1);
        assert!(findings[0].message.contains("RemoteHandle"));
    }

    #[test]
    fn private_and_crate_types_are_not_checked() {
        assert_eq!(
            check_source(
                "a.rs",
                "struct InnerConfig;\npub(crate) struct OtherConfig;\n"
            )
            .unwrap(),
            []
        );
    }

    #[test]
    fn must_use_on_an_impl_block_fails() {
        let findings = check_source(
            "a.rs",
            "#[must_use]\npub struct HarnessConfig;\n#[must_use]\nimpl HarnessConfig {}\n",
        )
        .unwrap();
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0].line, 4);
        assert!(findings[0].message.contains("impl block"));
    }

    #[test]
    fn only_crate_sources_are_scanned() {
        let tree = MemTree::new(&[
            ("crates/a/src/lib.rs", "pub struct AReport;"),
            ("crates/a/tests/it.rs", "pub struct TestReport;"),
            ("examples/b/src/lib.rs", "pub struct BReport;"),
        ]);
        let findings = run(&tree).unwrap();
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0].file, "crates/a/src/lib.rs");
    }
}
