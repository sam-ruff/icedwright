//! Keyboard audits on the controls page.

mod common;

use icedwright::prelude::*;
use icedwright_audit::{Audit, AuditReport, Finding, Rule, RuleRef};

fn findings_of(report: &AuditReport, rule: Rule) -> Vec<&Finding> {
    report
        .findings
        .iter()
        .filter(|finding| finding.rule == RuleRef::Builtin(rule))
        .collect()
}

// --8<-- [start:assert]
// milestone: Audits and exploration
#[test]
fn the_controls_are_reachable_and_show_their_focus() -> icedwright::Result {
    let mut h = common::harness()?;
    common::show(&mut h, "Controls")?;
    h.get_by_role(role::TextBox).name("Title").fill("Plan")?;
    Audit::wcag22_aa()
        .only(&[Rule::KeyboardReachable, Rule::FocusVisible])
        .within(&get_by_test_id(cube::Ids::Page))
        .assert(&mut h)?;
    Ok(())
}
// --8<-- [end:assert]

/// iced-cube 0.0.23's sidebar takes keyboard focus from a press inside it, not from Tab, so
/// Tab alone never reaches its links.
// milestone: Audits and exploration
#[test]
fn the_sidebar_links_are_out_of_the_tab_order() -> icedwright::Result {
    let mut h = common::harness()?;
    common::show(&mut h, "Controls")?;
    let report = Audit::wcag22_aa()
        .only(&[Rule::KeyboardReachable])
        .run(&mut h)?;
    let found: Vec<String> = findings_of(&report, Rule::KeyboardReachable)
        .iter()
        .map(|finding| finding.node.to_string())
        .collect();
    let links = cube::Section::ALL.map(|section| {
        format!(
            "window \"Cube\" / #sections / list / group \"Workspace\" / link \"{}\"",
            section.label()
        )
    });
    assert_eq!(found, links, "{report}");
    Ok(())
}

// --8<-- [start:allow]
// milestone: Audits and exploration
#[test]
fn a_known_finding_is_allowed_with_its_reason() -> icedwright::Result {
    let mut h = common::harness()?;
    common::show(&mut h, "Controls")?;
    let report = Audit::wcag22_aa()
        .only(&[Rule::FocusVisible])
        .allow_within(
            &get_by_test_id(cube::Ids::TitleField),
            Rule::FocusVisible,
            "an empty iced-cube text field draws no focus ring",
        )
        .run(&mut h)?;
    assert!(report.passed(), "{report}");
    assert_eq!(report.allowed.len(), 1, "{report}");
    assert!(report.unused_allows.is_empty(), "{report}");
    Ok(())
}
// --8<-- [end:allow]

// milestone: Audits and exploration
#[test]
fn an_empty_title_draws_the_same_border_focused_or_not() -> icedwright::Result {
    let mut h = common::harness()?;
    common::show(&mut h, "Controls")?;
    let report = Audit::wcag22_aa().only(&[Rule::FocusVisible]).run(&mut h)?;
    let found: Vec<String> = findings_of(&report, Rule::FocusVisible)
        .iter()
        .map(|finding| finding.node.to_string())
        .collect();
    assert_eq!(
        found,
        ["window \"Cube\" / #page / #title-field"],
        "{report}"
    );
    Ok(())
}
