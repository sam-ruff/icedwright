//! The About window, whose theme is fixed while the main window follows the system, and the
//! custom drag area, which asks the platform to move the window.

mod common;

use iced::theme::Mode;
use icedwright::WindowRequest;
use icedwright::prelude::*;

// milestone: Tasks, fakes and iced-cube
#[test]
fn the_about_window_stays_light_when_the_system_goes_dark() -> icedwright::Result {
    let mut ui = common::harness()?;
    let main = ui.main_window()?.id();
    ui.get_by_role(role::Button).name("About").click()?;
    let about = ui.wait_for_window(|window| window.title == "About Notes")?;
    expect(ui.window(about)?.get_by_role(role::Button).name("Close")).to_be_visible()?;

    ui.set_system_theme(Mode::Dark)?;
    ui.expect_windows()
        .window(about)
        .to_have_theme_mode(Mode::Light)?;
    ui.expect_windows()
        .window(main)
        .to_have_theme_mode(Mode::Dark)?;

    ui.window(about)?
        .get_by_role(role::Button)
        .name("Close")
        .click()?;
    ui.expect_windows().to_have_count(1)?;
    Ok(())
}

// --8<-- [start:drag-request]
// milestone: Tasks, fakes and iced-cube
#[test]
fn pressing_the_drag_area_asks_to_drag_the_window() -> icedwright::Result {
    let mut ui = common::harness()?;
    ui.get_by_test_id(notes::Ids::DragArea).click()?;
    let requests = ui.main_window()?.requests()?.to_vec();
    assert_eq!(requests, [WindowRequest::Drag]);
    Ok(())
}
// --8<-- [end:drag-request]
