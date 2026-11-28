//! The controls page: the "Status" select, the title field's validation error, a popover that
//! covers the select, and a plain iced dialog built from `stack` and `opaque`.

mod common;

use cube::{Status, TITLE_REQUIRED};
use icedwright::actions::{ActionFailure, Blocker, NotActionable};
use icedwright::prelude::*;
use icedwright::units::Point;
use icedwright::{ActionError, Error};

/// The options of the open select. iced-cube draws them as plain text in its list overlay
/// until its `icedwright` feature reports them as options.
fn option(name: &str) -> Locator {
    get_by_widget_id("iced-cube-select-list").get_by_text(name)
}

// milestone: Tasks, fakes and iced-cube
#[test]
fn each_status_option_becomes_the_selected_value() -> icedwright::Result {
    let mut h = common::harness()?;
    common::show(&mut h, "Controls")?;
    let status = get_by_role(role::ComboBox).name("Status");
    expect(h.locate(&status)).to_have_value("Draft")?;
    // A combobox is editable, so icedwright will not nudge a second press on it; each opening
    // press goes to its own point, clear of the option presses as well.
    for (choice, wanted, x) in [
        ("Review", Status::Review, 30.0),
        ("Published", Status::Published, 60.0),
        ("Draft", Status::Draft, 160.0),
    ] {
        h.locate(&status)
            .click_with(Click::new().position(Logical(Point::new(x, 18.0))))?;
        h.locate(option(choice)).click()?;
        expect(h.locate(&status)).to_have_value(choice)?;
        assert_eq!(h.state().status(), wanted);
    }
    Ok(())
}

// milestone: Tasks, fakes and iced-cube
#[test]
fn the_title_error_is_the_fields_description_until_it_is_filled() -> icedwright::Result {
    let mut h = common::harness()?;
    common::show(&mut h, "Controls")?;
    let title = get_by_role(role::TextBox).name("Title");
    expect(h.locate(&title)).to_have_accessible_description(TITLE_REQUIRED)?;
    let empty = common::yaml(h.locate(&title))?;
    assert!(empty.contains("[invalid]"), "{empty}");

    h.locate(&title).fill("Quarterly plan")?;
    expect(h.locate(&title)).to_have_value("Quarterly plan")?;
    expect(h.get_by_text(TITLE_REQUIRED)).to_be_hidden()?;
    let filled = common::yaml(h.locate(&title))?;
    assert!(filled.contains("[invalid=false]"), "{filled}");
    Ok(())
}

// milestone: Tasks, fakes and iced-cube
#[test]
fn a_click_under_the_open_popover_fails_naming_it_and_works_once_dismissed() -> icedwright::Result {
    let mut h = common::harness()?;
    common::show(&mut h, "Controls")?;
    h.get_by_role(role::Button).name("Info").click()?;
    expect(h.get_by_role(role::Dialog).name("Info")).to_be_visible()?;

    let error = h.get_by_role(role::ComboBox).name("Status").click().err();
    let covered = match &error {
        Some(Error::Action(ActionError {
            reason: ActionFailure::Timeout { last, .. },
            ..
        })) => match &**last {
            Blocker::Check(NotActionable::Covered { by, .. }) => Some(by.to_string()),
            _ => None,
        },
        _ => None,
    };
    let by = covered.ok_or_else(|| Error::other(std::io::Error::other(format!("{error:?}"))))?;
    assert!(by.contains("Info"), "{by}");

    h.keyboard().press(chord!(Escape))?;
    expect(h.get_by_role(role::Dialog).name("Info")).to_be_hidden()?;
    h.get_by_role(role::ComboBox).name("Status").click()?;
    expect(h.locate(option("Review"))).to_be_visible()?;
    Ok(())
}

// milestone: Tasks, fakes and iced-cube
#[test]
fn the_plain_dialog_leaves_only_its_own_button_eligible() -> icedwright::Result {
    let mut h = common::harness()?;
    common::show(&mut h, "Controls")?;
    h.get_by_role(role::Button)
        .name("Open plain dialog")
        .click()?;
    expect(h.get_by_role(role::Scrim)).to_be_visible()?;
    expect(h.get_by_role(role::Button)).to_have_count(1)?;
    expect(h.get_by_role(role::Button)).to_have_accessible_name("Close")?;

    let error = h
        .get_by_role(role::Button)
        .name("Notify")
        .include_hidden(true)
        .click()
        .err();
    let inert = matches!(
        &error,
        Some(Error::Action(ActionError {
            reason: ActionFailure::Timeout { last, .. },
            ..
        })) if matches!(**last, Blocker::Check(NotActionable::Inert { .. }))
    );
    assert!(inert, "{error:?}");

    h.get_by_role(role::Button).name("Close").click()?;
    expect(h.get_by_role(role::Scrim)).to_have_count(0)?;
    h.get_by_role(role::Button).name("Notify").click()?;
    expect(h.get_by_text("Saved")).to_be_visible()?;
    Ok(())
}
