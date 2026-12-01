//! The display tests' client calls against `examples/remote-demo` running in an in-process
//! harness through `HarnessConnection`, on virtual time and with no display.

use std::sync::Arc;

use icedwright::Harness;
use icedwright_remote::prelude::*;
use icedwright_remote::{Connection, HarnessConnection, WindowOrdinal};

fn connect() -> Result<RemoteApp> {
    let connection =
        HarnessConnection::builder("remote-demo", || Harness::new(remote_demo::program()))
            .resolvable::<remote_demo::Load>()
            .spawn()?;
    let connection: Arc<dyn Connection> = Arc::new(connection);
    RemoteApp::with_connection(connection, RemoteConfig::default())
}

#[test]
fn adding_an_item_through_the_harness() -> Result {
    let mut app = connect()?;
    assert_eq!(app.welcome().windows.len(), 2);
    let _ = app
        .get_by_role(role::TextBox)
        .name("New item")
        .fill("Milk")?;
    let _ = app.keyboard().press(chord!(Enter))?;
    expect(app.get_by_role(role::ListItem).name("Milk")).to_be_visible()?;
    let status = app.close()?;
    assert!(status.is_none());
    Ok(())
}

#[test]
fn a_click_inside_the_open_dropdown_reaches_the_overlay_through_the_harness() -> Result {
    let mut app = connect()?;
    let _ = app.get_by_role(role::ComboBox).name("Sort").click()?;
    let _ = app.get_by_text("Newest first").click()?;
    expect(app.get_by_role(role::ComboBox).name("Sort")).to_have_value("Newest first")?;
    Ok(())
}

#[test]
fn the_shortcut_reaches_the_subscription_through_the_harness() -> Result {
    let mut app = connect()?;
    // The harness broadcasts input to subscriptions itself, so no OS keyboard is needed.
    let _ = app.keyboard().press(chord!(Ctrl + K))?;
    expect(app.get_by_role(role::ListItem).name("Shortcut")).to_be_visible()?;
    Ok(())
}

#[test]
fn holding_and_resolving_the_load_task_through_the_harness() -> Result {
    let mut app = connect()?;
    let rule = app.tasks().hold::<remote_demo::Load>()?;
    let _ = app.get_by_role(role::Button).name("Load").click()?;
    let task = app.tasks().next_task::<remote_demo::Load>()?;
    expect(app.get_by_role(role::ProgressIndicator).name("Loading")).to_be_visible()?;
    app.tasks().resolve_task(task, "Loaded".to_owned())?;
    app.tasks().remove(rule)?;
    expect(app.get_by_role(role::ListItem).name("Loaded")).to_be_visible()?;
    app.wait_for_idle()?;
    Ok(())
}

#[test]
fn a_test_returning_the_harness_error_uses_one_question_mark() -> icedwright::Result {
    let mut harness = Harness::new(remote_demo::program())?;
    harness.settle()?;
    let mut app = connect()?;
    let _ = app
        .get_by_role(role::TextBox)
        .name("New item")
        .fill("Milk")?;
    let _ = app.keyboard().press(chord!(Enter))?;
    expect(app.get_by_role(role::ListItem).name("Milk")).to_be_visible()?;
    Ok(())
}

#[test]
fn set_value_lands_on_an_unevenly_placed_step_through_the_harness() -> Result {
    let mut app = connect()?;
    // 3 maps evenly to 0.6 of the track, where step 4 sits, so the click alone would miss.
    for value in [3.0, 1.0, 2.0] {
        let report = app
            .get_by_role(role::Slider)
            .name("Moments")
            .set_value(value)?;
        assert!(report.warnings.is_empty(), "{:?}", report.warnings);
        expect(app.get_by_role(role::Slider).name("Moments")).to_have_value(value)?;
    }
    Ok(())
}

#[test]
fn the_second_window_renders_through_the_harness() -> Result {
    let mut app = connect()?;
    let frame = app.render(WindowOrdinal(1))?;
    let size = frame.size().get();
    assert_eq!((size.width, size.height), (320, 200));
    Ok(())
}
