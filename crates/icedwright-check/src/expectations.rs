//! The pure parts of the expectations that are not about widgets: messages, tasks, the
//! clipboard, windows and projected state. Each returns an [`Outcome`] that a driver feeds
//! through the same retry loop as a widget assertion.

use std::fmt::{Debug, Write as _};

use icedwright_locator::TextMatch;

use crate::assertion::Outcome;

/// How many messages a failure prints.
pub const SHOWN_MESSAGES: usize = 20;

/// A typed message pattern, such as the one `message!` builds.
pub trait Pattern<M> {
    /// Whether `message` matches.
    fn matches(&self, message: &M) -> bool;
    /// The pattern as written, such as `Message::Opened(_)`.
    fn text(&self) -> &str;
}

/// The last messages of a log, for the "Received" line.
fn recent<M: Debug>(log: &[&M]) -> String {
    if log.is_empty() {
        return "no messages".to_owned();
    }
    let skip = log.len().saturating_sub(SHOWN_MESSAGES);
    let mut out = format!("{} messages", log.len());
    if skip > 0 {
        let _ = write!(out, ", the last {SHOWN_MESSAGES}");
    }
    out.push(':');
    for message in log.iter().skip(skip) {
        let _ = write!(out, "\n    {message:?}");
    }
    out
}

/// `to_contain`: a message equal to `expected` arrived.
#[must_use]
pub fn contains<'a, M: PartialEq + Debug + 'a>(
    log: impl IntoIterator<Item = &'a M>,
    expected: &M,
) -> Outcome {
    let log: Vec<&M> = log.into_iter().collect();
    Outcome::new(
        log.contains(&expected),
        format!("a message equal to {expected:?}"),
        recent(&log),
    )
}

/// `to_match`: a message matching `pattern` arrived.
#[must_use]
pub fn matching<'a, M: Debug + 'a>(
    log: impl IntoIterator<Item = &'a M>,
    pattern: &dyn Pattern<M>,
) -> Outcome {
    let log: Vec<&M> = log.into_iter().collect();
    Outcome::new(
        log.iter().any(|m| pattern.matches(m)),
        format!("a message matching {}", pattern.text()),
        recent(&log),
    )
}

/// `to_match_count`: exactly `count` messages match `pattern`.
#[must_use]
pub fn match_count<'a, M: Debug + 'a>(
    log: impl IntoIterator<Item = &'a M>,
    pattern: &dyn Pattern<M>,
    count: usize,
) -> Outcome {
    let log: Vec<&M> = log.into_iter().collect();
    let found = log.iter().filter(|m| pattern.matches(m)).count();
    Outcome::new(
        found == count,
        format!("{count} messages matching {}", pattern.text()),
        format!("{found} matching; {}", recent(&log)),
    )
}

/// `to_match_in_order`: messages matching each pattern arrived in this order, with anything
/// in between.
#[must_use]
pub fn in_order<'a, M: Debug + 'a>(
    log: impl IntoIterator<Item = &'a M>,
    patterns: &[&dyn Pattern<M>],
) -> Outcome {
    let log: Vec<&M> = log.into_iter().collect();
    let mut rest = log.iter();
    let matched = patterns
        .iter()
        .take_while(|pattern| rest.any(|m| pattern.matches(m)))
        .count();
    let names: Vec<&str> = patterns.iter().map(|p| p.text()).collect();
    let mut outcome = Outcome::new(
        matched == patterns.len(),
        format!("messages matching, in order: {}", names.join(", ")),
        recent(&log),
    );
    if let Some(missing) = patterns.get(matched) {
        outcome = outcome.detail(format!(
            "nothing matching {} came after the earlier patterns",
            missing.text()
        ));
    }
    outcome
}

/// `to_be_empty` on messages.
#[must_use]
pub fn no_messages<'a, M: Debug + 'a>(log: impl IntoIterator<Item = &'a M>) -> Outcome {
    let log: Vec<&M> = log.into_iter().collect();
    Outcome::new(log.is_empty(), "no messages", recent(&log))
}

/// A task in flight, as task expectations see it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TaskView<'a> {
    /// The task's name, from `TaskName::NAME`, or how it was spawned.
    pub name: &'a str,
    /// Whether a rule holds it until the test releases it.
    pub held: bool,
}

fn describe_tasks(tasks: &[TaskView<'_>]) -> String {
    if tasks.is_empty() {
        return "no tasks in flight".to_owned();
    }
    let list: Vec<String> = tasks
        .iter()
        .map(|t| {
            if t.held {
                format!("{} (held)", t.name)
            } else {
                t.name.to_owned()
            }
        })
        .collect();
    list.join(", ")
}

/// `to_be_idle`: no task is running. Held tasks count as idle, since only the test can
/// release them.
#[must_use]
pub fn tasks_idle(tasks: &[TaskView<'_>]) -> Outcome {
    Outcome::new(
        tasks.iter().all(|t| t.held),
        "no running tasks",
        describe_tasks(tasks),
    )
}

/// `to_have_pending`: a task with this name is in flight, held or not.
#[must_use]
pub fn task_pending(tasks: &[TaskView<'_>], name: &str) -> Outcome {
    Outcome::new(
        tasks.iter().any(|t| t.name == name),
        format!("{name} in flight"),
        describe_tasks(tasks),
    )
}

/// `to_have_held`: a task with this name is held.
#[must_use]
pub fn task_held(tasks: &[TaskView<'_>], name: &str) -> Outcome {
    Outcome::new(
        tasks.iter().any(|t| t.name == name && t.held),
        format!("{name} held"),
        describe_tasks(tasks),
    )
}

/// `to_have_pending_count`: this many tasks are in flight.
#[must_use]
pub fn task_count(tasks: &[TaskView<'_>], count: usize) -> Outcome {
    Outcome::new(
        tasks.len() == count,
        format!("{count} tasks in flight"),
        format!("{}: {}", tasks.len(), describe_tasks(tasks)),
    )
}

fn describe_text(text: Option<&str>) -> String {
    text.map_or_else(|| "empty".to_owned(), |t| format!("{t:?}"))
}

/// `to_have_text` and `to_have_primary_text` on the clipboard.
#[must_use]
pub fn clipboard_text(contents: Option<&str>, expected: &TextMatch) -> Outcome {
    Outcome::new(
        contents.is_some_and(|text| expected.matches(text)),
        format!("text {expected}"),
        describe_text(contents),
    )
}

/// `to_be_empty` on the clipboard.
#[must_use]
pub fn clipboard_empty(contents: Option<&str>) -> Outcome {
    Outcome::new(
        contents.is_none_or(str::is_empty),
        "empty",
        describe_text(contents),
    )
}

/// One window, as window expectations see it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowView<'a, Mode> {
    /// Its title.
    pub title: &'a str,
    /// The theme mode it resolves to.
    pub theme_mode: Mode,
}

/// `to_have_count` on windows.
#[must_use]
pub fn window_count(open: usize, count: usize) -> Outcome {
    Outcome::new(
        open == count,
        format!("{count} windows"),
        format!("{open} windows"),
    )
}

/// `to_have_title`.
#[must_use]
pub fn window_title<Mode>(window: Option<&WindowView<'_, Mode>>, expected: &TextMatch) -> Outcome {
    let Some(window) = window else {
        return Outcome::new(false, format!("title {expected}"), "no such window");
    };
    Outcome::new(
        expected.matches(window.title),
        format!("title {expected}"),
        format!("title {:?}", window.title),
    )
}

/// `to_have_theme_mode`.
#[must_use]
pub fn window_theme<Mode: PartialEq + Debug>(
    window: Option<&WindowView<'_, Mode>>,
    expected: &Mode,
) -> Outcome {
    let Some(window) = window else {
        return Outcome::new(false, format!("theme {expected:?}"), "no such window");
    };
    Outcome::new(
        window.theme_mode == *expected,
        format!("theme {expected:?}"),
        format!("theme {:?}", window.theme_mode),
    )
}

/// `expect_state(..).to_equal(..)`, printing the projection with `{:#?}`.
#[must_use]
pub fn state_equal<T: PartialEq + Debug>(actual: &T, expected: &T) -> Outcome {
    Outcome::new(
        actual == expected,
        format!("{expected:#?}"),
        format!("{actual:#?}"),
    )
}

/// `expect_state(..).to_satisfy(..)`, given the predicate's answer.
#[must_use]
pub fn state_satisfies<T: Debug>(actual: &T, holds: bool) -> Outcome {
    Outcome::new(
        holds,
        "a value satisfying the predicate",
        format!("{actual:#?}"),
    )
}
