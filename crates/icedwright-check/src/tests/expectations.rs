use icedwright_locator::TextMatch;

use crate::expectations::{
    Pattern, TaskView, WindowView, clipboard_empty, clipboard_text, contains, in_order,
    match_count, matching, no_messages, state_equal, state_satisfies, task_count, task_held,
    task_pending, tasks_idle, window_count, window_theme, window_title,
};

#[derive(Debug, Clone, PartialEq)]
enum Message {
    Saving,
    Saved(u32),
    Opened(u32),
}

struct Matches {
    test: fn(&Message) -> bool,
    text: &'static str,
}

impl Pattern<Message> for Matches {
    fn matches(&self, message: &Message) -> bool {
        (self.test)(message)
    }

    fn text(&self) -> &str {
        self.text
    }
}

const SAVED: Matches = Matches {
    test: |m| matches!(m, Message::Saved(_)),
    text: "Message::Saved(_)",
};
const SAVING: Matches = Matches {
    test: |m| matches!(m, Message::Saving),
    text: "Message::Saving",
};

fn log() -> Vec<Message> {
    vec![
        Message::Opened(1),
        Message::Saving,
        Message::Saved(1),
        Message::Saving,
    ]
}

#[test]
fn message_expectations() {
    let log = log();
    assert!(contains(&log, &Message::Saved(1)).pass);
    assert!(!contains(&log, &Message::Saved(2)).pass);
    assert!(matching(&log, &SAVED).pass);
    let missing = matching(&log[..1], &SAVED);
    assert!(!missing.pass);
    assert_eq!(missing.expected, "a message matching Message::Saved(_)");
    assert_eq!(missing.received, "1 messages:\n    Opened(1)");
    assert!(match_count(&log, &SAVING, 2).pass);
    assert!(!match_count(&log, &SAVING, 1).pass);
    assert!(in_order(&log, &[&SAVING, &SAVED]).pass);
    let reversed = in_order(&log[..3], &[&SAVED, &SAVING]);
    assert!(!reversed.pass);
    assert!(reversed.detail.unwrap().contains("Message::Saving"));
    assert!(no_messages(&log[..0]).pass);
    assert!(!no_messages(&log).pass);
}

#[test]
fn a_long_log_prints_its_last_twenty() {
    let long: Vec<Message> = (0..25).map(Message::Opened).collect();
    let outcome = no_messages(&long);
    assert!(outcome.received.starts_with("25 messages, the last 20:"));
    assert!(outcome.received.contains("Opened(24)"));
    assert!(!outcome.received.contains("Opened(4)\n"));
}

#[test]
fn task_expectations() {
    let tasks = [
        TaskView {
            name: "notes::api::SaveNote",
            held: true,
        },
        TaskView {
            name: "notes::api::Load",
            held: false,
        },
    ];
    assert!(!tasks_idle(&tasks).pass);
    assert!(tasks_idle(&tasks[..1]).pass);
    assert!(task_pending(&tasks, "notes::api::Load").pass);
    assert!(task_held(&tasks, "notes::api::SaveNote").pass);
    assert!(!task_held(&tasks, "notes::api::Load").pass);
    assert!(task_count(&tasks, 2).pass);
    assert_eq!(
        tasks_idle(&tasks).received,
        "notes::api::SaveNote (held), notes::api::Load"
    );
}

#[test]
fn clipboard_expectations() {
    assert!(clipboard_text(Some("Dig the beds."), &"Dig the beds.".into()).pass);
    assert!(clipboard_text(Some("Dig the beds."), &TextMatch::contains("beds")).pass);
    assert!(!clipboard_text(None, &"x".into()).pass);
    assert!(clipboard_empty(None).pass);
    assert!(clipboard_empty(Some("")).pass);
    assert!(!clipboard_empty(Some("x")).pass);
}

#[test]
fn window_and_state_expectations() {
    #[derive(Debug, PartialEq)]
    enum Mode {
        Light,
        Dark,
    }
    let window = WindowView {
        title: "Preferences",
        theme_mode: Mode::Dark,
    };
    assert!(window_count(2, 2).pass);
    assert!(!window_count(1, 2).pass);
    assert!(window_title(Some(&window), &"Preferences".into()).pass);
    assert!(!window_title::<Mode>(None, &"Preferences".into()).pass);
    assert!(window_theme(Some(&window), &Mode::Dark).pass);
    assert!(!window_theme(Some(&window), &Mode::Light).pass);
    let equal = state_equal(&1usize, &2usize);
    assert_eq!(
        (equal.expected.as_str(), equal.received.as_str()),
        ("2", "1")
    );
    assert!(state_satisfies(&3, true).pass);
}
