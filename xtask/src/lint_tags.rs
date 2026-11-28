//! `cargo xtask lint-tags`: every test function under `examples/*/tests/` carries a
//! `// milestone: <name>` comment naming a milestone from `site/milestones.toml`.

use syn::spanned::Spanned;
use syn::visit::{self, Visit};

use crate::error::Result;
use crate::milestones::{MILESTONES, Milestones};
use crate::rust::{self, Finding, attr_named, line_of};
use crate::tree::Tree;

const TAG: &str = "// milestone:";

pub fn check_source(file: &str, source: &str, milestones: &[String]) -> Result<Vec<Finding>> {
    let parsed = rust::parse(file, source)?;
    let mut finder = Finder { tests: Vec::new() };
    finder.visit_file(&parsed);
    let lines: Vec<&str> = source.lines().collect();
    let mut findings = Vec::new();
    for test in finder.tests {
        let finding = |message: String| Finding {
            file: file.to_owned(),
            line: test.fn_line,
            message,
        };
        match find_tag(&lines, test.first_line, test.fn_line) {
            None => findings.push(finding(format!(
                "test `{}` needs a `{TAG} <name>` comment above it, naming the milestone of the latest feature it uses",
                test.name
            ))),
            Some(tag) if !milestones.contains(&tag) => findings.push(finding(format!(
                "test `{}` is tagged `{tag}`, which is not a milestone in {MILESTONES}",
                test.name
            ))),
            Some(_) => {}
        }
    }
    Ok(findings)
}

pub fn run(tree: &dyn Tree) -> Result<Vec<Finding>> {
    let milestones = Milestones::load(tree)?;
    let files = rust::rust_files(tree, &["examples"], |path| {
        let mut parts = path.split('/');
        parts.nth(2) == Some("tests")
    })?;
    let mut findings = Vec::new();
    for file in files {
        findings.extend(check_source(&file, &tree.read(&file)?, &milestones.order)?);
    }
    Ok(findings)
}

/// Looks for the tag in the comment block directly above the test's first attribute, and in
/// the lines between that attribute and `fn`. Lines are 1-based, as spans report them.
fn find_tag(lines: &[&str], first_line: usize, fn_line: usize) -> Option<String> {
    let tag_of = |line: &str| {
        line.trim()
            .strip_prefix(TAG)
            .map(|rest| rest.trim().to_owned())
    };
    let between = lines
        .get(first_line.saturating_sub(1)..fn_line.min(lines.len()))
        .unwrap_or_default();
    if let Some(tag) = between.iter().find_map(|line| tag_of(line)) {
        return Some(tag);
    }
    let above = lines
        .get(..first_line.saturating_sub(1))
        .unwrap_or_default();
    above
        .iter()
        .rev()
        .take_while(|line| line.trim().starts_with("//") || line.trim().starts_with("#["))
        .find_map(|line| tag_of(line))
}

struct TestFn {
    name: String,
    first_line: usize,
    fn_line: usize,
}

struct Finder {
    tests: Vec<TestFn>,
}

impl<'ast> Visit<'ast> for Finder {
    fn visit_item_fn(&mut self, node: &'ast syn::ItemFn) {
        if node.attrs.iter().any(|attr| attr_named(attr, "test")) {
            let fn_line = line_of(&node.sig.fn_token);
            let first_line = node
                .attrs
                .iter()
                .map(|attr| attr.span().start().line)
                .min()
                .unwrap_or(fn_line);
            self.tests.push(TestFn {
                name: node.sig.ident.to_string(),
                first_line,
                fn_line,
            });
        }
        visit::visit_item_fn(self, node);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn milestones() -> Vec<String> {
        vec!["Core".to_owned(), "Tasks, fakes and iced-cube".to_owned()]
    }

    #[test]
    fn a_tagged_test_passes() {
        let source = "// milestone: Core\n#[test]\nfn adds_an_item() {}\n";
        assert_eq!(
            check_source("examples/todo/tests/a.rs", source, &milestones()).unwrap(),
            []
        );
    }

    #[test]
    fn the_tag_may_sit_above_doc_comments_and_other_attributes() {
        let source = "// milestone: Tasks, fakes and iced-cube\n/// Opens a window.\n#[icedwright::test]\n#[cfg(unix)]\nfn opens() {}\n";
        assert_eq!(check_source("a.rs", source, &milestones()).unwrap(), []);
    }

    #[test]
    fn an_untagged_test_fails() {
        let source = "// a helper\n\n#[test]\nfn untagged() {}\n";
        let findings = check_source("a.rs", source, &milestones()).unwrap();
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0].line, 4);
        assert!(findings[0].message.contains("untagged"));
    }

    #[test]
    fn a_tag_separated_by_a_blank_line_does_not_count() {
        let source = "// milestone: Core\n\n#[test]\nfn loose() {}\n";
        assert_eq!(
            check_source("a.rs", source, &milestones()).unwrap().len(),
            1
        );
    }

    #[test]
    fn an_unknown_milestone_fails() {
        let source = "mod inner {\n    // milestone: Later\n    #[test]\n    fn x() {}\n}\n";
        let findings = check_source("a.rs", source, &milestones()).unwrap();
        assert_eq!(findings.len(), 1);
        assert!(findings[0].message.contains("`Later`"));
    }

    #[test]
    fn helpers_without_test_attributes_are_ignored() {
        assert_eq!(
            check_source("a.rs", "pub fn harness() {}\n", &milestones()).unwrap(),
            []
        );
    }
}
