//! Booting: the draft written when the main window closes comes back at the next launch before
//! the first frame, the boot work ends in the same order every time, and the layout follows
//! the window's width.

mod common;

use icedwright::prelude::*;
use icedwright::snapshot::YamlOptions;
use notes::{Ids, Message};

/// Leaves a draft of "Vegetable plan" in the data directory by closing a dirty window.
fn leave_a_draft() -> icedwright::Result<common::Services> {
    let mut ui = common::harness()?;
    common::open_garden_plan(&mut ui)?;
    ui.get_by_role(role::TextBox)
        .name("Title")
        .fill("Vegetable plan")?;
    ui.main_window()?.request_close()?;
    ui.expect_messages()
        .to_match(message!(Message::DraftWritten(Ok(()))))?;
    assert!(ui.has_exited());
    Ok(ui.into_services())
}

// milestone: Core
#[test]
fn the_draft_written_on_close_is_restored_before_the_first_frame() -> icedwright::Result {
    let services = leave_a_draft()?;
    let mut ui = common::reboot(services)?;
    let restored = ui
        .messages()
        .iter()
        .find(|record| matches!(record.message, Message::DraftLoaded(Some(_))))
        .map(|record| format!("{:?}", record.at));
    assert_eq!(restored.as_deref(), Some("@+0.000s"));
    expect(ui.get_by_role(role::TextBox).name("Title")).to_have_value("Vegetable plan")?;
    expect(ui.get_by_test_id(Ids::Status)).to_have_text("Unsaved changes")?;
    Ok(())
}

// milestone: Core
#[test]
fn the_draft_and_the_list_arrive_in_the_same_order_in_twenty_harnesses() -> icedwright::Result {
    let mut services = leave_a_draft()?;
    let mut logs = Vec::new();
    for _ in 0..20 {
        let ui = common::reboot(services)?;
        let log: Vec<String> = ui
            .messages()
            .iter()
            .map(|record| format!("{:?} {}", record.at, record.debug))
            .collect();
        logs.push(log);
        services = ui.into_services();
    }
    assert!(logs.windows(2).all(|pair| pair[0] == pair[1]), "{logs:#?}");
    assert!(logs[0].iter().any(|line| line.contains("DraftLoaded(Some")));
    assert!(logs[0].iter().any(|line| line.contains("ListLoaded(Ok")));
    Ok(())
}

// milestone: Core
#[test]
fn a_focused_editor_gives_the_same_log_in_twenty_harnesses() -> icedwright::Result {
    let mut logs = Vec::new();
    for _ in 0..20 {
        let mut ui = common::harness()?;
        common::open_garden_plan(&mut ui)?;
        // Typing adds the status line above the editor, which resets the editor's widget
        // state, so the editor is focused once that line is there.
        ui.get_by_role(role::TextBox).name("Title").fill("Seeds")?;
        ui.get_by_role(role::TextBox).name("Body").focus()?;
        ui.keyboard().type_text("!")?;
        ui.advance(VirtualDuration::from_secs(3))?;
        expect(ui.get_by_role(role::TextBox).name("Body")).to_be_focused()?;
        let log: Vec<String> = ui
            .messages()
            .iter()
            .map(|record| format!("{:?} {} {}", record.at, record.frame, record.debug))
            .collect();
        logs.push(log);
    }
    assert!(logs.windows(2).all(|pair| pair[0] == pair[1]), "{logs:#?}");
    Ok(())
}

fn sized(
    width: f32,
) -> icedwright::Result<common::App<impl TestProgram<State = notes::Notes, Message = Message>>> {
    let services = common::Services::new(&format!("{}-{width}", common::test_name()))?;
    let builder = Harness::builder(services.program()).size((width, 640.0));
    services.boot(builder)
}

/// The main window's whole tree as the semantics crate writes it.
fn window_yaml<P: TestProgram>(ui: &mut Harness<P>) -> icedwright::Result<String> {
    let tree = ui.tree()?;
    let options = YamlOptions::default();
    Ok(tree
        .roots()
        .iter()
        .map(|root| icedwright_semantics::yaml::write(&tree, *root, &options))
        .collect())
}

// milestone: Core
#[test]
fn below_600_px_the_sidebar_folds_away() -> icedwright::Result {
    let mut wide = sized(960.0)?;
    expect(wide.get_by_test_id(Ids::Sidebar)).to_be_visible()?;
    insta::assert_snapshot!("desktop", window_yaml(&mut wide)?);

    let mut narrow = sized(480.0)?;
    expect(narrow.get_by_test_id(Ids::Sidebar)).to_be_hidden()?;
    insta::assert_snapshot!("phone", window_yaml(&mut narrow)?);
    narrow
        .get_by_role(role::Button)
        .name("Show notes")
        .click()?;
    expect(narrow.get_by_test_id(Ids::Sidebar)).to_be_visible()?;
    Ok(())
}
