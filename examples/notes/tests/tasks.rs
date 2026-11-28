//! Controlling the app's server calls: holds by pattern and the order replies come back in,
//! routes, `deny_unrouted`, `replace`, failures and retries, and an unnamed import task.

mod common;

use icedwright::prelude::*;
use icedwright::snapshot::YamlOptions;
use icedwright::{Error, HarnessError};
use notes::api::{ApiError, ListNotes, Note, OpenNote, SaveNote, Summary};
use notes::draft::Imported;
use notes::fake::Call;
use notes::{Ids, Message};

fn no_such(what: &str) -> Error {
    Error::other(std::io::Error::other(format!("{what} was not found")))
}

fn renamed() -> Note {
    let mut note = Note::new(
        "n1",
        "Garden plan for May",
        "Dig the beds.\n\n[Seed catalogue](https://example.org/seeds)",
    );
    note.updated_at = "Wednesday".to_owned();
    note
}

fn renamed_list() -> Vec<Summary> {
    vec![
        Summary::new("n1", "Garden plan for May"),
        Summary::new("n2", "Reading list"),
    ]
}

fn saves(server: &notes::fake::Handle) -> Vec<Note> {
    server
        .calls()
        .into_iter()
        .filter_map(|call| match call {
            Call::Save(note) => Some(note),
            _ => None,
        })
        .collect()
}

fn page<P: TestProgram>(ui: &mut Harness<P>) -> icedwright::Result<String> {
    ui.get_by_test_id(Ids::Sidebar)
        .semantic_yaml(&YamlOptions::default())
        .and_then(|sidebar| {
            let document = ui
                .get_by_test_id(Ids::Title)
                .semantic_yaml(&YamlOptions::default())?;
            Ok(format!("{sidebar}{document}"))
        })
}

// milestone: Tasks, fakes and iced-cube
#[test]
fn a_refresh_answered_in_either_order_ends_in_the_same_page() -> icedwright::Result {
    let mut finals = Vec::new();
    for open_first in [true, false] {
        let mut ui = common::harness()?;
        common::open_garden_plan(&mut ui)?;
        ui.tasks().rules().hold_matching("notes::api::*");
        ui.get_by_role(role::Button).name("Refresh").click()?;
        ui.expect_tasks().to_have_held::<ListNotes>()?;
        ui.expect_tasks().to_have_held::<OpenNote>()?;

        if open_first {
            ui.tasks().resolve::<OpenNote>(Ok(renamed()))?;
            expect(ui.get_by_role(role::TextBox).name("Title"))
                .to_have_value("Garden plan for May")?;
            expect(ui.get_by_role(role::ListItem).name("Garden plan")).to_be_visible()?;
            ui.tasks().resolve::<ListNotes>(Ok(renamed_list()))?;
        } else {
            ui.tasks().resolve::<ListNotes>(Ok(renamed_list()))?;
            expect(ui.get_by_role(role::ListItem).name("Garden plan for May")).to_be_visible()?;
            expect(ui.get_by_role(role::TextBox).name("Title")).to_have_value("Garden plan")?;
            ui.tasks().resolve::<OpenNote>(Ok(renamed()))?;
        }
        expect(ui.get_by_role(role::ListItem).name("Garden plan for May")).to_be_visible()?;
        finals.push(page(&mut ui)?);
    }
    assert_eq!(finals[0], finals[1]);
    Ok(())
}

// --8<-- [start:next-held]
// milestone: Tasks, fakes and iced-cube
#[test]
fn the_retry_after_a_failed_save_is_a_new_task() -> icedwright::Result {
    let mut ui = common::harness()?;
    ui.tasks().rules().hold::<SaveNote>();
    common::open_garden_plan(&mut ui)?;
    ui.get_by_role(role::TextBox)
        .name("Title")
        .fill("Shopping")?;
    ui.get_by_role(role::Button).name("Save").click()?;
    let first = ui.tasks().next_held::<SaveNote>()?;
    ui.tasks().fail_task(first, ApiError::Offline)?;

    ui.get_by_role(role::Button).name("Retry").click()?;
    let retry = ui.tasks().next_held::<SaveNote>()?;
    assert_ne!(first, retry);
    assert_eq!(ui.tasks().info(first)?.state(), TaskState::Failed);
    assert_eq!(ui.tasks().info(retry)?.state(), TaskState::Held);
    Ok(())
}
// --8<-- [end:next-held]

// --8<-- [start:replace]
// milestone: Tasks, fakes and iced-cube
#[test]
fn a_replaced_save_runs_and_the_reader_shows_its_answer() -> icedwright::Result {
    let mut ui = common::harness()?;
    ui.tasks().rules().hold::<SaveNote>();
    common::open_garden_plan(&mut ui)?;
    ui.get_by_role(role::TextBox)
        .name("Title")
        .fill("Shopping")?;
    ui.get_by_role(role::Button).name("Save").click()?;

    ui.tasks().replace::<SaveNote>(|saved| {
        saved.map(|note| Note {
            body: "Bought the seeds.".to_owned(),
            ..note
        })
    })?;
    assert_eq!(saves(ui.server()).len(), 1);
    expect(
        ui.get_by_test_id(Ids::Reader)
            .get_by_text("Bought the seeds."),
    )
    .to_be_visible()?;
    expect(ui.get_by_test_id(Ids::Status)).to_have_text("Saved")?;
    Ok(())
}
// --8<-- [end:replace]

// --8<-- [start:route]
// milestone: Tasks, fakes and iced-cube
#[test]
fn a_route_answers_the_save_without_reaching_the_server() -> icedwright::Result {
    let mut ui = common::harness()?;
    ui.tasks()
        .rules()
        .route::<SaveNote>(|_| Ok(Note::saved("Shopping")));
    common::open_garden_plan(&mut ui)?;
    ui.get_by_role(role::TextBox)
        .name("Title")
        .fill("Shopping")?;
    ui.get_by_role(role::Button).name("Save").click()?;
    expect(ui.get_by_test_id(Ids::Status)).to_have_text("Saved")?;
    // The fake answers when the call is built, so it logs the save even though the routed
    // task never polls that answer.
    let states: Vec<TaskState> = ui
        .tasks()
        .all()
        .filter(|t| t.is::<SaveNote>())
        .map(|t| t.state())
        .collect();
    assert_eq!(states, [TaskState::Resolved]);
    Ok(())
}
// --8<-- [end:route]

// --8<-- [start:deny-unrouted]
// milestone: Tasks, fakes and iced-cube
#[test]
fn an_unrouted_server_call_fails_the_step_naming_where_it_started() -> icedwright::Result {
    let services = common::Services::new(&common::test_name())?;
    let builder = Harness::builder(services.program()).tasks(|rules| {
        rules.route::<ListNotes>(|_| {
            Ok(vec![
                Summary::new("n1", "Garden plan"),
                Summary::new("n2", "Reading list"),
            ])
        });
        rules.deny_unrouted("notes::api::*");
    });
    let mut ui = services.boot(builder)?;
    let error = ui
        .get_by_role(role::ListItem)
        .name("Garden plan")
        .click()
        .err()
        .ok_or_else(|| no_such("the refusal"))?;
    assert!(
        matches!(error, Error::Harness(HarnessError::Unrouted { .. })),
        "{error:?}"
    );
    let message = error.to_string();
    assert!(message.contains("notes::api::OpenNote"), "{message}");
    assert!(message.contains("examples/notes/src"), "{message}");
    Ok(())
}
// --8<-- [end:deny-unrouted]

// --8<-- [start:replace-with-message]
// milestone: Tasks, fakes and iced-cube
#[test]
fn a_held_import_replaced_with_its_message_opens_the_note() -> icedwright::Result {
    let mut ui = common::harness()?;
    ui.tasks()
        .rules()
        .hold_unnamed(|message| matches!(message, Message::FileDropped(_)));
    let file = ui.data_dir().join("plan.md");
    ui.main_window()?.drop_files([file])?;

    let held = ui
        .tasks()
        .held()
        .find(|task| task.name().is_none())
        .map(|task| task.id())
        .ok_or_else(|| no_such("the held import"))?;
    ui.tasks().replace_with_message(
        held,
        Message::Imported(Ok(Imported {
            id: "import-plan".to_owned(),
            title: "Vegetables".to_owned(),
            body: "Carrots".to_owned(),
        })),
    )?;
    expect(ui.get_by_role(role::TextBox).name("Title")).to_have_value("Vegetables")?;
    expect(ui.get_by_role(role::ListItem).name("Vegetables")).to_be_visible()?;
    assert_eq!(ui.tasks().info(held)?.state(), TaskState::Aborted);
    Ok(())
}
// --8<-- [end:replace-with-message]

// milestone: Tasks, fakes and iced-cube
#[test]
fn the_fake_server_gets_the_edited_text_once() -> icedwright::Result {
    let mut ui = common::harness()?;
    common::open_garden_plan(&mut ui)?;
    ui.get_by_role(role::TextBox)
        .name("Title")
        .fill("Shopping")?;
    expect(ui.get_by_test_id(Ids::Status)).to_have_text("Saved")?;
    let sent: Vec<String> = saves(ui.server()).into_iter().map(|n| n.title).collect();
    assert_eq!(sent, ["Shopping"]);
    assert_eq!(
        ui.server().notes().first().map(|n| n.title.clone()),
        Some("Shopping".to_owned())
    );
    Ok(())
}

// milestone: Tasks, fakes and iced-cube
#[test]
fn a_held_fake_call_released_after_more_typing_leaves_the_note_unsaved() -> icedwright::Result {
    let mut ui = common::harness()?;
    ui.tasks().rules().hold::<SaveNote>();
    common::open_garden_plan(&mut ui)?;
    ui.get_by_role(role::TextBox)
        .name("Title")
        .fill("Shopping")?;
    ui.expect_tasks().to_have_held::<SaveNote>()?;
    ui.get_by_role(role::TextBox)
        .name("Title")
        .fill("Shopping list")?;
    ui.tasks().release::<SaveNote>()?;
    expect(ui.get_by_test_id(Ids::Status)).to_have_text("Unsaved changes")?;
    let sent: Vec<String> = saves(ui.server()).into_iter().map(|n| n.title).collect();
    assert_eq!(sent, ["Shopping"]);
    Ok(())
}
