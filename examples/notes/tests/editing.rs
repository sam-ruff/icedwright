//! The editor: how its annotated fields are found, how they sit on the page, and what click
//! separation does when the status line pushes the editor down.

mod common;

use icedwright::prelude::*;
use icedwright::snapshot::YamlOptions;
use icedwright::{ActionFailure, Error};
use notes::Ids;

fn no_such(what: &str) -> Error {
    Error::other(std::io::Error::other(format!("{what} is not in the tree")))
}

// milestone: Core
#[test]
fn the_body_is_a_multiline_text_box_named_body() -> icedwright::Result {
    let mut ui = common::harness()?;
    common::open_garden_plan(&mut ui)?;
    let mut body = ui.get_by_role(role::TextBox).name("Body");
    let yaml = body.semantic_yaml(&YamlOptions::default())?;
    assert!(yaml.contains("multiline"), "{yaml}");
    expect(ui.get_by_test_id(Ids::Body)).to_have_role(Role::TextBox)?;
    Ok(())
}

// milestone: Core
#[test]
fn annotated_nodes_keep_their_place_in_the_real_layout() -> icedwright::Result {
    let mut ui = common::harness()?;
    common::open_garden_plan(&mut ui)?;
    expect(
        ui.get_by_role(role::TextBox)
            .name("Title")
            .right_of(ui_label()),
    )
    .to_be_visible()?;
    expect(
        ui.get_by_role(role::TextBox)
            .name("Body")
            .below(title_box()),
    )
    .to_be_visible()?;
    expect(ui.get_by_label("Title").into_role::<role::TextBox>()).to_have_value("Garden plan")?;

    let title = ui.get_by_test_id(Ids::Title).resolve()?;
    let body = ui.get_by_test_id(Ids::Body).resolve()?;
    let title = title.node().ok_or_else(|| no_such("the title"))?.bounds;
    let body = body.node().ok_or_else(|| no_such("the body"))?.bounds;
    assert!(title.width > 0.0 && body.height >= 200.0);
    assert!(body.y >= title.y + title.height);
    Ok(())
}

fn ui_label() -> Locator {
    get_by_text("Title")
}

fn title_box() -> Locator<role::TextBox> {
    get_by_role(role::TextBox).name("Title")
}

// --8<-- [start:merge-refused]
// milestone: Core
#[test]
fn a_second_press_on_the_moved_editor_would_merge_and_is_refused() -> icedwright::Result {
    let mut ui = common::harness()?;
    common::open_garden_plan(&mut ui)?;
    let before = ui.get_by_test_id(Ids::Body).resolve()?;
    let before = before.node().ok_or_else(|| no_such("the body"))?.bounds;
    ui.get_by_role(role::TextBox).name("Body").click()?;
    ui.keyboard().type_text("!")?;
    expect(ui.get_by_test_id(Ids::Status)).to_have_text("Unsaved changes")?;

    let after = ui.get_by_test_id(Ids::Body).resolve()?;
    let after = after.node().ok_or_else(|| no_such("the body"))?.bounds;
    assert!(after.y > before.y, "{before:?} then {after:?}");

    let error = ui
        .get_by_role(role::TextBox)
        .name("Body")
        .click()
        .err()
        .ok_or_else(|| no_such("the refusal"))?;
    let Error::Action(action) = &error else {
        return Err(error);
    };
    assert!(
        matches!(action.reason, ActionFailure::Refused(_)),
        "{error}"
    );
    assert!(error.to_string().contains("double click"), "{error}");
    Ok(())
}
// --8<-- [end:merge-refused]
