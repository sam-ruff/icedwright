//! Themes and scale factors per window: the main window's `theme` returns `None` unless dark
//! mode is on, and Preferences always returns `Some(Light)`.

mod common;

use iced::theme::Mode;
use icedwright::WindowInfo;
use icedwright::prelude::*;
use windows::PREFERENCES_TITLE;

fn is_preferences(info: &WindowInfo) -> bool {
    info.title == PREFERENCES_TITLE
}

// --8<-- [start:theme-per-window]
// milestone: Tasks, fakes and iced-cube
#[test]
fn the_dark_mode_switch_changes_the_main_window_and_not_preferences() -> icedwright::Result {
    let mut h = common::harness()?;
    let main = h.main_window()?.id();
    h.get_by_role(role::Button).name("Preferences").click()?;
    let preferences = h.wait_for_window(is_preferences)?;
    h.expect_windows()
        .window(main)
        .to_have_theme_mode(Mode::Light)?;

    h.window(preferences)?
        .get_by_role(role::Switch)
        .name("Dark mode")
        .check()?;
    assert!(h.state().dark());
    h.expect_windows()
        .window(main)
        .to_have_theme_mode(Mode::Dark)?;
    h.expect_windows()
        .window(preferences)
        .to_have_theme_mode(Mode::Light)?;

    h.window(preferences)?
        .get_by_role(role::Switch)
        .name("Dark mode")
        .uncheck()?;
    h.expect_windows()
        .window(main)
        .to_have_theme_mode(Mode::Light)?;
    Ok(())
}
// --8<-- [end:theme-per-window]

// milestone: Tasks, fakes and iced-cube
#[test]
fn the_window_without_a_theme_of_its_own_follows_the_system() -> icedwright::Result {
    let mut h = common::harness_in(Mode::Dark)?;
    let main = h.main_window()?.id();
    h.get_by_role(role::Button).name("Preferences").click()?;
    let preferences = h.wait_for_window(is_preferences)?;
    h.expect_windows()
        .window(main)
        .to_have_theme_mode(Mode::Dark)?;
    h.expect_windows()
        .window(preferences)
        .to_have_theme_mode(Mode::Light)?;

    h.set_system_theme(Mode::Light)?;
    h.expect_windows()
        .window(main)
        .to_have_theme_mode(Mode::Light)?;
    h.expect_windows()
        .window(preferences)
        .to_have_theme_mode(Mode::Light)?;

    h.set_system_theme(Mode::Dark)?;
    h.expect_windows()
        .window(main)
        .to_have_theme_mode(Mode::Dark)?;
    h.expect_windows()
        .window(preferences)
        .to_have_theme_mode(Mode::Light)?;
    Ok(())
}

// --8<-- [start:scale-factor]
// milestone: Tasks, fakes and iced-cube
#[test]
fn a_scale_factor_of_two_doubles_the_frame_and_keeps_logical_bounds() -> icedwright::Result {
    let mut h = common::harness()?;
    let main = h.main_window()?.id();
    let before = h.render(main)?.size().get();
    let button = h.get_by_role(role::Button).name("Preferences").resolve()?;
    let logical = button.node().map(|node| node.bounds);

    h.main_window()?.set_scale_factor(ScaleFactor::TWO)?;
    let after = h.render(main)?.size().get();
    assert_eq!(
        (after.width, after.height),
        (before.width * 2, before.height * 2)
    );
    let button = h.get_by_role(role::Button).name("Preferences").resolve()?;
    assert_eq!(button.node().map(|node| node.bounds), logical);
    assert!(logical.is_some());
    Ok(())
}
// --8<-- [end:scale-factor]
