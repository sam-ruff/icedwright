//! The text of real action errors, pinned with insta so the Errors reference page shows what a
//! test prints today.

mod common;

use icedwright::prelude::*;
use widget_zoo::{Ids, Page};

// milestone: Core
#[test]
fn a_second_press_on_a_text_box_is_refused_as_a_merge() -> icedwright::Result {
    let mut h = common::harness(Page::Clicks)?;
    let mut input = h.get_by_role(role::TextBox);
    input.click()?;
    let error = common::action_error(input.click())?;
    insta::assert_snapshot!(error.to_string());
    Ok(())
}

// milestone: Core
#[test]
fn a_double_click_on_a_text_box_is_not_supported_yet() -> icedwright::Result {
    let mut h = common::harness(Page::Clicks)?;
    let error = common::action_error(h.get_by_role(role::TextBox).dblclick())?;
    insta::assert_snapshot!(error.to_string());
    Ok(())
}

// milestone: Core
#[test]
fn a_click_on_a_disabled_button_times_out() -> icedwright::Result {
    let mut h = common::harness(Page::Forms)?;
    let error = common::action_error(
        h.locate(
            get_by_test_id(Ids::Annotated)
                .get_by_role(role::Button)
                .name("Disabled"),
        )
        .click_with(Click::new().timeout(VirtualDuration::from_millis(200))),
    )?;
    insta::assert_snapshot!(error.to_string());
    Ok(())
}

// milestone: Core
#[test]
fn select_option_on_a_pick_list_finds_no_options() -> icedwright::Result {
    let mut h = common::harness(Page::Forms)?;
    let error = common::action_error(
        h.locate(
            get_by_test_id(Ids::Annotated)
                .get_by_role(role::ComboBox)
                .name("Fruit"),
        )
        .select_option("Banana"),
    )?;
    insta::assert_snapshot!(error.to_string());
    Ok(())
}
