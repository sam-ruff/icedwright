//! `cargo xtask lint-seeds`: every `proptest!` block sets `#![proptest_config(seeded(..))]` and
//! every `TestRunner` is built from `seeded`, so CI never draws a fresh seed.

use proc_macro2::{Delimiter, TokenStream, TokenTree};
use quote::ToTokens;
use syn::visit::{self, Visit};

use crate::error::Result;
use crate::rust::{self, Finding, contains_ident, line_of};
use crate::tree::Tree;

const RUNNER_CONSTRUCTORS: &[&str] = &["new", "new_with_rng", "default", "deterministic"];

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
    let mut findings = Vec::new();
    for file in rust::rust_files(tree, &["crates", "examples", "xtask"], |_| true)? {
        findings.extend(check_source(&file, &tree.read(&file)?)?);
    }
    Ok(findings)
}

/// True when the block opens with `#![proptest_config(..)]` and that config calls `seeded`.
fn block_is_seeded(tokens: &TokenStream) -> bool {
    let mut tokens = tokens.clone().into_iter();
    let (
        Some(TokenTree::Punct(pound)),
        Some(TokenTree::Punct(bang)),
        Some(TokenTree::Group(group)),
    ) = (tokens.next(), tokens.next(), tokens.next())
    else {
        return false;
    };
    if pound.as_char() != '#' || bang.as_char() != '!' || group.delimiter() != Delimiter::Bracket {
        return false;
    }
    let inner = group.stream();
    let starts_with_config = matches!(inner.clone().into_iter().next(), Some(TokenTree::Ident(ident)) if ident == "proptest_config");
    starts_with_config && contains_ident(&inner, "seeded")
}

struct Finder<'a> {
    file: &'a str,
    findings: Vec<Finding>,
}

impl<'ast> Visit<'ast> for Finder<'_> {
    fn visit_macro(&mut self, node: &'ast syn::Macro) {
        let is_proptest = node
            .path
            .segments
            .last()
            .is_some_and(|segment| segment.ident == "proptest");
        if is_proptest && !block_is_seeded(&node.tokens) {
            self.findings.push(Finding {
                file: self.file.to_owned(),
                line: line_of(&node.path),
                message: "proptest! block must start with #![proptest_config(seeded(..))]"
                    .to_owned(),
            });
        }
        visit::visit_macro(self, node);
    }

    fn visit_expr_call(&mut self, node: &'ast syn::ExprCall) {
        if let syn::Expr::Path(path) = node.func.as_ref() {
            let segments: Vec<String> = path
                .path
                .segments
                .iter()
                .map(|s| s.ident.to_string())
                .collect();
            let builds_runner = matches!(
                segments.as_slice(),
                [.., runner, constructor] if runner == "TestRunner" && RUNNER_CONSTRUCTORS.contains(&constructor.as_str())
            );
            let seeded = node
                .args
                .iter()
                .any(|arg| contains_ident(&arg.to_token_stream(), "seeded"));
            if builds_runner && !seeded {
                self.findings.push(Finding {
                    file: self.file.to_owned(),
                    line: line_of(&node.func),
                    message: "TestRunner must be built with a config from seeded(..)".to_owned(),
                });
            }
        }
        visit::visit_expr_call(self, node);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_seeded_block_passes() {
        let source = r#"
proptest! {
    #![proptest_config(seeded("parses_any_selector"))]
    #[test]
    fn parses_any_selector(s in ".*") {}
}
"#;
        assert_eq!(check_source("a.rs", source).unwrap(), []);
    }

    #[test]
    fn a_block_without_config_fails() {
        let source = "proptest! {\n    #[test]\n    fn x(a in 0..1u8) {}\n}\n";
        let findings = check_source("a.rs", source).unwrap();
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0].line, 1);
    }

    #[test]
    fn a_config_without_seeded_fails() {
        let source = "proptest! {\n    #![proptest_config(ProptestConfig::with_cases(10))]\n    #[test]\n    fn x(a in 0..1u8) {}\n}\n";
        assert_eq!(check_source("a.rs", source).unwrap().len(), 1);
    }

    #[test]
    fn a_qualified_macro_path_is_checked_too() {
        let source = "fn f() { proptest::proptest! { #[test] fn x(a in 0..1u8) {} } }";
        assert_eq!(check_source("a.rs", source).unwrap().len(), 1);
    }

    #[test]
    fn test_runners_need_seeded() {
        let source = r#"
fn a() { let _ = TestRunner::new(seeded("a")); }
fn b() { let _ = proptest::test_runner::TestRunner::default(); }
fn c() { let _ = TestRunner::new(Config::default()); }
"#;
        let findings = check_source("a.rs", source).unwrap();
        let lines: Vec<usize> = findings.iter().map(|f| f.line).collect();
        assert_eq!(lines, [3, 4]);
    }
}
