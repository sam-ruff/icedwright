//! Importing a Markdown file, by dropping it on the window or through the desktop's picker,
//! which is the only way on Wayland, where winit delivers no drops.

mod common;

use std::path::PathBuf;

use icedwright::Platform;
use icedwright::prelude::*;
use notes::desktop::PickFile;

fn plan_file<P: TestProgram>(app: &common::App<P>) -> icedwright::Result<PathBuf> {
    let file = app.data_dir().join("plan.md");
    std::fs::write(&file, "# Vegetables\n\nCarrots and leeks.")?;
    Ok(file)
}

// --8<-- [start:drop-files]
// milestone: Tasks, fakes and iced-cube
#[test]
fn hovering_shows_the_drop_zone_and_a_dropped_file_is_imported() -> icedwright::Result {
    let mut ui = common::harness()?;
    let file = plan_file(&ui)?;
    let drop_zone = || get_by_role(role::Region).name("Drop zone");

    ui.main_window()?.hover_files([file.clone()])?;
    expect(ui.locate(drop_zone())).to_be_visible()?;
    ui.main_window()?.leave_files()?;
    expect(ui.locate(drop_zone())).to_be_hidden()?;

    ui.main_window()?.drop_files([file])?;
    expect(ui.locate(drop_zone())).to_be_hidden()?;
    expect(ui.get_by_role(role::TextBox).name("Title")).to_have_value("Vegetables")?;
    expect(ui.get_by_role(role::ListItem).name("Vegetables")).to_be_visible()?;
    Ok(())
}
// --8<-- [end:drop-files]

// --8<-- [start:wayland]
// milestone: Tasks, fakes and iced-cube
#[test]
fn on_wayland_a_drop_fails_and_the_picker_imports_the_same_note() -> icedwright::Result {
    let services = common::Services::new(&common::test_name())?;
    let builder = Harness::builder(services.program()).platform(Platform::Wayland);
    let mut ui = services.boot(builder)?;
    let file = plan_file(&ui)?;

    assert!(ui.main_window()?.drop_files([file.clone()]).is_err());
    expect(ui.get_by_role(role::TextBox).name("Title")).to_be_hidden()?;

    ui.tasks().rules().hold::<PickFile>();
    ui.get_by_role(role::Button).name("Import").click()?;
    ui.tasks().resolve::<PickFile>(Some(file))?;
    expect(ui.get_by_role(role::TextBox).name("Title")).to_have_value("Vegetables")?;
    Ok(())
}
// --8<-- [end:wayland]

// milestone: Tasks, fakes and iced-cube
#[test]
fn a_cancelled_picker_imports_nothing() -> icedwright::Result {
    let mut ui = common::harness()?;
    ui.tasks().rules().hold::<PickFile>();
    ui.get_by_role(role::Button).name("Import").click()?;
    ui.tasks().resolve::<PickFile>(None)?;
    expect(ui.get_by_text("Pick a note to read it.")).to_be_visible()?;
    Ok(())
}
