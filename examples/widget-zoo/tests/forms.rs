//! Actions and assertions on the forms page, where each control is drawn plain and again
//! annotated beside it.

mod common;

use icedwright::prelude::*;
use icedwright::{ActionFailure, Blocker};
use widget_zoo::{FormMessage, Fruit, Ids, Message, Page, Size};

fn annotated() -> Locator {
    get_by_test_id(Ids::Annotated)
}

fn plain() -> Locator {
    get_by_test_id(Ids::Plain)
}

/// Whether the action failed, after waiting, because the node was disabled or not editable.
fn blocked_by(error: &icedwright::ActionError, wanted: &str) -> bool {
    let ActionFailure::Timeout { last, .. } = &error.reason else {
        return false;
    };
    matches!(last.as_ref(), Blocker::Check(check) if check.to_string().contains(wanted))
}

// milestone: Core
#[test]
fn clicking_the_enabled_buttons_presses_them() -> icedwright::Result {
    let mut h = common::harness(Page::Forms)?;
    h.locate(plain().get_by_text("Enabled")).click()?;
    h.locate(annotated().get_by_role(role::Button).name("Enabled"))
        .click()?;
    assert_eq!(h.state().plain().presses(), 1);
    assert_eq!(h.state().annotated().presses(), 1);
    Ok(())
}

// --8<-- [start:disabled]
// milestone: Core
#[test]
fn a_disabled_button_fails_actionability_as_disabled() -> icedwright::Result {
    let mut h = common::harness(Page::Forms)?;
    let quick = Click::new().timeout(VirtualDuration::from_millis(200));
    let error = common::action_error(
        h.locate(annotated().get_by_role(role::Button).name("Disabled"))
            .click_with(quick.clone()),
    )?;
    assert!(
        blocked_by(&error, "is not enabled, according to"),
        "{error}"
    );
    // A plain button's label is text, which takes any pointer, so only the report can say
    // that nothing took the press.
    let done = h
        .locate(plain().get_by_text("Disabled"))
        .click_with(quick)?;
    assert!(
        done.report
            .warnings
            .iter()
            .any(|warning| warning.contains("nothing captured the click")),
        "{:?}",
        done.report
    );
    assert!(h.messages().is_empty(), "neither press reached the app");
    Ok(())
}
// --8<-- [end:disabled]

// --8<-- [start:fill]
// milestone: Core
#[test]
fn fill_and_press_sequentially_set_the_value() -> icedwright::Result {
    let mut h = common::harness(Page::Forms)?;
    let field = annotated().get_by_role(role::TextBox).name("Editable");
    h.locate(&field).fill("hello")?;
    expect(h.locate(&field)).to_have_value("hello")?;
    h.locate(&field).press_sequentially(" there")?;
    expect(h.locate(&field)).to_have_value("hello there")?;
    assert_eq!(h.state().annotated().input(), "hello there");

    let field = plain().get_by_role(role::TextBox).first();
    h.locate(&field).fill("plain")?;
    expect(h.locate(&field)).to_have_value("plain")?;
    assert_eq!(h.state().plain().input(), "plain");
    Ok(())
}
// --8<-- [end:fill]

// milestone: Core
#[test]
fn filling_one_field_twice_around_a_click_needs_no_press() -> icedwright::Result {
    let mut h = common::harness(Page::Forms)?;
    let field = annotated().get_by_role(role::TextBox).name("Editable");
    h.locate(&field).fill("first")?;
    h.locate(annotated().get_by_role(role::Button).name("Enabled"))
        .click()?;
    h.locate(&field).fill("second")?;
    expect(h.locate(&field)).to_have_value("second")?;
    assert_eq!(h.state().annotated().input(), "second");
    Ok(())
}

// milestone: Core
#[test]
fn fill_on_an_input_without_on_input_is_not_editable() -> icedwright::Result {
    let mut h = common::harness(Page::Forms)?;
    let quick = VirtualDuration::from_millis(200);
    let field = annotated().get_by_role(role::TextBox).name("Read only");
    let error = common::action_error(h.locate(&field).fill("nope"))?;
    assert!(blocked_by(&error, "is not editable"), "{error}");

    let plain_field = plain().get_by_role(role::TextBox).nth(1);
    let error = common::action_error(
        h.locate(&plain_field)
            .press_sequentially_with("nope", Type::new().timeout(quick)),
    )?;
    assert!(blocked_by(&error, "is not editable"), "{error}");
    assert_eq!(h.state().plain().input(), "");
    Ok(())
}

// --8<-- [start:check]
// milestone: Core
#[test]
fn check_and_uncheck_the_annotated_checkbox() -> icedwright::Result {
    let mut h = common::harness(Page::Forms)?;
    let subscribe = annotated().get_by_role(role::CheckBox).name("Subscribe");
    h.locate(&subscribe).check()?;
    expect(h.locate(&subscribe)).to_be_checked()?;
    assert!(h.state().annotated().checked());
    h.locate(&subscribe).uncheck()?;
    expect(h.locate(&subscribe)).not().to_be_checked()?;
    assert!(!h.state().annotated().checked());
    Ok(())
}
// --8<-- [end:check]

// milestone: Core
#[test]
fn a_click_on_the_checkbox_is_seen_as_checked() -> icedwright::Result {
    let mut h = common::harness(Page::Forms)?;
    let subscribe = annotated().get_by_role(role::CheckBox).name("Subscribe");
    h.locate(&subscribe).click()?;
    expect(h.locate(&subscribe)).to_be_checked()?;
    Ok(())
}

// milestone: Core
#[test]
fn select_option_on_a_pick_list_finds_no_options_and_leaves_it_unset() -> icedwright::Result {
    let mut h = common::harness(Page::Forms)?;
    let error = common::action_error(
        h.locate(annotated().get_by_role(role::ComboBox).name("Fruit"))
            .select_option("Banana"),
    )?;
    let ActionFailure::NoOptions { wanted, found, .. } = &error.reason else {
        return Err(icedwright::Error::Action(error));
    };
    assert_eq!(wanted, "the option named \"Banana\"");
    assert!(found.is_empty(), "{found:?}");
    assert_eq!(h.state().annotated().fruit(), None::<Fruit>);
    Ok(())
}

// --8<-- [start:set-value]
// milestone: Core
#[test]
fn set_value_moves_the_annotated_slider() -> icedwright::Result {
    let mut h = common::harness(Page::Forms)?;
    let volume = annotated().get_by_role(role::Slider).name("Volume");
    h.locate(&volume).set_value(42.0)?;
    expect(h.locate(&volume)).to_have_value(42.0)?;
    assert!((h.state().annotated().volume() - 42.0).abs() < 0.5);
    Ok(())
}
// --8<-- [end:set-value]

// milestone: Core
#[test]
fn press_toggle_turns_the_toggler_on() -> icedwright::Result {
    let mut h = common::harness(Page::Forms)?;
    let notifications = annotated()
        .get_by_role(role::ToggleButton)
        .name("Notifications");
    h.locate(&notifications).press_toggle(true)?;
    expect(h.locate(&notifications)).to_be_pressed()?;
    assert!(h.state().annotated().toggled());
    h.expect_messages()
        .to_match(message!(Message::Annotated(FormMessage::Toggle(true))))?;
    Ok(())
}

// milestone: Core
#[test]
fn a_radio_button_click_is_seen_as_checked() -> icedwright::Result {
    let mut h = common::harness(Page::Forms)?;
    let large = annotated().get_by_role(role::RadioButton).name("Large");
    h.locate(&large).click()?;
    expect(h.locate(&large)).to_be_checked()?;
    assert_eq!(h.state().annotated().size(), Some(Size::Large));
    Ok(())
}

// milestone: Core
#[test]
fn focus_gives_the_field_keyboard_focus() -> icedwright::Result {
    let mut h = common::harness(Page::Forms)?;
    let field = annotated().get_by_role(role::TextBox).name("Editable");
    expect(h.locate(&field)).not().to_be_focused()?;
    h.locate(&field).focus()?;
    expect(h.locate(&field)).to_be_focused()?;
    Ok(())
}

// --8<-- [start:state-unknown]
// milestone: Core
#[test]
fn a_plain_button_cannot_answer_what_its_annotated_twin_can() -> icedwright::Result {
    let mut h = common::harness(Page::Forms)?;
    let result = expect(h.locate(plain().get_by_text("Disabled")))
        .timeout(VirtualDuration::from_millis(200))
        .to_be_disabled();
    let Err(icedwright::Error::Expect(error)) = result else {
        return Err(icedwright::Error::other(std::io::Error::other(format!(
            "the plain button's state was expected to be unknown, got {result:?}"
        ))));
    };
    let text = error.to_string();
    assert!(
        text.contains(
            "disabled of window \"Widget zoo\" / #plain / text \"Disabled\" is not known"
        ),
        "{text}"
    );
    expect(h.locate(annotated().get_by_role(role::Button).name("Disabled"))).to_be_disabled()?;
    Ok(())
}
// --8<-- [end:state-unknown]
