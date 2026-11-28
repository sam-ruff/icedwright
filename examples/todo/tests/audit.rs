//! The annotated build's audit and message coverage: plain iced buttons cannot take focus in
//! iced 0.14, which `KeyboardReachable` reports until it is allowed with its reason, and a
//! full run through the app produces every message the UI can produce.

mod common;

use icedwright::prelude::*;
use icedwright_audit::{Audit, Rule, RuleRef};
use todo::{Annotations, Ids};

const BUTTON_FOCUS: &str =
    "plain iced 0.14 buttons cannot take focus; upstream change button-focus";

// milestone: Audits and exploration
#[test]
fn keyboard_reachable_fails_on_plain_buttons_until_allowed() -> icedwright::Result {
    let mut h = common::with_titles(&["Buy milk"])?;
    let audit = Audit::wcag22_aa().only(&[Rule::KeyboardReachable]);
    let report = audit.run(&mut h)?;
    let unreachable: Vec<&str> = report
        .findings
        .iter()
        .filter(|finding| finding.rule == RuleRef::Builtin(Rule::KeyboardReachable))
        .map(|finding| finding.message.as_str())
        .collect();
    for button in ["Add", "Reload", "Delete"] {
        assert!(
            unreachable.iter().any(|message| message
                .starts_with(&format!("button \"{button}\" is not in the focus chain"))
                && message.contains("button-focus")),
            "{report}"
        );
    }
    assert!(
        unreachable
            .iter()
            .all(|message| !message.starts_with("textbox")),
        "the text input takes focus: {report}"
    );
    Audit::wcag22_aa()
        .only(&[Rule::KeyboardReachable])
        .allow(Rule::KeyboardReachable, BUTTON_FOCUS)
        .assert(&mut h)?;
    Ok(())
}

// milestone: Audits and exploration
#[test]
fn a_full_run_produces_every_message_but_the_sort_menus() -> icedwright::Result {
    let mut h = common::harness(Annotations::On)?;
    let field = || get_by_test_id(Ids::NewItem).into_role::<role::TextBox>();
    h.locate(field()).fill("Buy milk")?;
    h.get_by_test_id(Ids::Add).click()?;
    h.locate(field()).fill("Water the beans")?;
    h.keyboard().press(chord!(Enter))?;
    h.keyboard().press(chord!(Tab))?;
    h.keyboard().press(chord!(Shift + Tab))?;
    h.get_by_role(role::CheckBox).name("Buy milk").check()?;
    h.get_by_role(role::ToggleButton).name("Active").click()?;
    h.get_by_role(role::CheckBox)
        .name("Show completed")
        .uncheck()?;
    h.get_by_role(role::Button).name("Reload").click()?;
    h.get_by_role(role::ListItem)
        .name("Water the beans")
        .get_by_role(role::Button)
        .name("Delete")
        .click()?;
    h.get_by_role(role::Button).name("Cancel").click()?;
    h.get_by_role(role::ListItem)
        .name("Water the beans")
        .get_by_role(role::Button)
        .name("Delete")
        .click()?;
    h.get_by_role(role::Dialog)
        .get_by_role(role::Button)
        .name("Delete")
        .click()?;
    h.advance(VirtualDuration::from(todo::TOAST_FOR))?;
    let missing: Vec<String> = h
        .coverage()
        .missing()
        .iter()
        .map(|variant| variant.to_string())
        .collect();
    assert_eq!(missing, ["Sort"]);
    Ok(())
}
