//! `RemoteHandle`, a locator bound to a connection as the harness's `Handle` is bound to a
//! harness, and the keyboard and task helpers.

use std::fmt;
use std::marker::PhantomData;

use iced_core::mouse::Button;
use icedwright_check::ActionReport;
use icedwright_check::input::Gesture;
use icedwright_locator::{IntoLocator, Locator, RoleKind, Scope, TextMatch};
use icedwright_probe::{Fallible, TaskName};
use icedwright_protocol::{TaskOutput, WireRuleId, WireTaskId};
use icedwright_types::input::Chord;
use icedwright_types::role::{Checkable, Editable, Expandable, RangeValue, Selectable};
use icedwright_types::{Frame, ModifierSet};
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::app::RemoteApp;
use crate::error::Result;
use crate::session::{RemoteAction, Target};

/// A `Locator` bound to a running app. Actions take `&mut self`, so one handle can act twice;
/// scoping comes from the shared [`Scope`] trait.
#[must_use = "a handle does nothing until it is acted on or passed to expect"]
pub struct RemoteHandle<'c, R: RoleKind = icedwright_locator::AnyRole> {
    pub(crate) app: &'c mut RemoteApp,
    pub(crate) locator: Locator<R>,
}

impl<R: RoleKind> fmt::Debug for RemoteHandle<'_, R> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RemoteHandle")
            .field("locator", &self.locator.to_string())
            .finish_non_exhaustive()
    }
}

impl<'c, R: RoleKind> Scope for RemoteHandle<'c, R> {
    type Role = R;
    type With<R2: RoleKind> = RemoteHandle<'c, R2>;

    fn map_locator<R2: RoleKind>(
        self,
        f: impl FnOnce(Locator<R>) -> Locator<R2>,
    ) -> RemoteHandle<'c, R2> {
        RemoteHandle {
            app: self.app,
            locator: f(self.locator),
        }
    }

    fn as_locator(&self) -> &Locator<R> {
        &self.locator
    }
}

impl<'c, R: RoleKind> RemoteHandle<'c, R> {
    pub(crate) fn new(app: &'c mut RemoteApp, locator: Locator<R>) -> Self {
        Self { app, locator }
    }

    /// The locator underneath.
    #[must_use = "reading the locator has no effect on its own"]
    pub fn locator(&self) -> &Locator<R> {
        &self.locator
    }

    fn act(&mut self, action: RemoteAction) -> Result<ActionReport> {
        let target = Target::Locator(self.locator.clone().any_role());
        self.app.act(target, &action)
    }

    /// The number of nodes it matches in a fresh tree.
    pub fn count(&mut self) -> Result<usize> {
        let tree = self.app.tree()?;
        Ok(self.locator.count(tree))
    }

    /// Clicks it once it is visible, still, enabled and not covered.
    pub fn click(&mut self) -> Result<ActionReport> {
        self.act(RemoteAction::click())
    }

    /// Clicks it with the right button.
    pub fn right_click(&mut self) -> Result<ActionReport> {
        self.act(RemoteAction::Click {
            button: Button::Right,
            modifiers: ModifierSet::NONE,
        })
    }

    /// Clicks it with modifiers held.
    pub fn click_with(&mut self, modifiers: ModifierSet) -> Result<ActionReport> {
        self.act(RemoteAction::Click {
            button: Button::Left,
            modifiers,
        })
    }

    /// Moves the pointer over it.
    pub fn hover(&mut self) -> Result<ActionReport> {
        self.act(RemoteAction::Hover)
    }

    /// Focuses a text box by clicking it. Other roles are refused, since a click would
    /// activate them.
    pub fn focus(&mut self) -> Result<ActionReport> {
        self.act(RemoteAction::Focus)
    }

    /// Drags it onto `target`.
    pub fn drag_to<A: RoleKind>(&mut self, target: impl IntoLocator<A>) -> Result<ActionReport> {
        let onto = target.into_locator().any_role();
        self.act(RemoteAction::DragTo(onto))
    }

    /// Its part of the window's pixels.
    pub fn render(&mut self) -> Result<Frame> {
        let target = Target::Locator(self.locator.clone().any_role());
        self.app.render_target(Some(target))
    }

    /// Replaces its text with `text`.
    pub fn fill(&mut self, text: &str) -> Result<ActionReport>
    where
        R: Editable,
    {
        self.act(RemoteAction::Fill(text.to_owned()))
    }

    /// Empties it.
    pub fn clear(&mut self) -> Result<ActionReport>
    where
        R: Editable,
    {
        self.act(RemoteAction::Fill(String::new()))
    }

    /// Checks it, unless it already is.
    pub fn check(&mut self) -> Result<ActionReport>
    where
        R: Checkable,
    {
        self.act(RemoteAction::Check(true))
    }

    /// Unchecks it, unless it already is.
    pub fn uncheck(&mut self) -> Result<ActionReport>
    where
        R: Checkable,
    {
        self.act(RemoteAction::Check(false))
    }

    /// Opens it and picks the option with this name.
    pub fn select_option(&mut self, option: impl Into<TextMatch>) -> Result<ActionReport>
    where
        R: Selectable,
    {
        self.act(RemoteAction::SelectOption(option.into()))
    }

    /// Expands it, unless it already is.
    pub fn expand(&mut self) -> Result<ActionReport>
    where
        R: Expandable,
    {
        self.act(RemoteAction::Expand(true))
    }

    /// Collapses it, unless it already is.
    pub fn collapse(&mut self) -> Result<ActionReport>
    where
        R: Expandable,
    {
        self.act(RemoteAction::Expand(false))
    }

    /// Clicks its track at the point `value` maps to evenly along the range it reports, then
    /// walks a focusable slider the rest of the way with the arrow keys, so it lands on the
    /// value however its steps are placed.
    pub fn set_value(&mut self, value: f64) -> Result<ActionReport>
    where
        R: RangeValue,
    {
        self.act(RemoteAction::SetValue(value))
    }
}

/// Key presses and typing in the app's first window.
#[must_use = "the keyboard does nothing until a key is pressed"]
pub struct RemoteKeyboard<'c> {
    app: &'c mut RemoteApp,
}

impl fmt::Debug for RemoteKeyboard<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("RemoteKeyboard")
    }
}

impl<'c> RemoteKeyboard<'c> {
    pub(crate) fn new(app: &'c mut RemoteApp) -> Self {
        Self { app }
    }

    /// Presses and releases a chord, such as `chord!(Ctrl + S)`.
    pub fn press(&mut self, chord: Chord) -> Result<ActionReport> {
        self.app.keys(Gesture::Chord(chord))
    }

    /// Types text key by key through the keyboard layout.
    pub fn type_text(&mut self, text: &str) -> Result<ActionReport> {
        self.app.keys(Gesture::Type(text.to_owned()))
    }
}

/// A rule a client installed, to remove later.
#[must_use = "keep the rule to remove it"]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RuleId(pub(crate) WireRuleId);

/// A running task named `N`, so an id for one name cannot be passed where another is wanted.
#[must_use = "a task id is how the task is released or resolved"]
pub struct TaskId<N> {
    id: WireTaskId,
    name: PhantomData<fn() -> N>,
}

impl<N> Clone for TaskId<N> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<N> Copy for TaskId<N> {}

impl<N> PartialEq for TaskId<N> {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl<N> Eq for TaskId<N> {}

impl<N: TaskName> fmt::Debug for TaskId<N> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "TaskId<{}>({})", N::NAME, self.id.0)
    }
}

impl<N> TaskId<N> {
    /// The id on the wire.
    #[must_use]
    pub fn wire(&self) -> WireTaskId {
        self.id
    }
}

/// The app's named tasks, with effects.md's shapes and typed by task name.
#[must_use = "the task helpers do nothing until a method is called"]
pub struct RemoteTasks<'c> {
    app: &'c mut RemoteApp,
}

impl fmt::Debug for RemoteTasks<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("RemoteTasks")
    }
}

impl<'c> RemoteTasks<'c> {
    pub(crate) fn new(app: &'c mut RemoteApp) -> Self {
        Self { app }
    }

    /// Holds every task named `N` that starts from now on.
    pub fn hold<N: TaskName>(&mut self) -> Result<RuleId> {
        let (block, session) = self.app.split();
        block.block_on(session.hold(N::NAME)).map(RuleId)
    }

    /// Removes a rule, letting go of the tasks it held.
    pub fn remove(&mut self, rule: RuleId) -> Result {
        let (block, session) = self.app.split();
        block.block_on(session.remove_rule(rule.0))
    }

    /// Waits for the next task named `N`, including one that started before the call and
    /// was not taken yet.
    pub fn next_task<N: TaskName>(&mut self) -> Result<TaskId<N>> {
        let (block, session) = self.app.split();
        let id = block.block_on(session.next_task(N::NAME))?;
        Ok(TaskId {
            id,
            name: PhantomData,
        })
    }

    /// Lets a held task run.
    pub fn release_task<N: TaskName>(&mut self, id: TaskId<N>) -> Result {
        let (block, session) = self.app.split();
        block.block_on(session.release_task(N::NAME, id.id))
    }

    /// Completes a task with `output`, which the app rebuilds as `N::Output`. The app must
    /// register `N` with `Remote::resolvable::<N>()`.
    pub fn resolve_task<N: TaskName>(&mut self, id: TaskId<N>, output: N::Output) -> Result
    where
        N::Output: Serialize + DeserializeOwned,
    {
        let json = serde_json::to_string(&output)?;
        let (block, session) = self.app.split();
        block.block_on(session.resolve_task(N::NAME, id.id, TaskOutput::Value(json)))
    }

    /// Fails a task whose output is a `Result` with `error`.
    pub fn fail_task<N: Fallible>(&mut self, id: TaskId<N>, error: N::Err) -> Result
    where
        N::Err: Serialize + DeserializeOwned,
    {
        let json = serde_json::to_string(&error)?;
        let (block, session) = self.app.split();
        block.block_on(session.resolve_task(N::NAME, id.id, TaskOutput::Error(json)))
    }
}
