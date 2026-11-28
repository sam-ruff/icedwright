//! A save held as a named task while the user keeps editing: the reply that arrives after more
//! editing must not mark the note saved, and resolve, fail, replace and release act on the
//! held task in the order the test writes them.

mod common;

use iced::widget::{button, column, text};
use iced::{Element, Task, Theme};
use icedwright::prelude::*;
use icedwright::{HarnessError, Spawn};
use icedwright_probe::semantic;

task_name! {
    pub SaveNote: Result<String, String>;
}

#[derive(Debug, Clone, PartialEq)]
enum Message {
    Type(&'static str),
    Save,
    Saved(Result<String, String>),
}

#[derive(Debug, Default)]
struct Note {
    text: String,
    saved: Option<String>,
    error: Option<String>,
    replies: Vec<Result<String, String>>,
}

impl Note {
    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Type(more) => {
                self.text.push_str(more);
                Task::none()
            }
            Message::Save => {
                let text = self.text.clone();
                let save = SaveNote::task(async move { Ok(text) }).detail(|| "note 1".to_owned());
                Task::perform(save, Message::Saved)
            }
            Message::Saved(reply) => {
                self.replies.push(reply.clone());
                match reply {
                    Ok(text) => {
                        self.saved = Some(text);
                        self.error = None;
                    }
                    Err(error) => self.error = Some(error),
                }
                Task::none()
            }
        }
    }

    fn status(&self) -> &'static str {
        if self.error.is_some() {
            return "Offline";
        }
        match &self.saved {
            Some(saved) if *saved == self.text => "Saved",
            _ => "Unsaved changes",
        }
    }

    fn view(&self) -> Element<'_, Message> {
        column![
            text(self.text.clone()),
            text(self.status()),
            semantic(button(text("Then water")).on_press(Message::Type(" Then water.")))
                .role(role::Button)
                .name("Type"),
        ]
        .into()
    }
}

fn held_harness() -> icedwright::Result<Harness<impl TestProgram<State = Note, Message = Message>>>
{
    let program = iced::application(Note::default, Note::update, Note::view).theme(Theme::Light);
    Harness::builder(program)
        .tasks(|rules| {
            rules.hold::<SaveNote>();
        })
        .build()
}

#[test]
fn a_reply_after_more_typing_leaves_the_note_unsaved() -> icedwright::Result {
    let mut h = held_harness()?;
    h.dispatch(Message::Type("Dig the beds."))?;
    h.dispatch(Message::Save)?;
    assert_eq!(h.tasks().held().filter(|t| t.is::<SaveNote>()).count(), 1);
    common::click(h.get_by_role(role::Button).name("Type"))?;
    h.tasks()
        .resolve::<SaveNote>(Ok("Dig the beds.".to_owned()))?;
    assert_eq!(h.state().status(), "Unsaved changes");
    assert!(common::shows(&mut h, "Unsaved changes")?);
    Ok(())
}

#[test]
fn a_reply_before_more_typing_saves_the_note() -> icedwright::Result {
    let mut h = held_harness()?;
    h.dispatch(Message::Type("Dig the beds."))?;
    h.dispatch(Message::Save)?;
    h.tasks()
        .resolve::<SaveNote>(Ok("Dig the beds.".to_owned()))?;
    assert_eq!(h.state().status(), "Saved");
    common::click(h.get_by_role(role::Button).name("Type"))?;
    assert_eq!(h.state().status(), "Unsaved changes");
    Ok(())
}

#[test]
fn a_held_task_is_listed_with_its_name_detail_and_enclosing_task() -> icedwright::Result {
    let mut h = held_harness()?;
    h.dispatch(Message::Save)?;
    let tasks = h.tasks();
    let named: Vec<_> = tasks.held().collect();
    assert_eq!(named.len(), 1);
    let save = named[0];
    assert!(save.is::<SaveNote>());
    assert_eq!(save.name(), Some(SaveNote::NAME));
    assert_eq!(save.detail(), Some("note 1"));
    assert_eq!(save.state(), TaskState::Held);
    assert!(
        save.location()
            .is_some_and(|l| l.file().ends_with("tasks.rs"))
    );
    let parent = save
        .parent()
        .expect("a named task runs inside the update's task");
    let enclosing = tasks.info(parent)?;
    assert_eq!(
        enclosing.spawn(),
        &Spawn::Update {
            message: "Save".to_owned()
        }
    );
    assert_eq!(tasks.pending().count(), 2);
    Ok(())
}

#[test]
fn fail_answers_with_the_error_type() -> icedwright::Result {
    let mut h = held_harness()?;
    h.dispatch(Message::Save)?;
    h.tasks().fail::<SaveNote>("offline".to_owned())?;
    assert_eq!(h.state().status(), "Offline");
    let states: Vec<TaskState> = h
        .tasks()
        .all()
        .filter(|t| t.is::<SaveNote>())
        .map(|t| t.state())
        .collect();
    assert_eq!(states, vec![TaskState::Failed]);
    Ok(())
}

#[test]
fn replace_runs_the_real_future_and_maps_its_output() -> icedwright::Result {
    let mut h = held_harness()?;
    h.dispatch(Message::Type("real"))?;
    h.dispatch(Message::Save)?;
    h.tasks()
        .replace::<SaveNote>(|output| output.map(|text| format!("{text} and doctored")))?;
    assert_eq!(h.state().saved.as_deref(), Some("real and doctored"));
    Ok(())
}

#[test]
fn release_runs_the_real_future() -> icedwright::Result {
    let mut h = held_harness()?;
    h.dispatch(Message::Type("released"))?;
    h.dispatch(Message::Save)?;
    h.tasks().release::<SaveNote>()?;
    assert_eq!(h.state().saved.as_deref(), Some("released"));
    let states: Vec<TaskState> = h
        .tasks()
        .all()
        .filter(|t| t.is::<SaveNote>())
        .map(|t| t.state())
        .collect();
    assert_eq!(states, vec![TaskState::Finished]);
    Ok(())
}

#[test]
fn two_held_tasks_answered_in_reverse_order_update_in_that_order() -> icedwright::Result {
    let mut h = held_harness()?;
    h.dispatch(Message::Save)?;
    h.dispatch(Message::Save)?;
    let first = h.tasks().next_held::<SaveNote>()?;
    let second = h.tasks().next_held::<SaveNote>()?;
    assert_ne!(first, second);
    h.tasks().resolve_task(second, Ok("second".to_owned()))?;
    assert_eq!(h.state().saved.as_deref(), Some("second"));
    h.tasks().resolve_task(first, Ok("first".to_owned()))?;
    assert_eq!(
        h.state().replies,
        vec![Ok("second".to_owned()), Ok("first".to_owned())]
    );
    Ok(())
}

#[test]
fn acting_on_a_finished_task_is_task_gone() -> icedwright::Result {
    let mut h = held_harness()?;
    h.dispatch(Message::Save)?;
    let id = h.tasks().next_held::<SaveNote>()?;
    h.tasks().resolve_task(id, Ok(String::new()))?;
    let error = h.tasks().resolve_task(id, Ok(String::new())).unwrap_err();
    assert!(
        matches!(
            error,
            icedwright::Error::Harness(HarnessError::TaskGone {
                state: TaskState::Resolved,
                ..
            })
        ),
        "{error:?}"
    );
    Ok(())
}

#[test]
fn no_task_is_no_task_after_the_timeout() -> icedwright::Result {
    let mut h = held_harness()?;
    let before = h.now();
    let error = h.tasks().next_held::<SaveNote>().unwrap_err();
    assert!(
        matches!(
            error,
            icedwright::Error::Harness(HarnessError::NoTask { .. })
        ),
        "{error:?}"
    );
    assert_eq!(h.now(), before + h.default_timeout());
    Ok(())
}

#[test]
fn a_route_answers_without_the_real_future() -> icedwright::Result {
    let program = iced::application(Note::default, Note::update, Note::view).theme(Theme::Light);
    let mut h = Harness::builder(program)
        .tasks(|rules| {
            rules.route::<SaveNote>(|_| Ok("routed".to_owned()));
        })
        .build()?;
    h.dispatch(Message::Save)?;
    assert_eq!(h.state().saved.as_deref(), Some("routed"));
    Ok(())
}

#[test]
fn deny_unrouted_fails_the_step_and_holds_the_task() -> icedwright::Result {
    let program = iced::application(Note::default, Note::update, Note::view).theme(Theme::Light);
    let mut h = Harness::builder(program)
        .tasks(|rules| {
            rules.deny_unrouted("tasks::*");
        })
        .build()?;
    let error = h.dispatch(Message::Save).unwrap_err();
    let message = error.to_string();
    assert!(message.contains("tasks::SaveNote"), "{message}");
    assert!(message.contains("tasks.rs"), "{message}");
    assert_eq!(h.tasks().held().count(), 1);
    Ok(())
}
