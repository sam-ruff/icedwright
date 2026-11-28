//! The plain build, where only inference speaks: the text input is found by its placeholder,
//! and everything else by its text.

mod common;

use icedwright::prelude::*;
use todo::Annotations;

fn new_item() -> Locator<role::TextBox> {
    get_by_placeholder("What needs doing?").into_role::<role::TextBox>()
}

// --8<-- [start:by-text]
// milestone: Core
#[test]
fn adding_completing_and_filtering_by_text() -> icedwright::Result {
    let mut h = common::harness(Annotations::Off)?;
    for title in ["Buy milk", "Water the beans"] {
        h.locate(new_item()).fill(title)?;
        h.keyboard().press(chord!(Enter))?;
    }
    expect(h.get_by_text("Buy milk")).to_be_visible()?;
    expect(h.get_by_text("Water the beans")).to_be_visible()?;

    h.get_by_text("Buy milk").click()?;
    assert!(
        h.state().items()[0].done,
        "a click on the label ticks the box"
    );

    h.get_by_text("Active").click()?;
    expect(h.get_by_text("Buy milk")).to_be_hidden()?;
    expect(h.get_by_text("Water the beans")).to_be_visible()?;

    h.get_by_text("Completed").click()?;
    expect(h.get_by_text("Buy milk")).to_be_visible()?;
    expect(h.get_by_text("Water the beans")).to_be_hidden()?;
    Ok(())
}
// --8<-- [end:by-text]

// --8<-- [start:no-plain-button]
// milestone: Core
#[test]
fn a_role_lookup_finds_no_plain_button_and_says_why() -> icedwright::Result {
    let mut h = common::harness(Annotations::Off)?;
    expect(h.get_by_role(role::Button)).to_have_count(0)?;
    let error = h
        .get_by_role(role::Button)
        .name("Add")
        .resolve()
        .err()
        .map(|error| error.to_string())
        .unwrap_or_default();
    assert!(
        error.contains("has the text but its node is text"),
        "{error}"
    );
    assert!(
        error.contains("Built-in iced buttons report as containers"),
        "{error}"
    );
    Ok(())
}
// --8<-- [end:no-plain-button]

// milestone: Core
#[test]
fn an_unnamed_text_box_keeps_its_path_while_typing() -> icedwright::Result {
    let mut h = common::harness(Annotations::Off)?;
    let path = |h: &mut Harness<_>| -> icedwright::Result<String> {
        let resolved = h.get_by_role(role::TextBox).resolve()?;
        Ok(resolved
            .node()
            .map(|node| node.path.to_string())
            .unwrap_or_default())
    };
    let before = path(&mut h)?;
    h.locate(new_item()).fill("Sow the leeks")?;
    let after = path(&mut h)?;
    assert_eq!(before, after);
    expect(h.get_by_placeholder("What needs doing?")).to_have_count(0)?;
    expect(h.get_by_role(role::TextBox)).to_have_value("Sow the leeks")?;
    Ok(())
}
