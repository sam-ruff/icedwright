//! Opening, scoping, focusing, closing and resizing the daemon's windows.

mod common;

use icedwright::prelude::*;
use icedwright::units::Rect;
use icedwright::{RoleKind, WindowInfo};
use windows::{Ids, Kind, PREFERENCES_TITLE};

fn is_preferences(info: &WindowInfo) -> bool {
    info.title == PREFERENCES_TITLE
}

fn bounds<P: TestProgram, R: RoleKind>(mut handle: Handle<'_, P, R>) -> icedwright::Result<Rect> {
    let resolved = handle.resolve()?;
    let node = resolved.node().ok_or_else(|| {
        icedwright::Error::other(std::io::Error::other("the node left its own tree"))
    })?;
    Ok(node.bounds)
}

// --8<-- [start:open-and-scope]
// milestone: Tasks, fakes and iced-cube
#[test]
fn preferences_opens_a_second_window_and_scoped_locators_find_its_switch() -> icedwright::Result {
    let mut h = common::harness()?;
    let main = h.main_window()?.id();
    h.get_by_role(role::Button).name("Preferences").click()?;
    let preferences = h.wait_for_window(is_preferences)?;
    h.expect_windows().to_have_count(2)?;
    h.expect_windows()
        .window(preferences)
        .to_have_title(PREFERENCES_TITLE)?;
    assert_eq!(h.state().window(Kind::Preferences), Some(preferences));

    expect(h.window(preferences)?.get_by_test_id(Ids::DarkMode)).to_be_visible()?;
    (!expect(
        h.window(preferences)?
            .get_by_role(role::Switch)
            .name("Dark mode"),
    ))
    .to_be_checked()?;
    expect(h.window(main)?.get_by_test_id(Ids::DarkMode)).to_have_count(0)?;
    Ok(())
}
// --8<-- [end:open-and-scope]

// milestone: Tasks, fakes and iced-cube
#[test]
fn closing_preferences_from_inside_returns_focus_to_the_main_window() -> icedwright::Result {
    let mut h = common::harness()?;
    let main = h.main_window()?.id();
    h.get_by_role(role::Button).name("Preferences").click()?;
    let preferences = h.wait_for_window(is_preferences)?;
    assert_eq!(h.focused(), Some(preferences));

    h.window(preferences)?
        .get_by_role(role::Button)
        .name("Close")
        .click()?;
    assert_eq!(h.windows(), vec![main]);
    assert_eq!(h.focused(), Some(main));
    assert_eq!(h.state().window(Kind::Preferences), None);
    h.expect_windows().to_have_count(1)?;
    Ok(())
}

// --8<-- [start:close]
// milestone: Tasks, fakes and iced-cube
#[test]
fn closing_the_main_window_exits_only_when_it_is_the_last() -> icedwright::Result {
    let mut h = common::harness()?;
    h.get_by_role(role::Button).name("Preferences").click()?;
    let preferences = h.wait_for_window(is_preferences)?;

    h.main_window()?.request_close()?;
    assert!(!h.has_exited());
    assert_eq!(h.windows(), vec![preferences]);
    assert_eq!(h.focused(), Some(preferences));

    h.window(preferences)?.request_close()?;
    assert!(h.has_exited());
    assert_eq!(h.state().window_count(), 0);
    Ok(())
}
// --8<-- [end:close]

// --8<-- [start:resize]
// milestone: Tasks, fakes and iced-cube
#[test]
fn resizing_the_main_window_reflows_its_panels() -> icedwright::Result {
    let mut h = common::harness()?;
    let name = bounds(h.get_by_test_id(Ids::Name))?;
    let button = bounds(h.get_by_role(role::Button).name("Preferences"))?;
    assert!(button.x > name.x + name.width, "{name:?} {button:?}");

    h.main_window()?.resize((400.0, 480.0))?;
    let name = bounds(h.get_by_test_id(Ids::Name))?;
    let button = bounds(h.get_by_role(role::Button).name("Preferences"))?;
    assert_eq!(button.x, name.x, "{name:?} {button:?}");
    assert!(button.y > name.y + name.height, "{name:?} {button:?}");

    h.main_window()?.resize((720.0, 480.0))?;
    let name = bounds(h.get_by_test_id(Ids::Name))?;
    let button = bounds(h.get_by_role(role::Button).name("Preferences"))?;
    assert!(button.x > name.x + name.width, "{name:?} {button:?}");
    Ok(())
}
// --8<-- [end:resize]

// --8<-- [start:focus]
// milestone: Tasks, fakes and iced-cube
#[test]
fn each_window_keeps_its_own_focus() -> icedwright::Result {
    let mut h = common::harness()?;
    let main = h.main_window()?.id();
    h.get_by_role(role::Button).name("Preferences").click()?;
    let preferences = h.wait_for_window(is_preferences)?;
    h.window(main)?
        .get_by_role(role::TextBox)
        .name("Name")
        .fill("Ada")?;
    h.window(preferences)?
        .get_by_role(role::TextBox)
        .name("Display name")
        .fill("Countess")?;

    expect(h.window(preferences)?.get_by_test_id(Ids::DisplayName)).to_be_focused()?;
    expect(h.window(main)?.get_by_test_id(Ids::Name)).to_be_focused()?;

    h.window(main)?.focus()?;
    assert_eq!(h.focused(), Some(main));
    h.keyboard().type_text(" L")?;
    expect(h.window(main)?.get_by_role(role::TextBox).name("Name")).to_have_value("Ada L")?;
    expect(
        h.window(preferences)?
            .get_by_role(role::TextBox)
            .name("Display name"),
    )
    .to_have_value("Countess")?;
    Ok(())
}
// --8<-- [end:focus]
