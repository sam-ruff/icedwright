//! Expectations that are not about widgets: messages, tasks, the clipboard, windows and the
//! app's state. They retry through the same loop as widget expectations.

use std::collections::BTreeSet;
use std::fmt::{self, Debug};
use std::marker::PhantomData;
use std::panic::Location;

use iced_core::{theme, window};
use icedwright_check::assertion::{Evaluation, Outcome};
use icedwright_check::expectations::{self, Pattern, TaskView, WindowView};
use icedwright_check::retry_with;
use icedwright_locator::TextMatch;
use icedwright_probe::TaskName;
use icedwright_trace::StepKind;
use icedwright_types::VirtualDuration;

use super::{Settings, report, settle_soft};
use crate::effects::{Spawn, TaskState};
use crate::error::Result;
use crate::harness::{Harness, TestProgram};

/// A point in the message log, from [`Harness::mark`], after which `since` looks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Mark {
    messages: usize,
}

/// A typed message pattern, built by [`message!`](crate::message).
#[must_use = "a message pattern does nothing until a matcher uses it"]
pub struct MessagePattern<M> {
    matches: Box<dyn Fn(&M) -> bool>,
    text: &'static str,
}

impl<M> MessagePattern<M> {
    /// A pattern from a predicate and the source text it prints as.
    pub fn new(matches: impl Fn(&M) -> bool + 'static, text: &'static str) -> Self {
        Self {
            matches: Box::new(matches),
            text,
        }
    }
}

impl<M> Pattern<M> for MessagePattern<M> {
    fn matches(&self, message: &M) -> bool {
        (self.matches)(message)
    }

    fn text(&self) -> &str {
        self.text
    }
}

impl<M> Debug for MessagePattern<M> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "message!({})", self.text)
    }
}

/// A [`MessagePattern`] from a pattern, with an optional guard that may capture locals:
/// `message!(Message::Opened(_))`, `message!(Message::Opened(id) if *id == wanted)`.
#[macro_export]
macro_rules! message {
    ($($pattern:pat_param)|+ $(if $guard:expr)? $(,)?) => {
        $crate::MessagePattern::new(
            move |message| ::core::matches!(message, $($pattern)|+ $(if $guard)?),
            ::core::stringify!($($pattern)|+ $(if $guard)?),
        )
    };
}

impl<P: TestProgram> Harness<P> {
    /// A point in the message log, for `expect_messages().since(mark)`.
    #[must_use]
    pub fn mark(&self) -> Mark {
        Mark {
            messages: self.messages.len(),
        }
    }

    /// Expectations about the messages `update` received.
    pub fn expect_messages(&mut self) -> MessagesExpect<'_, P> {
        MessagesExpect {
            harness: self,
            settings: Settings::default(),
            since: 0,
        }
    }

    /// Expectations about the fake clipboard.
    pub fn expect_clipboard(&mut self) -> ClipboardExpect<'_, P> {
        ClipboardExpect {
            harness: self,
            settings: Settings::default(),
        }
    }

    /// Expectations about the app's tasks.
    pub fn expect_tasks(&mut self) -> TasksExpect<'_, P> {
        TasksExpect {
            harness: self,
            settings: Settings::default(),
        }
    }

    /// Expectations about open windows; one window's are about the focused window unless
    /// `.window(id)` names another.
    pub fn expect_windows(&mut self) -> WindowsExpect<'_, P> {
        WindowsExpect {
            harness: self,
            settings: Settings::default(),
            window: None,
        }
    }

    /// Expectations about the app's state, read through a projection that keeps the received
    /// value printable: `ui.expect_state(|app| app.items.len()).to_equal(2)`.
    pub fn expect_state<T, F>(&mut self, project: F) -> StateExpect<'_, P, T, F>
    where
        T: Debug,
        F: for<'a> Fn(&'a P::State) -> T,
    {
        StateExpect {
            harness: self,
            settings: Settings::default(),
            project,
            value: PhantomData,
        }
    }
}

/// Runs one non-widget expectation through the retry loop, as a traced step.
#[track_caller]
fn run<P: TestProgram>(
    harness: &mut Harness<P>,
    settings: &Settings,
    subject: &str,
    matcher: &str,
    outcome: &mut dyn FnMut(&mut Harness<P>) -> Outcome,
) -> Result {
    let location = Location::caller();
    let negated = if settings.negated { "not()." } else { "" };
    let kind = StepKind::Action {
        action: format!("{subject}.{negated}{matcher}()"),
        locator: None,
        resolved: None,
        point: None,
        input: None,
    };
    let result = harness.step(
        || kind,
        |h| {
            let policy = settings.policy(h.default_timeout());
            let passed = retry_with(h, matcher, &policy, &mut |h: &mut Harness<P>| {
                Ok(Evaluation::from(outcome(h)))
            });
            let Err(error) = passed else {
                return Ok(());
            };
            let context = report::Context {
                subject: subject.to_owned(),
                location,
                message: settings.message.as_deref(),
                tree: None,
                window: None,
                soft: settings.soft,
            };
            Err(report::fail(h, error, &context))
        },
    );
    settle_soft(harness, settings.soft, result)
}

/// `.not()`, through [`std::ops::Not`] as on `Expect`.
macro_rules! negate {
    ($($ty:ty),+ $(,)?) => {
        $(
            impl<P: TestProgram> std::ops::Not for $ty {
                type Output = Self;

                fn not(mut self) -> Self {
                    self.settings.negated = !self.settings.negated;
                    self
                }
            }
        )+
    };
}

negate!(
    MessagesExpect<'_, P>,
    TasksExpect<'_, P>,
    ClipboardExpect<'_, P>,
    WindowsExpect<'_, P>
);

impl<P: TestProgram, T, F> std::ops::Not for StateExpect<'_, P, T, F> {
    type Output = Self;

    fn not(mut self) -> Self {
        self.settings.negated = !self.settings.negated;
        self
    }
}

macro_rules! shared_options {
    () => {
        /// How long to retry, in virtual time.
        pub fn timeout(mut self, timeout: impl Into<VirtualDuration>) -> Self {
            self.settings.timeout = Some(timeout.into());
            self
        }

        /// Shown above the failure.
        pub fn message(mut self, context: impl Into<String>) -> Self {
            self.settings.message = Some(context.into());
            self
        }

        /// Once it holds, it must keep holding for this long.
        pub fn during(mut self, window: impl Into<VirtualDuration>) -> Self {
            self.settings.during = Some(window.into());
            self
        }
    };
}

/// Expectations about the message log.
#[must_use = "an expectation does nothing until a matcher is called and its result is used"]
pub struct MessagesExpect<'h, P: TestProgram> {
    harness: &'h mut Harness<P>,
    settings: Settings,
    since: usize,
}

impl<P: TestProgram> Debug for MessagesExpect<'_, P> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MessagesExpect")
            .field("settings", &self.settings)
            .field("since", &self.since)
            .finish_non_exhaustive()
    }
}

impl<'h, P: TestProgram> MessagesExpect<'h, P> {
    shared_options!();

    /// Only messages after `mark`.
    pub fn since(mut self, mark: Mark) -> Self {
        self.since = mark.messages;
        self
    }

    /// The same matchers, recording a failure instead of returning it.
    pub fn soft(mut self) -> SoftMessages<'h, P> {
        self.settings.soft = true;
        SoftMessages(self)
    }

    #[track_caller]
    fn check(self, matcher: &str, judge: &dyn Fn(&[&P::Message]) -> Outcome) -> Result {
        let since = self.since;
        run(
            self.harness,
            &self.settings,
            "ui.expect_messages()",
            matcher,
            &mut |h: &mut Harness<P>| {
                let log: Vec<&P::Message> = h
                    .messages
                    .get(since..)
                    .unwrap_or_default()
                    .iter()
                    .map(|record| &record.message)
                    .collect();
                judge(&log)
            },
        )
    }

    /// A message equal to this one arrived.
    #[track_caller]
    pub fn to_contain(self, message: P::Message) -> Result
    where
        P::Message: PartialEq,
    {
        self.check("to_contain", &|log| {
            expectations::contains(log.iter().copied(), &message)
        })
    }

    /// A message matching the pattern arrived.
    #[track_caller]
    pub fn to_match(self, pattern: MessagePattern<P::Message>) -> Result {
        self.check("to_match", &|log| {
            expectations::matching(log.iter().copied(), &pattern)
        })
    }

    /// Exactly `count` messages match the pattern.
    #[track_caller]
    pub fn to_match_count(self, pattern: MessagePattern<P::Message>, count: usize) -> Result {
        self.check("to_match_count", &|log| {
            expectations::match_count(log.iter().copied(), &pattern, count)
        })
    }

    /// Messages matching each pattern arrived in this order.
    #[track_caller]
    pub fn to_match_in_order(
        self,
        patterns: impl IntoIterator<Item = MessagePattern<P::Message>>,
    ) -> Result {
        let patterns: Vec<MessagePattern<P::Message>> = patterns.into_iter().collect();
        self.check("to_match_in_order", &|log| {
            let refs: Vec<&dyn Pattern<P::Message>> = patterns
                .iter()
                .map(|p| p as &dyn Pattern<P::Message>)
                .collect();
            expectations::in_order(log.iter().copied(), &refs)
        })
    }

    /// No message arrived.
    #[track_caller]
    pub fn to_be_empty(self) -> Result {
        self.check("to_be_empty", &|log| {
            expectations::no_messages(log.iter().copied())
        })
    }
}

/// [`MessagesExpect`] recording failures on the harness.
#[must_use = "a soft expectation does nothing until a matcher is called"]
pub struct SoftMessages<'h, P: TestProgram>(MessagesExpect<'h, P>);

impl<P: TestProgram> Debug for SoftMessages<'_, P> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("SoftMessages").field(&self.0).finish()
    }
}

impl<P: TestProgram> SoftMessages<'_, P> {
    /// [`MessagesExpect::to_contain`], recorded.
    #[track_caller]
    pub fn to_contain(self, message: P::Message) -> Result
    where
        P::Message: PartialEq,
    {
        self.0.to_contain(message)
    }

    /// [`MessagesExpect::to_match`], recorded.
    #[track_caller]
    pub fn to_match(self, pattern: MessagePattern<P::Message>) -> Result {
        self.0.to_match(pattern)
    }

    /// [`MessagesExpect::to_match_count`], recorded.
    #[track_caller]
    pub fn to_match_count(self, pattern: MessagePattern<P::Message>, count: usize) -> Result {
        self.0.to_match_count(pattern, count)
    }

    /// [`MessagesExpect::to_match_in_order`], recorded.
    #[track_caller]
    pub fn to_match_in_order(
        self,
        patterns: impl IntoIterator<Item = MessagePattern<P::Message>>,
    ) -> Result {
        self.0.to_match_in_order(patterns)
    }

    /// [`MessagesExpect::to_be_empty`], recorded.
    #[track_caller]
    pub fn to_be_empty(self) -> Result {
        self.0.to_be_empty()
    }
}

/// Expectations about the app's tasks. Held tasks count as idle, since only the test can
/// release them.
#[must_use = "an expectation does nothing until a matcher is called and its result is used"]
pub struct TasksExpect<'h, P: TestProgram> {
    harness: &'h mut Harness<P>,
    settings: Settings,
}

impl<P: TestProgram> Debug for TasksExpect<'_, P> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TasksExpect")
            .field("settings", &self.settings)
            .finish_non_exhaustive()
    }
}

/// The tasks in flight as task expectations see them: named tasks by name, unnamed ones that
/// do not just carry a named task, and no subscriptions.
fn in_flight<P: TestProgram>(h: &Harness<P>) -> Vec<(String, bool)> {
    let infos = h.task_infos();
    let live = |state: TaskState| matches!(state, TaskState::Pending | TaskState::Held);
    let carriers: BTreeSet<_> = infos
        .iter()
        .filter(|info| info.name().is_some() && live(info.state()))
        .filter_map(crate::effects::TaskInfo::parent)
        .collect();
    infos
        .iter()
        .filter(|info| live(info.state()))
        .filter(|info| *info.spawn() != Spawn::Subscription)
        .filter(|info| info.name().is_some() || !carriers.contains(&info.id()))
        .map(|info| {
            let name = info
                .name()
                .map_or_else(|| format!("unnamed task {}", info.id()), str::to_owned);
            (name, info.state() == TaskState::Held)
        })
        .collect()
}

impl<P: TestProgram> TasksExpect<'_, P> {
    shared_options!();

    #[track_caller]
    fn check(self, matcher: &str, judge: &dyn Fn(&[TaskView<'_>]) -> Outcome) -> Result {
        run(
            self.harness,
            &self.settings,
            "ui.expect_tasks()",
            matcher,
            &mut |h: &mut Harness<P>| {
                let tasks = in_flight(h);
                let views: Vec<TaskView<'_>> = tasks
                    .iter()
                    .map(|(name, held)| TaskView { name, held: *held })
                    .collect();
                judge(&views)
            },
        )
    }

    /// No task is running; held tasks count as idle.
    #[track_caller]
    pub fn to_be_idle(self) -> Result {
        self.check("to_be_idle", &expectations::tasks_idle)
    }

    /// A task with this name is in flight, held or not.
    #[track_caller]
    pub fn to_have_pending<T: TaskName>(self) -> Result {
        self.check("to_have_pending", &|tasks| {
            expectations::task_pending(tasks, T::NAME)
        })
    }

    /// A task with this name is held.
    #[track_caller]
    pub fn to_have_held<T: TaskName>(self) -> Result {
        self.check("to_have_held", &|tasks| {
            expectations::task_held(tasks, T::NAME)
        })
    }

    /// This many tasks are in flight.
    #[track_caller]
    pub fn to_have_pending_count(self, count: usize) -> Result {
        self.check("to_have_pending_count", &|tasks| {
            expectations::task_count(tasks, count)
        })
    }
}

/// Expectations about the fake clipboard.
#[must_use = "an expectation does nothing until a matcher is called and its result is used"]
pub struct ClipboardExpect<'h, P: TestProgram> {
    harness: &'h mut Harness<P>,
    settings: Settings,
}

impl<P: TestProgram> Debug for ClipboardExpect<'_, P> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ClipboardExpect")
            .field("settings", &self.settings)
            .finish_non_exhaustive()
    }
}

impl<P: TestProgram> ClipboardExpect<'_, P> {
    shared_options!();

    #[track_caller]
    fn check(self, matcher: &str, judge: &dyn Fn(&crate::FakeClipboard) -> Outcome) -> Result {
        run(
            self.harness,
            &self.settings,
            "ui.expect_clipboard()",
            matcher,
            &mut |h: &mut Harness<P>| judge(&h.clipboard),
        )
    }

    /// The standard clipboard holds matching text.
    #[track_caller]
    pub fn to_have_text(self, text: impl Into<TextMatch>) -> Result {
        let text = text.into();
        self.check("to_have_text", &|clipboard| {
            expectations::clipboard_text(clipboard.text(), &text)
        })
    }

    /// The primary selection holds matching text.
    #[track_caller]
    pub fn to_have_primary_text(self, text: impl Into<TextMatch>) -> Result {
        let text = text.into();
        self.check("to_have_primary_text", &|clipboard| {
            expectations::clipboard_text(clipboard.primary(), &text)
        })
    }

    /// The standard clipboard is empty.
    #[track_caller]
    pub fn to_be_empty(self) -> Result {
        self.check("to_be_empty", &|clipboard| {
            expectations::clipboard_empty(clipboard.text())
        })
    }
}

/// Expectations about open windows.
#[must_use = "an expectation does nothing until a matcher is called and its result is used"]
pub struct WindowsExpect<'h, P: TestProgram> {
    harness: &'h mut Harness<P>,
    settings: Settings,
    window: Option<window::Id>,
}

impl<P: TestProgram> Debug for WindowsExpect<'_, P> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WindowsExpect")
            .field("settings", &self.settings)
            .field("window", &self.window)
            .finish_non_exhaustive()
    }
}

impl<P: TestProgram> WindowsExpect<'_, P> {
    shared_options!();

    /// The window one-window matchers look at, instead of the focused one.
    pub fn window(mut self, id: window::Id) -> Self {
        self.window = Some(id);
        self
    }

    #[track_caller]
    fn check(
        self,
        matcher: &str,
        judge: &dyn Fn(usize, Option<&WindowView<'_, theme::Mode>>) -> Outcome,
    ) -> Result {
        let chosen = self.window;
        run(
            self.harness,
            &self.settings,
            "ui.expect_windows()",
            matcher,
            &mut |h: &mut Harness<P>| {
                let id = chosen.or_else(|| h.focused());
                let info = id.and_then(|id| h.window_info(id).ok());
                let view = info.map(|info| WindowView {
                    title: &info.title,
                    theme_mode: info.theme_mode,
                });
                judge(h.windows().len(), view.as_ref())
            },
        )
    }

    /// This many windows are open.
    #[track_caller]
    pub fn to_have_count(self, count: usize) -> Result {
        self.check("to_have_count", &|open, _| {
            expectations::window_count(open, count)
        })
    }

    /// The window's title matches.
    #[track_caller]
    pub fn to_have_title(self, title: impl Into<TextMatch>) -> Result {
        let title = title.into();
        self.check("to_have_title", &|_, window| {
            expectations::window_title(window, &title)
        })
    }

    /// The window's theme resolves to this mode.
    #[track_caller]
    pub fn to_have_theme_mode(self, mode: theme::Mode) -> Result {
        self.check("to_have_theme_mode", &|_, window| {
            expectations::window_theme(window, &mode)
        })
    }
}

/// Expectations about the app's state through a projection.
#[must_use = "an expectation does nothing until a matcher is called and its result is used"]
pub struct StateExpect<'h, P: TestProgram, T, F> {
    harness: &'h mut Harness<P>,
    settings: Settings,
    project: F,
    value: PhantomData<fn() -> T>,
}

impl<P: TestProgram, T, F> Debug for StateExpect<'_, P, T, F> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("StateExpect")
            .field("settings", &self.settings)
            .finish_non_exhaustive()
    }
}

impl<P: TestProgram, T: Debug, F: for<'a> Fn(&'a P::State) -> T> StateExpect<'_, P, T, F> {
    shared_options!();

    /// The projected value equals `expected`.
    #[track_caller]
    pub fn to_equal(self, expected: T) -> Result
    where
        T: PartialEq,
    {
        let project = &self.project;
        run(
            self.harness,
            &self.settings,
            "ui.expect_state(..)",
            "to_equal",
            &mut |h: &mut Harness<P>| expectations::state_equal(&project(&h.state), &expected),
        )
    }

    /// The projected value satisfies `check`.
    #[track_caller]
    pub fn to_satisfy<G>(self, check: G) -> Result
    where
        G: for<'a> Fn(&'a T) -> bool,
    {
        let project = &self.project;
        run(
            self.harness,
            &self.settings,
            "ui.expect_state(..)",
            "to_satisfy",
            &mut |h: &mut Harness<P>| {
                let value = project(&h.state);
                let holds = check(&value);
                expectations::state_satisfies(&value, holds)
            },
        )
    }
}
