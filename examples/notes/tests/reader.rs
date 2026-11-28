//! The reader: selecting text writes the primary selection, "Copy link" writes the standard
//! clipboard, pasting reads it, and a link opens through the desktop.

mod common;

use icedwright::prelude::*;
use notes::Ids;

const BODY: &str = "Dig the beds.\n\n[Seed catalogue](https://example.org/seeds)";

// milestone: Tasks, fakes and iced-cube
#[test]
fn selecting_fills_the_primary_selection_and_not_the_clipboard() -> icedwright::Result {
    let mut ui = common::harness()?;
    common::open_garden_plan(&mut ui)?;
    ui.get_by_test_id(Ids::Reader)
        .get_by_text("Dig the beds.")
        .select_text()?;
    ui.expect_clipboard()
        .to_have_primary_text("Dig the beds.")?;
    ui.expect_clipboard().to_be_empty()?;
    Ok(())
}

// --8<-- [start:clipboard]
// milestone: Tasks, fakes and iced-cube
#[test]
fn copy_link_fills_the_clipboard_and_not_the_primary_selection() -> icedwright::Result {
    let mut ui = common::harness()?;
    common::open_garden_plan(&mut ui)?;
    ui.get_by_role(role::Button).name("Copy link").click()?;
    ui.expect_clipboard()
        .to_have_text("https://example.org/seeds")?;
    assert_eq!(ui.clipboard().primary(), None);
    Ok(())
}

// milestone: Tasks, fakes and iced-cube
#[test]
fn a_denied_clipboard_pastes_nothing() -> icedwright::Result {
    let mut ui = common::harness()?;
    ui.clipboard().set_text("Water them.");
    ui.clipboard().deny(true);
    common::open_garden_plan(&mut ui)?;
    ui.get_by_role(role::TextBox).name("Body").focus()?;
    ui.keyboard().press(chord!(ControlOrMeta + V))?;
    expect(ui.get_by_role(role::TextBox).name("Body")).to_have_value(BODY)?;
    Ok(())
}
// --8<-- [end:clipboard]

// milestone: Tasks, fakes and iced-cube
#[test]
fn an_allowed_clipboard_pastes_into_the_body() -> icedwright::Result {
    let mut ui = common::harness()?;
    ui.clipboard().set_text("Water them.");
    common::open_garden_plan(&mut ui)?;
    ui.get_by_role(role::TextBox).name("Body").focus()?;
    ui.keyboard().press(chord!(ControlOrMeta + V))?;
    expect(ui.get_by_role(role::TextBox).name("Body"))
        .to_have_value(format!("Water them.{BODY}").as_str())?;
    Ok(())
}

// --8<-- [start:desktop-calls]
// milestone: Tasks, fakes and iced-cube
#[test]
fn a_link_opens_through_the_desktop() -> icedwright::Result {
    let mut ui = common::harness()?;
    common::open_garden_plan(&mut ui)?;
    ui.get_by_role(role::Link).name("Seed catalogue").click()?;
    assert_eq!(
        ui.desktop().opened.calls(),
        ["https://example.org/seeds".to_owned()]
    );
    Ok(())
}
// --8<-- [end:desktop-calls]
