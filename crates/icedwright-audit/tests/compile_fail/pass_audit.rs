// The forms the compile-fail cases refuse, written correctly.
#![deny(unused_must_use)]

use icedwright_audit::{Audit, AuditError, AuditInput, Rule};
use icedwright_semantics::SemanticTree;

fn name(rule: Rule) -> &'static str {
    match rule {
        Rule::TargetSize => "size",
        _ => "other",
    }
}

fn audit(tree: &SemanticTree) -> Result<(), AuditError> {
    let report = Audit::wcag22_aa()
        .allow(Rule::TargetSize, "toolbar icons are 20px; tracked in issue 41")
        .evaluate(&AuditInput::new(tree))?;
    let passed = report.into_result()?;
    assert!(passed.passed());
    Audit::wcag22_aa().check(&AuditInput::new(tree))
}

fn main() {
    let _ = name(Rule::TargetSize);
    let _ = "target-size".parse::<Rule>();
    let _ = audit(&SemanticTree::default());
}
