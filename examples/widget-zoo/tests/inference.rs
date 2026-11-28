//! What inference finds in built-in iced 0.14 widgets with no annotation, pinned against the
//! real widgets page and compared with the annotated twins on the forms page.

mod common;

use icedwright::prelude::*;
use widget_zoo::{Ids, Page};

// milestone: Core
#[test]
fn the_widgets_page_tree_is_the_inference_table() -> icedwright::Result {
    let mut h = common::harness(Page::Widgets)?;
    insta::assert_snapshot!(common::window_yaml(&mut h)?);
    Ok(())
}

// --8<-- [start:plain-button]
// milestone: Core
#[test]
fn a_plain_button_is_a_container_holding_its_label() -> icedwright::Result {
    let mut h = common::harness(Page::Widgets)?;
    expect(h.get_by_text("Save")).to_have_role(Role::Text)?;
    let error = h
        .get_by_role(role::Button)
        .name("Save")
        .resolve()
        .err()
        .map(|error| error.to_string())
        .unwrap_or_default();
    assert!(error.contains("matched nothing"), "{error}");
    assert!(
        error.contains("text \"Save\"\n    has the text but its node is text"),
        "{error}"
    );
    assert!(
        error.contains("annotate with semantic(...).role(role::Button)"),
        "{error}"
    );
    Ok(())
}

// --8<-- [end:plain-button]

// milestone: Core
#[test]
fn controls_that_report_nothing_leave_no_node() -> icedwright::Result {
    let mut h = common::harness(Page::Widgets)?;
    expect(h.get_by_text("Checkbox")).to_have_role(Role::Text)?;
    expect(h.get_by_text("Toggler")).to_have_count(0)?;
    expect(h.get_by_text("Pick list")).to_have_count(0)?;
    expect(h.get_by_role(role::Slider)).to_have_count(0)?;
    expect(h.get_by_role(role::ComboBox)).to_have_count(0)?;
    expect(h.get_by_text(TextMatch::contains("paragraph with a"))).to_have_count(0)?;
    Ok(())
}

// milestone: Core
#[test]
fn the_hidden_top_of_a_hover_is_reported_as_shown() -> icedwright::Result {
    let mut h = common::harness(Page::Widgets)?;
    expect(h.get_by_text("Hover base")).to_be_visible()?;
    expect(h.get_by_text("Hover top")).to_be_visible()?;
    Ok(())
}

// milestone: Core
#[test]
fn text_inputs_and_editors_are_text_boxes() -> icedwright::Result {
    let mut h = common::harness(Page::Widgets)?;
    expect(h.get_by_role(role::TextBox)).to_have_count(2)?;
    expect(h.get_by_placeholder("Text input")).to_have_role(Role::TextBox)?;
    Ok(())
}

// milestone: Core
#[test]
fn get_by_text_finds_every_built_in_text() -> icedwright::Result {
    let mut h = common::harness(Page::Widgets)?;
    for label in [
        "Text",
        "Save",
        "Checkbox",
        "Container",
        "Row",
        "of text",
        "Grid 1",
        "Keyed 2",
        "Name",
        "Letter",
        "Cherry",
        "Scrolled 1",
        "Stack",
        "Opaque",
        "Tooltip",
        "Hover base",
        "Mouse area",
        "Sensor",
    ] {
        expect(h.get_by_text(label))
            .message(format!("the text {label:?}"))
            .to_be_attached()?;
    }
    Ok(())
}

// milestone: Core
#[test]
fn a_plain_button_needs_an_annotation_that_its_twin_has() -> icedwright::Result {
    let mut h = common::harness(Page::Forms)?;
    let plain = h
        .get_by_test_id(Ids::Plain)
        .get_by_role(role::Button)
        .name("Enabled")
        .resolve();
    assert!(plain.is_err(), "a plain iced button has no button role");
    expect(
        h.get_by_test_id(Ids::Annotated)
            .get_by_role(role::Button)
            .name("Enabled"),
    )
    .to_be_visible()?;
    Ok(())
}

// milestone: Core
#[test]
fn a_plain_checkbox_label_cannot_become_a_checkbox() -> icedwright::Result {
    let mut h = common::harness(Page::Forms)?;
    let result = h
        .get_by_test_id(Ids::Plain)
        .get_by_text("Subscribe")
        .into_role::<role::CheckBox>()
        .resolve();
    let Err(icedwright::Error::Locator(error)) = result else {
        return Err(icedwright::Error::other(std::io::Error::other(format!(
            "expected a role mismatch, got {result:?}"
        ))));
    };
    let error = error.to_string();
    assert!(
        error.contains("expected role checkbox") && error.contains("found text"),
        "{error}"
    );
    h.get_by_test_id(Ids::Annotated)
        .get_by_text("Subscribe")
        .into_role::<role::CheckBox>()
        .resolve()?;
    Ok(())
}
