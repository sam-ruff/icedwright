//! Saving through the held task `notes::api::SaveNote`: what the status line says while the
//! save is out, after it answers, and after it fails.

mod common;

use icedwright::Spawn;
use icedwright::prelude::*;
use notes::api::{ApiError, Note, SaveNote};
use notes::{Ids, Message};

fn ms(ms: u64) -> VirtualDuration {
    VirtualDuration::from_millis(ms)
}

fn held_saves<P: TestProgram>(ui: &mut Harness<P>) -> usize {
    ui.tasks().held().filter(|t| t.is::<SaveNote>()).count()
}

// --8<-- [start:hold-release]
// milestone: Core
#[test]
fn saving_shows_progress_and_then_saved() -> icedwright::Result {
    let mut ui = common::harness()?;
    ui.tasks().rules().hold::<SaveNote>();
    common::open_garden_plan(&mut ui)?;
    ui.get_by_role(role::TextBox)
        .name("Title")
        .fill("Vegetable plan")?;

    let mark = ui.mark();
    ui.expect_tasks().to_have_held::<SaveNote>()?;
    expect(ui.get_by_role(role::Status)).to_have_text("Saving")?;

    ui.tasks().release::<SaveNote>()?;
    expect(ui.get_by_role(role::Status)).to_have_text("Saved")?;
    ui.expect_messages()
        .since(mark)
        .to_match(message!(Message::Saved(Ok(_))))?;
    expect(ui.get_by_text("Saving"))
        .during(VirtualDuration::from_secs(2))
        .to_be_hidden()?;
    Ok(())
}
// --8<-- [end:hold-release]

// milestone: Core
#[test]
fn a_resolved_save_shows_saved() -> icedwright::Result {
    let mut ui = common::harness()?;
    ui.tasks().rules().hold::<SaveNote>();
    common::open_garden_plan(&mut ui)?;
    ui.get_by_role(role::TextBox)
        .name("Title")
        .fill("Shopping")?;
    ui.get_by_role(role::Button).name("Save").click()?;
    expect(ui.get_by_test_id(Ids::Status)).to_have_text("Saving")?;

    let mut saved = Note::new(
        "n1",
        "Shopping",
        "Dig the beds.\n\n[Seed catalogue](https://example.org/seeds)",
    );
    saved.updated_at = "just now".to_owned();
    ui.tasks().resolve::<SaveNote>(Ok(saved))?;
    expect(ui.get_by_test_id(Ids::Status)).to_have_text("Saved")?;
    expect(ui.get_by_test_id(Ids::UpdatedAt)).to_have_text("Updated just now")?;
    Ok(())
}

// --8<-- [start:fail]
// milestone: Core
#[test]
fn an_offline_save_keeps_the_draft_and_retry_saves_again() -> icedwright::Result {
    let mut ui = common::harness()?;
    ui.tasks().rules().hold::<SaveNote>();
    common::open_garden_plan(&mut ui)?;
    ui.get_by_role(role::TextBox)
        .name("Title")
        .fill("Vegetable plan")?;
    ui.get_by_role(role::Button).name("Save").click()?;

    ui.tasks().fail::<SaveNote>(ApiError::Offline)?;
    expect(ui.get_by_role(role::Alert).name("Offline")).to_be_visible()?;
    expect(ui.get_by_role(role::TextBox).name("Title")).to_have_value("Vegetable plan")?;
    expect(ui.get_by_test_id(Ids::Status)).to_have_text("Unsaved changes")?;
    assert_eq!(held_saves(&mut ui), 0);

    ui.get_by_role(role::Button).name("Retry").click()?;
    expect(ui.get_by_role(role::Alert).name("Offline")).to_be_hidden()?;
    ui.expect_tasks().to_have_held::<SaveNote>()?;
    expect(ui.get_by_test_id(Ids::Status)).to_have_text("Saving")?;
    Ok(())
}
// --8<-- [end:fail]

// milestone: Core
#[test]
fn a_reply_after_more_typing_leaves_the_note_unsaved() -> icedwright::Result {
    let mut ui = common::harness()?;
    ui.tasks().rules().hold::<SaveNote>();
    common::open_garden_plan(&mut ui)?;
    ui.get_by_role(role::TextBox)
        .name("Title")
        .fill("Vegetable plan")?;
    ui.advance(ms(500))?;
    assert_eq!(held_saves(&mut ui), 1);

    ui.get_by_role(role::TextBox)
        .name("Title")
        .fill("Vegetable plan for May")?;
    ui.tasks()
        .resolve::<SaveNote>(Ok(Note::saved("Vegetable plan")))?;
    expect(ui.get_by_test_id(Ids::Status)).to_have_text("Unsaved changes")?;
    expect(ui.get_by_role(role::TextBox).name("Title")).to_have_value("Vegetable plan for May")?;
    Ok(())
}

// milestone: Core
#[test]
fn a_reply_before_more_typing_marks_the_note_saved() -> icedwright::Result {
    let mut ui = common::harness()?;
    ui.tasks().rules().hold::<SaveNote>();
    common::open_garden_plan(&mut ui)?;
    ui.get_by_role(role::TextBox)
        .name("Title")
        .fill("Vegetable plan")?;
    ui.advance(ms(500))?;
    ui.tasks().release::<SaveNote>()?;
    expect(ui.get_by_test_id(Ids::Status)).to_have_text("Saved")?;

    ui.get_by_role(role::TextBox)
        .name("Title")
        .fill("Vegetable plan for May")?;
    expect(ui.get_by_test_id(Ids::Status)).to_have_text("Unsaved changes")?;
    Ok(())
}

// --8<-- [start:held-before-boot]
// milestone: Core
#[test]
fn a_save_held_before_boot_is_held_on_its_first_poll() -> icedwright::Result {
    let services = common::Services::new(&common::test_name())?;
    let builder = Harness::builder(services.program()).tasks(|rules| {
        rules.hold::<SaveNote>();
    });
    let mut ui = services.boot(builder)?;
    common::open_garden_plan(&mut ui)?;
    ui.get_by_role(role::TextBox)
        .name("Title")
        .fill("Shopping")?;
    ui.get_by_role(role::Button).name("Save").click()?;

    let tasks = ui.tasks();
    let saves: Vec<_> = tasks.all().filter(|t| t.is::<SaveNote>()).collect();
    assert_eq!(saves.len(), 1);
    assert_eq!(saves[0].state(), TaskState::Held);
    assert_eq!(saves[0].polls(), 1);
    assert_eq!(saves[0].detail(), Some("n1"));
    Ok(())
}
// --8<-- [end:held-before-boot]

// milestone: Core
#[test]
fn pending_lists_the_save_and_the_task_that_started_it() -> icedwright::Result {
    let mut ui = common::harness()?;
    ui.tasks().rules().hold::<SaveNote>();
    common::open_garden_plan(&mut ui)?;
    ui.get_by_role(role::TextBox)
        .name("Title")
        .fill("Shopping")?;
    ui.get_by_role(role::Button).name("Save").click()?;

    let tasks = ui.tasks();
    let pending: Vec<_> = tasks.pending().collect();
    let save = pending
        .iter()
        .find(|t| t.is::<SaveNote>())
        .ok_or_else(|| icedwright::Error::other(std::io::Error::other("no SaveNote pending")))?;
    let parent = save
        .parent()
        .ok_or_else(|| icedwright::Error::other(std::io::Error::other("SaveNote has no parent")))?;
    let enclosing = pending
        .iter()
        .find(|t| t.id() == parent)
        .ok_or_else(|| icedwright::Error::other(std::io::Error::other("parent not pending")))?;
    assert_eq!(enclosing.name(), None);
    assert_eq!(
        enclosing.spawn(),
        &Spawn::Update {
            message: "Save".to_owned()
        }
    );
    Ok(())
}

// milestone: Core
#[test]
fn undo_after_two_edits_restores_the_first_and_stops_at_the_start() -> icedwright::Result {
    let mut ui = common::harness()?;
    common::open_garden_plan(&mut ui)?;
    ui.get_by_role(role::TextBox)
        .name("Title")
        .fill("Vegetable plan")?;
    ui.get_by_role(role::TextBox)
        .name("Body")
        .fill("Sow the carrots.")?;
    ui.expect_state(|app| app.undo_depth()).to_equal(2)?;

    ui.get_by_role(role::Button).name("Undo").click()?;
    expect(ui.get_by_role(role::TextBox).name("Title")).to_have_value("Vegetable plan")?;
    expect(ui.get_by_role(role::TextBox).name("Body"))
        .to_have_value("Dig the beds.\n\n[Seed catalogue](https://example.org/seeds)")?;
    ui.expect_state(|app| app.undo_depth()).to_equal(1)?;

    ui.get_by_role(role::Button).name("Undo").click()?;
    expect(ui.get_by_role(role::TextBox).name("Title")).to_have_value("Garden plan")?;
    ui.get_by_role(role::Button).name("Undo").click()?;
    expect(ui.get_by_role(role::TextBox).name("Title")).to_have_value("Garden plan")?;
    ui.expect_state(|app| app.undo_depth()).to_equal(0)?;
    Ok(())
}
