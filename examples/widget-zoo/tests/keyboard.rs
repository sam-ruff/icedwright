//! The keyboard on the forms page: chords, typing through a layout, and an input method
//! composition, all into the annotated text field.

mod common;

use icedwright::KeyboardLayout;
use icedwright::prelude::*;
use widget_zoo::{Ids, Page};

fn field() -> Locator<role::TextBox> {
    get_by_test_id(Ids::Annotated)
        .get_by_role(role::TextBox)
        .name("Editable")
}

// --8<-- [start:keyboard]
// milestone: Core
#[test]
fn the_keyboard_types_and_presses_chords_into_the_focused_field() -> icedwright::Result {
    let mut h = common::harness(Page::Forms)?;
    h.locate(field()).focus()?;
    h.keyboard().type_text("hello")?;
    h.keyboard().press(chord!(Backspace))?;
    h.keyboard().press(chord!(ControlOrMeta + A))?;
    h.keyboard().type_text("bye")?;
    expect(h.locate(field())).to_have_value("bye")?;
    Ok(())
}
// --8<-- [end:keyboard]

// --8<-- [start:layout]
// milestone: Core
#[test]
fn typing_through_a_german_layout_sends_its_keys() -> icedwright::Result {
    let mut h = common::harness(Page::Forms)?;
    h.locate(field())
        .press_sequentially_with("Grüße", Type::new().layout(KeyboardLayout::de()))?;
    expect(h.locate(field())).to_have_value("Grüße")?;
    Ok(())
}
// --8<-- [end:layout]

// --8<-- [start:ime]
// milestone: Core
#[test]
fn an_input_method_composition_commits_its_result() -> icedwright::Result {
    let mut h = common::harness(Page::Forms)?;
    h.locate(field()).focus()?;
    h.ime().compose(&["ni", "nihon"], "日本")?;
    expect(h.locate(field())).to_have_value("日本")?;
    Ok(())
}
// --8<-- [end:ime]
