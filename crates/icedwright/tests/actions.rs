//! Every action against the zoo: what it sends, what the app receives, and the reports.

mod zoo;

use std::num::NonZeroU16;

use icedwright::prelude::*;
use icedwright::units::Vector;
use icedwright::{ActionError, ActionFailure, Blocker, Error};
use icedwright_check::NotActionable;
use zoo::{Message, Page};

#[cfg(test)]
fn action_error(result: icedwright::Result<icedwright::Done>) -> ActionError {
    match result {
        Err(Error::Action(error)) => error,
        other => panic!("expected an action error, got {other:?}"),
    }
}

#[test]
fn click_reaches_update_and_reports_the_message() -> icedwright::Result {
    let mut ui = zoo::harness(Page::Forms)?;
    let report = ui.get_by_role(role::Button).name("Save").click()?.report;
    assert_eq!(ui.state().presses, vec!["save"]);
    assert_eq!(report.messages, vec!["Pressed(\"save\")".to_owned()]);
    assert!(report.point.is_some());
    assert!(report.nudged_from.is_none());
    Ok(())
}

#[test]
fn a_disabled_button_times_out_naming_the_annotation() -> icedwright::Result {
    let mut ui = zoo::harness(Page::Forms)?;
    let error = action_error(
        ui.get_by_role(role::Button)
            .name("Off")
            .click_with(Click::new().timeout(VirtualDuration::from_millis(200))),
    );
    let ActionFailure::Timeout { last, .. } = &error.reason else {
        panic!("{error}");
    };
    assert!(
        matches!(**last, Blocker::Check(NotActionable::Disabled { .. })),
        "{error}"
    );
    assert!(error.to_string().contains("an annotation"), "{error}");
    Ok(())
}

#[test]
fn a_button_with_no_on_press_is_disabled_by_the_pointer_probe() -> icedwright::Result {
    let mut ui = zoo::harness(Page::Forms)?;
    let error = action_error(
        ui.get_by_role(role::Button)
            .name("Plain")
            .click_with(Click::new().timeout(VirtualDuration::from_millis(200))),
    );
    assert!(error.to_string().contains("the pointer probe"), "{error}");
    Ok(())
}

#[test]
fn a_missing_node_times_out_with_the_locator_diagnosis() -> icedwright::Result {
    let mut ui = zoo::harness(Page::Forms)?;
    let before = ui.now();
    let error = action_error(ui.get_by_role(role::Button).name("Sav").click());
    assert!(
        matches!(&error.reason, ActionFailure::Timeout { .. }),
        "{error}"
    );
    assert!(error.to_string().contains("not attached"), "{error}");
    assert_eq!(ui.now() - before, ui.default_timeout());
    Ok(())
}

#[test]
fn trial_runs_the_checks_and_sends_nothing() -> icedwright::Result {
    let mut ui = zoo::harness(Page::Forms)?;
    let report = ui
        .get_by_role(role::Button)
        .name("Save")
        .click_with(Click::new().trial())?
        .report;
    assert!(report.point.is_some());
    assert!(ui.state().presses.is_empty());
    Ok(())
}

#[test]
fn right_click_sends_the_right_button() -> icedwright::Result {
    let mut ui = zoo::harness(Page::Forms)?;
    let report = ui
        .get_by_role(role::Button)
        .name("Save")
        .right_click()?
        .report;
    assert!(
        ui.state().presses.is_empty(),
        "a button takes only the left button"
    );
    assert!(
        report
            .warnings
            .iter()
            .any(|w| w.contains("nothing captured"))
    );
    Ok(())
}

#[test]
fn fill_replaces_the_value_and_filling_twice_works() -> icedwright::Result {
    let mut ui = zoo::harness(Page::Forms)?;
    let mut title = ui.get_by_role(role::TextBox).name("Title");
    title.fill("Garden plan")?;
    title.fill("Vegetable plan")?;
    assert_eq!(ui.state().title, "Vegetable plan");
    ui.get_by_role(role::Button).name("Save").click()?;
    ui.get_by_role(role::TextBox).name("Title").fill("Again")?;
    assert_eq!(ui.state().title, "Again");
    Ok(())
}

// milestone: Core
#[test]
fn input_method_events_need_a_field_that_enabled_the_input_method() -> icedwright::Result {
    let mut ui = zoo::harness(Page::Forms)?;
    let error = match ui.ime().commit("か") {
        Err(Error::Action(error)) => error,
        other => panic!("expected an action error, got {other:?}"),
    };
    assert_eq!(error.action, "ime().commit");
    assert!(
        matches!(error.reason, ActionFailure::ImeNotEnabled { .. }),
        "{error}"
    );
    assert!(
        error.to_string().contains("asked for an input method"),
        "{error}"
    );
    assert_eq!(ui.state().title, "");

    ui.get_by_role(role::TextBox).name("Title").focus()?;
    ui.ime().compose(&["k", "ka"], "か")?;
    assert_eq!(ui.state().title, "か");
    Ok(())
}

#[test]
fn clear_empties_the_field() -> icedwright::Result {
    let mut ui = zoo::harness(Page::Forms)?;
    ui.get_by_role(role::TextBox).name("Title").fill("Garden")?;
    ui.get_by_role(role::TextBox).name("Title").clear()?;
    assert_eq!(ui.state().title, "");
    Ok(())
}

#[test]
fn press_sequentially_types_key_by_key() -> icedwright::Result {
    let mut ui = zoo::harness(Page::Forms)?;
    ui.get_by_role(role::TextBox)
        .name("Title")
        .press_sequentially_with(
            "Hi you",
            Type::new().delay(VirtualDuration::from_millis(10)),
        )?;
    assert_eq!(ui.state().title, "Hi you");
    let typed = ui
        .messages()
        .iter()
        .filter(|record| matches!(record.message, Message::Title(_)))
        .count();
    assert_eq!(typed, 6);
    Ok(())
}

#[test]
fn a_field_without_on_input_is_not_editable() -> icedwright::Result {
    let mut ui = zoo::harness(Page::Forms)?;
    let mut locked = ui.get_by_role(role::TextBox).name("Locked");
    let error = action_error(
        locked.press_sequentially_with("x", Type::new().timeout(VirtualDuration::from_millis(100))),
    );
    assert!(error.to_string().contains("not editable"), "{error}");
    Ok(())
}

#[test]
fn focus_then_keyboard_type_text_and_press() -> icedwright::Result {
    let mut ui = zoo::harness(Page::Forms)?;
    ui.get_by_role(role::TextBox).name("Title").focus()?;
    ui.keyboard().type_text("ab")?;
    ui.keyboard().press(chord!(Backspace))?;
    ui.get_by_role(role::TextBox)
        .name("Title")
        .press(chord!(End))?;
    ui.keyboard().insert_text("c")?;
    assert_eq!(ui.state().title, "ac");
    Ok(())
}

#[test]
fn focus_on_a_node_that_cannot_take_focus_is_refused() -> icedwright::Result {
    let mut ui = zoo::harness(Page::Forms)?;
    let error = action_error(ui.get_by_role(role::Button).name("Save").focus());
    assert!(
        matches!(error.reason, ActionFailure::NotFocusable { .. }),
        "{error}"
    );
    Ok(())
}

#[test]
fn check_and_uncheck_wait_for_the_state() -> icedwright::Result {
    let mut ui = zoo::harness(Page::Forms)?;
    ui.get_by_role(role::CheckBox).name("Done").check()?;
    assert!(ui.state().done);
    let again = ui.get_by_role(role::CheckBox).name("Done").check()?.report;
    assert!(
        again.point.is_none(),
        "already checked, so nothing is clicked"
    );
    ui.get_by_role(role::CheckBox).name("Done").uncheck()?;
    assert!(!ui.state().done);
    ui.get_by_role(role::CheckBox)
        .name("Done")
        .set_checked(true)?;
    assert!(ui.state().done);
    Ok(())
}

#[test]
fn a_checkbox_whose_message_is_ignored_did_not_change() -> icedwright::Result {
    let mut ui = zoo::harness(Page::Forms)?;
    let error = action_error(ui.get_by_role(role::CheckBox).name("Stuck").check());
    assert!(
        matches!(error.reason, ActionFailure::StateDidNotChange { .. }),
        "{error}"
    );
    assert!(ui.state().later, "the click was sent");
    Ok(())
}

#[test]
fn an_unreported_checked_state_is_unknown_at_once() -> icedwright::Result {
    let mut ui = zoo::harness(Page::Forms)?;
    let before = ui.now();
    let error = action_error(ui.get_by_role(role::CheckBox).name("Unknown").check());
    assert!(
        matches!(error.reason, ActionFailure::StateUnknown { .. }),
        "{error}"
    );
    assert_eq!(ui.now(), before);
    Ok(())
}

#[test]
fn press_toggle_expand_and_collapse() -> icedwright::Result {
    let mut ui = zoo::harness(Page::Forms)?;
    ui.get_by_role(role::ToggleButton)
        .name("Power")
        .press_toggle(true)?;
    assert!(ui.state().power);
    ui.get_by_role(role::Button).name("More").expand()?;
    assert!(ui.state().more);
    ui.get_by_role(role::Button).name("More").collapse()?;
    assert!(!ui.state().more);
    Ok(())
}

#[test]
fn select_option_and_select_pick_from_a_list_box() -> icedwright::Result {
    let mut ui = zoo::harness(Page::Forms)?;
    ui.get_by_role(role::ListBox)
        .name("Fruit")
        .select_option("Banana")?;
    assert_eq!(ui.state().fruit, Some("Banana"));
    ui.get_by_role(role::ListBox)
        .name("Fruit")
        .select_option(OptionMatch::index(2))?;
    assert_eq!(ui.state().fruit, Some("Cherry"));
    ui.get_by_role(role::ListOption).name("Apple").select()?;
    assert_eq!(ui.state().fruit, Some("Apple"));
    Ok(())
}

#[test]
fn select_option_on_a_bare_pick_list_explains_why_it_cannot() -> icedwright::Result {
    let mut ui = zoo::harness(Page::Forms)?;
    let error = action_error(
        ui.get_by_role(role::ComboBox)
            .name("Colour")
            .select_option("Red"),
    );
    assert!(
        matches!(error.reason, ActionFailure::NoOptions { .. }),
        "{error}"
    );
    assert!(error.to_string().contains("pick_list"), "{error}");
    Ok(())
}

#[test]
fn set_value_drags_the_slider_and_refuses_out_of_range() -> icedwright::Result {
    let mut ui = zoo::harness(Page::Forms)?;
    ui.get_by_role(role::Slider)
        .name("Volume")
        .set_value(42.0)?;
    assert_eq!(ui.state().volume, 42.0);
    let error = action_error(ui.get_by_role(role::Slider).name("Volume").set_value(140.0));
    assert!(
        matches!(error.reason, ActionFailure::ValueOutOfRange { .. }),
        "{error}"
    );
    Ok(())
}

#[test]
fn drag_to_presses_moves_and_releases_over_the_target() -> icedwright::Result {
    let mut ui = zoo::harness(Page::Forms)?;
    let report = ui
        .get_by_role(role::ListItem)
        .name("Card")
        .drag_with(
            icedwright_locator::get_by_role(role::Region).name("Bin"),
            Drag::new().steps(NonZeroU16::new(3).unwrap()),
        )?
        .report;
    assert_eq!(ui.state().dropped_on, Some("Bin"));
    assert!(report.messages.iter().any(|m| m == "Grab"));
    Ok(())
}

#[test]
fn drop_files_moves_over_the_node_and_drops() -> icedwright::Result {
    let mut ui = zoo::harness(Page::Forms)?;
    ui.get_by_role(role::Region)
        .name("Bin")
        .drop_files(["/tmp/notes.md"])?;
    assert_eq!(
        ui.state().files,
        vec![std::path::PathBuf::from("/tmp/notes.md")]
    );
    Ok(())
}

#[test]
fn a_click_in_nested_scrollables_scrolls_both_into_view() -> icedwright::Result {
    let mut ui = zoo::harness(Page::Scrolling)?;
    let report = ui
        .get_by_role(role::Button)
        .name("Inner 19")
        .click()?
        .report;
    assert_eq!(ui.state().presses, vec!["Inner 19"]);
    assert_eq!(report.scrolls.len(), 2, "{report:?}");
    assert!(
        ui.state()
            .scrolls
            .iter()
            .any(|(which, y)| *which == "inner" && *y > 0.0)
    );
    assert!(
        ui.state()
            .scrolls
            .iter()
            .any(|(which, y)| *which == "outer" && *y > 0.0)
    );
    Ok(())
}

#[test]
fn scroll_into_view_and_a_wheel_scroll() -> icedwright::Result {
    let mut ui = zoo::harness(Page::Scrolling)?;
    let report = ui
        .get_by_role(role::Button)
        .name("Inner 5")
        .scroll_into_view()?
        .report;
    assert!(!report.scrolls.is_empty());
    let mut outer = ui.get_by_text("Spacer 2");
    outer.scroll(Logical(Vector::new(0.0, 30.0)))?;
    let last = ui.state().scrolls.last().copied();
    assert!(matches!(last, Some(("outer", _))), "{last:?}");
    Ok(())
}

#[test]
fn a_scrim_covering_a_button_keeps_the_click_waiting() -> icedwright::Result {
    let mut ui = zoo::harness(Page::Overlay)?;
    let error = action_error(
        ui.get_by_role(role::Button)
            .name("Under")
            .click_with(Click::new().timeout(VirtualDuration::from_millis(300))),
    );
    assert!(error.to_string().contains("covered"), "{error}");
    ui.dispatch(Message::HideScrim)?;
    ui.get_by_role(role::Button).name("Under").click()?;
    assert_eq!(ui.state().presses, vec!["under"]);
    Ok(())
}

#[test]
fn an_open_menu_overlay_covers_the_button_under_it() -> icedwright::Result {
    let mut ui = zoo::harness(Page::Overlay)?;
    ui.dispatch(Message::HideScrim)?;
    ui.get_by_role(role::ComboBox).name("Colour").click()?;
    let error = action_error(
        ui.get_by_role(role::Button)
            .name("Below")
            .click_with(Click::new().timeout(VirtualDuration::from_millis(300))),
    );
    assert!(error.to_string().contains("covered"), "{error}");
    assert!(ui.state().presses.is_empty());
    Ok(())
}

#[test]
fn select_text_on_a_field_uses_the_keyboard() -> icedwright::Result {
    let mut ui = zoo::harness(Page::Forms)?;
    ui.get_by_role(role::TextBox)
        .name("Title")
        .fill("hello world")?;
    ui.get_by_role(role::TextBox)
        .name("Title")
        .select_text_range(6..11)?;
    ui.keyboard().type_text("there")?;
    assert_eq!(ui.state().title, "hello there");
    ui.get_by_role(role::TextBox).name("Title").select_text()?;
    ui.keyboard().type_text("x")?;
    assert_eq!(ui.state().title, "x");
    Ok(())
}

#[test]
fn a_byte_range_of_plain_text_needs_caret_geometry() -> icedwright::Result {
    let mut ui = zoo::harness(Page::Forms)?;
    let error = action_error(ui.get_by_text("Typed").select_text_range(0..2));
    assert!(
        matches!(error.reason, ActionFailure::NoTextGeometry { .. }),
        "{error}"
    );
    Ok(())
}

#[test]
fn the_mouse_device_moves_presses_and_reports_its_position() -> icedwright::Result {
    let mut ui = zoo::harness(Page::Forms)?;
    let resolved = ui.get_by_role(role::Button).name("Save").resolve()?;
    let centre = resolved.node().map(|n| n.bounds.center()).unwrap();
    assert_eq!(ui.mouse().position(), None);
    ui.mouse()
        .move_to(Logical(centre), NonZeroU16::new(2).unwrap())?;
    assert_eq!(ui.mouse().position(), Some(Logical(centre)));
    ui.mouse().down(iced::mouse::Button::Left)?;
    ui.mouse().up(iced::mouse::Button::Left)?;
    assert_eq!(ui.state().presses, vec!["save"]);
    let error = ui.mouse().down(iced::mouse::Button::Left).unwrap_err();
    assert!(error.to_string().contains("6 px"), "{error}");
    ui.mouse().leave()?;
    assert_eq!(ui.mouse().position(), None);
    Ok(())
}

#[test]
fn the_mouse_device_clicks_a_window_point() -> icedwright::Result {
    let mut ui = zoo::harness(Page::Forms)?;
    let resolved = ui.get_by_role(role::Button).name("Save").resolve()?;
    let centre = resolved.node().map(|n| n.bounds.center()).unwrap();
    ui.mouse().click(Logical(centre), MouseClick::new())?;
    assert_eq!(ui.state().presses, vec!["save"]);
    assert_eq!(ui.mouse().position(), Some(Logical(centre)));
    Ok(())
}

#[test]
fn keyboard_down_holds_a_modifier_until_up() -> icedwright::Result {
    let mut ui = zoo::harness(Page::Forms)?;
    ui.get_by_role(role::TextBox).name("Title").focus()?;
    ui.keyboard().down(keystroke!(Key(Shift)))?;
    assert_eq!(ui.keyboard().held(), ModifierSet::SHIFT);
    ui.keyboard().up(keystroke!(Key(Shift)))?;
    assert_eq!(ui.keyboard().held(), ModifierSet::NONE);
    Ok(())
}

#[test]
fn a_held_modifier_applies_to_pressed_keys_and_stays_held() -> icedwright::Result {
    let mut ui = zoo::harness(Page::Forms)?;
    ui.get_by_role(role::TextBox).name("Title").focus()?;
    ui.keyboard().type_text("ab")?;
    ui.keyboard().down(keystroke!(Key(Shift)))?;
    ui.keyboard().press(chord!(Code(KeyC)))?;
    ui.keyboard().press(chord!(Ctrl + ArrowLeft))?;
    ui.keyboard().press(chord!(Home))?;
    assert_eq!(ui.keyboard().held(), ModifierSet::SHIFT);
    ui.keyboard().up(keystroke!(Key(Shift)))?;
    ui.keyboard().type_text("x")?;
    assert_eq!(ui.state().title, "x");
    Ok(())
}
