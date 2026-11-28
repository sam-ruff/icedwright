//! Sessions on the example apps that studio's frame suite traces: long lists, held tasks,
//! animations and a second window, so every kind of step has frames to tell apart.

#![allow(dead_code, reason = "each suite uses its own subset of these sessions")]

use std::path::Path;

use iced::theme::Mode;
use icedwright::prelude::*;
use icedwright::{Draw, units};
use icedwright_trace::{TraceConfig, TraceMode};
use todo::store::{MemoryStore, SaveTodos};
use todo::{Annotations, Ids};

fn traced(dir: &Path) -> TraceConfig {
    TraceConfig::new().mode(TraceMode::Always).out_dir(dir)
}

/// The todo app over twenty steps: items added by click and by Enter, a save held and
/// answered, items ticked, one deleted, the filters switched, and time advanced past the toast.
pub fn todo_long(dir: &Path) -> icedwright::Result<()> {
    let program = todo::program(Box::new(MemoryStore::new(Vec::new())), Annotations::On);
    let mut ui = Harness::builder(program)
        .size((640.0, 480.0))
        .trace(traced(dir))
        .tasks(|rules| {
            rules.hold::<SaveTodos>();
        })
        .build()?;
    let field = || get_by_test_id(Ids::NewItem).into_role::<role::TextBox>();
    for title in ["Buy milk", "Water the beans", "Sow the leeks"] {
        ui.locate(field()).fill(title)?;
        ui.get_by_role(role::Button).name("Add").click()?;
        ui.tasks().resolve::<SaveTodos>(Ok(()))?;
    }
    ui.locate(field()).fill("Mend the fence")?;
    ui.locate(field()).press(chord!(Enter))?;
    ui.tasks().resolve::<SaveTodos>(Ok(()))?;
    ui.get_by_role(role::CheckBox).name("Buy milk").check()?;
    ui.tasks().resolve::<SaveTodos>(Ok(()))?;
    ui.get_by_role(role::CheckBox)
        .name("Sow the leeks")
        .check()?;
    ui.tasks().resolve::<SaveTodos>(Ok(()))?;
    expect(ui.get_by_role(role::ListItem)).to_have_count(4)?;
    ui.get_by_role(role::ToggleButton).name("Active").click()?;
    expect(ui.get_by_role(role::ListItem)).to_have_count(2)?;
    ui.get_by_role(role::ToggleButton).name("All").click()?;
    ui.advance(VirtualDuration::from_secs(3))?;
    expect(ui.get_by_text("Mend the fence")).to_be_visible()?;
    Ok(())
}

/// A todo session that fails, traced in the default on-failure mode: the trace is written only
/// because the last expect fails, and every step must still have its own frames.
pub fn todo_on_failure(dir: &Path) -> icedwright::Result<()> {
    let program = todo::program(Box::new(MemoryStore::new(Vec::new())), Annotations::On);
    let mut ui = Harness::builder(program)
        .size((640.0, 480.0))
        .trace(TraceConfig::new().mode(TraceMode::OnFailure).out_dir(dir))
        .build()?;
    let field = || get_by_test_id(Ids::NewItem).into_role::<role::TextBox>();
    for title in ["Buy milk", "Water the beans"] {
        ui.locate(field()).fill(title)?;
        ui.get_by_role(role::Button).name("Add").click()?;
    }
    ui.get_by_role(role::CheckBox).name("Buy milk").check()?;
    let missing = expect(ui.get_by_text("Sow the leeks"))
        .timeout(VirtualDuration::from_millis(100))
        .to_be_visible();
    if missing.is_ok() {
        return Err(icedwright::Error::other(std::io::Error::other(
            "the planted failure must fail",
        )));
    }
    Ok(())
}

/// The widget zoo's forms page: buttons, a field filled and typed into, a checkbox, a
/// slider and a toggler, plain and annotated.
pub fn zoo_forms(dir: &Path) -> icedwright::Result<()> {
    let mut ui = Harness::builder(widget_zoo::program(widget_zoo::Page::Forms))
        .trace(traced(dir))
        .build()?;
    let annotated = || get_by_test_id(widget_zoo::Ids::Annotated);
    let plain = || get_by_test_id(widget_zoo::Ids::Plain);
    ui.locate(plain().get_by_text("Enabled")).click()?;
    ui.locate(annotated().get_by_role(role::Button).name("Enabled"))
        .click()?;
    let field = annotated().get_by_role(role::TextBox).name("Editable");
    ui.locate(&field).fill("hello")?;
    ui.locate(&field).press_sequentially(" there")?;
    expect(ui.locate(&field)).to_have_value("hello there")?;
    ui.locate(annotated().get_by_role(role::CheckBox).name("Subscribe"))
        .check()?;
    ui.locate(annotated().get_by_role(role::Slider).name("Volume"))
        .set_value(42.0)?;
    ui.locate(
        annotated()
            .get_by_role(role::ToggleButton)
            .name("Notifications"),
    )
    .press_toggle(true)?;
    Ok(())
}

/// The motion app: a sliding panel clicked while it moves, a chart that grows, and clicks
/// that wait for the target to stand still, each frame drawn.
pub fn motion(dir: &Path) -> icedwright::Result<()> {
    let mut ui = Harness::builder(motion::program())
        .size(Logical(units::Size::new(1280.0, 820.0)))
        .frame_interval(VirtualDuration::from_millis(10))
        .draw(Draw::EveryFrame)
        .trace(traced(dir))
        .build()?;
    ui.advance(VirtualDuration::from(motion::CHART_GROW))?;
    ui.get_by_role(role::Button).name("Panel").click()?;
    ui.next_frame()?;
    ui.get_by_role(role::Button).name("Panel action").click()?;
    ui.advance(VirtualDuration::from_millis(250))?;
    ui.get_by_role(role::Button).name("Panel").click()?;
    ui.advance(VirtualDuration::from_millis(500))?;
    Ok(())
}

/// The windows daemon: Preferences opened as a second window, its switch flipped, and the
/// window closed again.
pub fn windows(dir: &Path) -> icedwright::Result<()> {
    let mut ui = Harness::builder(windows::program())
        .system_theme(Mode::Light)
        .draw(Draw::EveryFrame)
        .trace(traced(dir))
        .build()?;
    ui.get_by_role(role::Button).name("Preferences").click()?;
    let preferences = ui.wait_for_window(|info| info.title == windows::PREFERENCES_TITLE)?;
    ui.window(preferences)?
        .get_by_role(role::Switch)
        .name("Dark mode")
        .check()?;
    ui.window(preferences)?
        .get_by_role(role::Button)
        .name("Close")
        .click()?;
    ui.expect_windows().to_have_count(1)?;
    Ok(())
}
