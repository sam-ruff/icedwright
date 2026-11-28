//! Buttons found by their role. Every button in `notes` is an iced `button` wrapped in
//! `semantic(..).role(role::Button)`, which is what gives it a role to find it by.

mod common;

use icedwright::prelude::*;

// --8<-- [start:probe-button]
// milestone: Core
#[test]
fn an_annotated_button_is_found_by_its_role() -> icedwright::Result {
    let mut ui = common::harness()?;
    expect(ui.get_by_role(role::Button).name("Save")).to_be_disabled()?;

    ui.get_by_role(role::ListItem).name("Garden plan").click()?;
    ui.get_by_role(role::TextBox)
        .name("Title")
        .fill("Seed order")?;
    expect(ui.get_by_role(role::Button).name("Save")).to_be_enabled()?;

    ui.get_by_role(role::Button).name("Save").click()?;
    expect(ui.get_by_role(role::Status)).to_have_text("Saved")?;
    Ok(())
}
// --8<-- [end:probe-button]

// milestone: Core
#[test]
fn two_buttons_with_one_name_are_told_apart_by_their_toolbar() -> icedwright::Result {
    let mut ui = common::harness()?;
    common::open_garden_plan(&mut ui)?;
    let toolbar = || get_by_role(role::Toolbar).name("Formatting");
    expect(ui.locate(toolbar()).get_by_role(role::Button)).to_have_count(5)?;
    ui.locate(toolbar())
        .get_by_role(role::Button)
        .name("Bold")
        .click()?;
    expect(ui.get_by_role(role::TextBox).name("Body"))
        .to_have_value("**bold**Dig the beds.\n\n[Seed catalogue](https://example.org/seeds)")?;
    Ok(())
}
