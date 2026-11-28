//! The pointer probe finds the plain button on the forms page that takes the pointer but
//! reports no role, and none of the annotated twins.

mod common;

use icedwright_audit::{Audit, Rule, RuleRef};
use widget_zoo::Page;

// milestone: Audits and exploration
#[test]
fn the_pointer_probe_reports_the_plain_enabled_button_as_unannotated() -> icedwright::Result {
    let mut h = common::harness(Page::Forms)?;
    let report = Audit::wcag22_aa()
        .only(&[Rule::UnannotatedControl])
        .probe_pointer(true)
        .run(&mut h)?;
    let found: Vec<_> = report
        .findings
        .iter()
        .filter(|finding| finding.rule == RuleRef::Builtin(Rule::UnannotatedControl))
        .collect();
    assert_eq!(found.len(), 1, "{report}");
    assert_eq!(found[0].node.to_string(), "window \"Widget zoo\" / #plain");
    assert!(
        found[0]
            .message
            .contains("a container showing \"Enabled\" shows a pointer cursor"),
        "{report}"
    );
    assert!(report.skipped.is_empty(), "{report}");
    assert!(
        h.messages().is_empty(),
        "hovering sent no message to the app"
    );
    Ok(())
}
