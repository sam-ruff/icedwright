//! This crate's own `expect`, over `icedwright-check`'s pure evaluation and retry policy.

use std::fmt;
use std::time::Duration;

use icedwright_check::{Assertion, ValueMatch};
use icedwright_locator::{RoleKind, TextMatch};
use icedwright_types::Checked;
use icedwright_types::role::{
    Checkable, Editable, Expandable, HasValue, Leveled, Pressable, SelectableItem,
};

use crate::driver::Expectation;
use crate::error::Result;
use crate::handle::RemoteHandle;

/// Starts an assertion on whatever `subject` matches. Matchers retry until they hold or the
/// timeout, 30 seconds by default, passes; they return as soon as they hold.
pub fn expect<R: RoleKind>(subject: RemoteHandle<'_, R>) -> RemoteExpect<'_, R> {
    RemoteExpect {
        subject,
        negated: false,
        timeout: None,
    }
}

/// The matchers, gated by the subject's role as the harness's are.
#[must_use = "an expectation does nothing until a matcher is called"]
pub struct RemoteExpect<'c, R: RoleKind> {
    subject: RemoteHandle<'c, R>,
    negated: bool,
    timeout: Option<Duration>,
}

impl<R: RoleKind> fmt::Debug for RemoteExpect<'_, R> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RemoteExpect")
            .field("subject", &self.subject)
            .field("negated", &self.negated)
            .finish_non_exhaustive()
    }
}

/// `expect(x).not()` (with `std::ops::Not` in scope, as the prelude brings it) or `!expect(x)`
/// reverses the next matcher.
impl<R: RoleKind> std::ops::Not for RemoteExpect<'_, R> {
    type Output = Self;

    fn not(mut self) -> Self {
        self.negated = !self.negated;
        self
    }
}

impl<R: RoleKind> RemoteExpect<'_, R> {
    /// How long to retry.
    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = Some(timeout);
        self
    }

    fn run(self, assertion: Assertion) -> Result {
        let locator = self.subject.locator.clone().any_role();
        let expectation = Expectation {
            locator: &locator,
            assertion: &assertion,
            negated: self.negated,
            timeout: self.timeout,
        };
        self.subject.app.expectation(&expectation)
    }

    /// It is in the tree.
    pub fn to_be_attached(self) -> Result {
        self.run(Assertion::Attached)
    }

    /// It is visible.
    pub fn to_be_visible(self) -> Result {
        self.run(Assertion::Visible)
    }

    /// It is hidden or gone.
    pub fn to_be_hidden(self) -> Result {
        self.run(Assertion::Hidden)
    }

    /// It is enabled.
    pub fn to_be_enabled(self) -> Result {
        self.run(Assertion::Enabled)
    }

    /// It is disabled.
    pub fn to_be_disabled(self) -> Result {
        self.run(Assertion::Disabled)
    }

    /// It has keyboard focus.
    pub fn to_be_focused(self) -> Result {
        self.run(Assertion::Focused)
    }

    /// It is in its window's viewport.
    pub fn to_be_in_viewport(self) -> Result {
        self.run(Assertion::InViewport(None))
    }

    /// Its text is this.
    pub fn to_have_text(self, text: impl Into<TextMatch>) -> Result {
        self.run(Assertion::Text(text.into()))
    }

    /// Its text contains this.
    pub fn to_contain_text(self, text: impl Into<TextMatch>) -> Result {
        self.run(Assertion::ContainText(text.into()))
    }

    /// The locator matches this many nodes.
    pub fn to_have_count(self, count: usize) -> Result {
        self.run(Assertion::Count(count))
    }

    /// Its accessible name is this.
    pub fn to_have_accessible_name(self, name: impl Into<TextMatch>) -> Result {
        self.run(Assertion::AccessibleName(name.into()))
    }

    /// Its description is this.
    pub fn to_have_accessible_description(self, text: impl Into<TextMatch>) -> Result {
        self.run(Assertion::AccessibleDescription(text.into()))
    }

    /// It is checked.
    pub fn to_be_checked(self) -> Result
    where
        R: Checkable,
    {
        self.run(Assertion::Checked(Checked::True))
    }

    /// It is checked, unchecked or mixed, as given.
    pub fn to_be_checked_with(self, state: Checked) -> Result
    where
        R: Checkable,
    {
        self.run(Assertion::Checked(state))
    }

    /// It is expanded.
    pub fn to_be_expanded(self) -> Result
    where
        R: Expandable,
    {
        self.run(Assertion::Expanded)
    }

    /// It is selected.
    pub fn to_be_selected(self) -> Result
    where
        R: SelectableItem,
    {
        self.run(Assertion::Selected)
    }

    /// It is pressed.
    pub fn to_be_pressed(self) -> Result
    where
        R: Pressable,
    {
        self.run(Assertion::Pressed)
    }

    /// Its value is this.
    pub fn to_have_value(self, value: impl Into<ValueMatch>) -> Result
    where
        R: HasValue,
    {
        self.run(Assertion::Value(value.into()))
    }

    /// Its level is this.
    pub fn to_have_level(self, level: u16) -> Result
    where
        R: Leveled,
    {
        self.run(Assertion::Level(level))
    }

    /// It takes text.
    pub fn to_be_editable(self) -> Result
    where
        R: Editable,
    {
        self.run(Assertion::Editable)
    }
}
