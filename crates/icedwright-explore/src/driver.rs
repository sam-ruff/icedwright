//! [`Driver`]: what a case runs against. The harness implements it for real runs; unit tests
//! implement it over a hand-built tree and a pure state machine.

use std::any::Any;
use std::fmt;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

use icedwright::{
    Done, Error, Handle, Harness, HarnessError, OptionMatch, SemanticTree, TaskInfo, TestProgram,
};
use icedwright_types::role::{Checkable, Editable, Expandable, RangeValue, Selectable};
use icedwright_types::{Logical, Vector, VirtualDuration};

use crate::action::{Action, Advance, Target};
use crate::capability::{
    CheckableAction, EditableAction, ExpandableAction, RangedAction, SelectableAction,
    with_checkable, with_editable, with_expandable, with_ranged, with_selectable,
};
use crate::space::HeldTask;

/// The built-in invariant a panic breaks.
pub(crate) const NO_PANIC: &str = "the program does not panic";
/// The built-in invariant the hang detector breaks.
pub(crate) const NO_HANG: &str = "the app does not hang";
/// The built-in invariant a timer on real time breaks.
pub(crate) const NO_CLOCK_LEAK: &str = "the app reads no real clock";
/// The built-in invariant any other harness error breaks.
pub(crate) const STEPS_RUN: &str = "every step runs";

/// An invariant that did not hold.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Failure {
    /// The invariant's name.
    pub(crate) invariant: String,
    /// What was wrong.
    pub(crate) message: String,
}

impl Failure {
    pub(crate) fn new(invariant: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            invariant: invariant.into(),
            message: message.into(),
        }
    }

    pub(crate) fn panicked(payload: &(dyn Any + Send)) -> Self {
        Self::new(NO_PANIC, format!("panicked: {}", panic_message(payload)))
    }
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}: {}", self.invariant, self.message)
    }
}

/// Why a step did not complete.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum StepError {
    /// The action was not actionable; the step is recorded and the case goes on.
    Skipped(String),
    /// The app has exited, so the case ends without failing.
    Exited,
    /// An invariant broke.
    Failed(Failure),
}

/// Sorts a harness error into a skip, the end of the case, or a broken built-in invariant.
pub(crate) fn classify(error: Error) -> StepError {
    match error {
        Error::Action(_) | Error::Check(_) | Error::Locator(_) | Error::RoleMismatch(_) => {
            StepError::Skipped(error.to_string())
        }
        Error::Harness(HarnessError::Exited) => StepError::Exited,
        Error::Harness(HarnessError::Hung { .. } | HarnessError::NeverIdle { .. }) => {
            StepError::Failed(Failure::new(NO_HANG, error.to_string()))
        }
        Error::Harness(HarnessError::TaskPanicked { .. }) => {
            StepError::Failed(Failure::new(NO_PANIC, error.to_string()))
        }
        Error::Harness(
            HarnessError::RealTimer { .. } | HarnessError::NonTokioTimeBackend { .. },
        ) => StepError::Failed(Failure::new(NO_CLOCK_LEAK, error.to_string())),
        other => StepError::Failed(Failure::new(STEPS_RUN, other.to_string())),
    }
}

/// The text of a panic payload.
pub(crate) fn panic_message(payload: &(dyn Any + Send)) -> String {
    if let Some(text) = payload.downcast_ref::<&str>() {
        return (*text).to_owned();
    }
    if let Some(text) = payload.downcast_ref::<String>() {
        return text.clone();
    }
    "a panic with a payload that is not text".to_owned()
}

/// Runs `body`, turning a panic into the panic invariant's failure.
pub(crate) fn guard<T>(body: impl FnOnce() -> T) -> Result<T, Failure> {
    catch_unwind(AssertUnwindSafe(body)).map_err(|payload| Failure::panicked(payload.as_ref()))
}

/// What a case runs against.
pub(crate) trait Driver {
    /// The current tree.
    fn tree(&mut self) -> Result<Arc<SemanticTree>, StepError>;
    /// The held tasks exploration may release.
    fn held(&mut self) -> Vec<HeldTask>;
    /// Performs one action.
    fn perform(&mut self, action: &Action) -> Result<(), StepError>;
    /// Checks every invariant against the current state and tree.
    fn check(&mut self) -> Result<(), Failure>;
}

/// A user check over a state and a tree.
pub(crate) type Check<S> = Box<dyn Fn(&S, &SemanticTree) -> Result<(), String>>;

/// A user invariant over the program's state and tree.
pub(crate) struct Invariant<P: TestProgram> {
    pub(crate) name: &'static str,
    pub(crate) check: Check<P::State>,
}

impl<P: TestProgram> fmt::Debug for Invariant<P> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Invariant")
            .field("name", &self.name)
            .finish_non_exhaustive()
    }
}

/// Releases the oldest held task of one name, through its typed name.
pub(crate) struct Releaser<P: TestProgram> {
    pub(crate) name: &'static str,
    pub(crate) is: fn(&TaskInfo) -> bool,
    pub(crate) release: fn(&mut Harness<P>) -> icedwright::Result,
}

impl<P: TestProgram> fmt::Debug for Releaser<P> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Releaser")
            .field("name", &self.name)
            .finish_non_exhaustive()
    }
}

/// Checks every user invariant, a panic inside one counting as that invariant failing.
pub(crate) fn check_invariants<P: TestProgram>(
    harness: &mut Harness<P>,
    invariants: &[Invariant<P>],
) -> Result<(), Failure> {
    if invariants.is_empty() {
        return Ok(());
    }
    let tree = match harness.tree().map_err(classify) {
        Ok(tree) => tree,
        Err(StepError::Exited) => return Ok(()),
        Err(StepError::Failed(failure)) => return Err(failure),
        Err(StepError::Skipped(reason)) => return Err(Failure::new(STEPS_RUN, reason)),
    };
    let state = harness.state();
    for invariant in invariants {
        let outcome = catch_unwind(AssertUnwindSafe(|| (invariant.check)(state, &tree)));
        match outcome {
            Ok(Ok(())) => {}
            Ok(Err(message)) => return Err(Failure::new(invariant.name, message)),
            Err(payload) => {
                let message = format!("panicked: {}", panic_message(payload.as_ref()));
                return Err(Failure::new(invariant.name, message));
            }
        }
    }
    Ok(())
}

/// A case against a real harness.
pub(crate) struct HarnessDriver<'e, P: TestProgram> {
    pub(crate) harness: Harness<P>,
    pub(crate) invariants: &'e [Invariant<P>],
    pub(crate) releasers: &'e [Releaser<P>],
    pub(crate) release_unnamed: bool,
}

fn unnamed_label(info: &TaskInfo) -> String {
    format!("unnamed task {}", info.id())
}

struct SetChecked(bool);

impl<P: TestProgram> CheckableAction<P> for SetChecked {
    fn visit<R: Checkable>(self, mut handle: Handle<'_, P, R>) -> icedwright::Result<Done> {
        handle.set_checked(self.0)
    }
}

struct Fill<'a>(&'a str);

impl<P: TestProgram> EditableAction<P> for Fill<'_> {
    fn visit<R: Editable>(self, mut handle: Handle<'_, P, R>) -> icedwright::Result<Done> {
        handle.fill(self.0)
    }
}

struct Choose(usize);

impl<P: TestProgram> SelectableAction<P> for Choose {
    fn visit<R: Selectable>(self, mut handle: Handle<'_, P, R>) -> icedwright::Result<Done> {
        handle.select_option(OptionMatch::index(self.0))
    }
}

struct SetValue(f64);

impl<P: TestProgram> RangedAction<P> for SetValue {
    fn visit<R: RangeValue>(self, mut handle: Handle<'_, P, R>) -> icedwright::Result<Done> {
        handle.set_value(self.0)
    }
}

struct SetExpanded(bool);

impl<P: TestProgram> ExpandableAction<P> for SetExpanded {
    fn visit<R: Expandable>(self, mut handle: Handle<'_, P, R>) -> icedwright::Result<Done> {
        match self.0 {
            true => handle.expand(),
            false => handle.collapse(),
        }
    }
}

impl<P: TestProgram> HarnessDriver<'_, P> {
    fn typed(
        &mut self,
        target: &Target,
        dispatch: impl FnOnce(&mut Harness<P>, icedwright::Locator) -> Option<icedwright::Result<Done>>,
    ) -> Result<(), StepError> {
        let locator = target
            .locator()
            .map_err(|error| StepError::Skipped(error.to_string()))?;
        match dispatch(&mut self.harness, locator) {
            Some(result) => result.map(drop).map_err(classify),
            None => Err(StepError::Skipped(format!(
                "{} has no typed handle for this action",
                target.role
            ))),
        }
    }

    fn release(&mut self, label: &str) -> Result<(), StepError> {
        let held: Vec<TaskInfo> = self.harness.tasks().held().cloned().collect();
        let Some(info) = held.iter().find(|info| match info.name() {
            Some(name) => name == label,
            None => unnamed_label(info) == label,
        }) else {
            return Err(StepError::Skipped(format!("no held task {label}")));
        };
        if info.name().is_none() {
            let id = info.id();
            return self.harness.tasks().release_unnamed(id).map_err(classify);
        }
        let Some(releaser) = self.releasers.iter().find(|releaser| (releaser.is)(info)) else {
            return Err(StepError::Skipped(format!("{label} has no releaser")));
        };
        (releaser.release)(&mut self.harness).map_err(classify)
    }
}

impl<P: TestProgram> Driver for HarnessDriver<'_, P> {
    fn tree(&mut self) -> Result<Arc<SemanticTree>, StepError> {
        self.harness.tree().map_err(classify)
    }

    fn held(&mut self) -> Vec<HeldTask> {
        let mut held: Vec<HeldTask> = Vec::new();
        for info in self.harness.tasks().held() {
            let label = match info.name() {
                Some(name) if self.releasers.iter().any(|releaser| (releaser.is)(info)) => {
                    name.to_owned()
                }
                Some(_) => continue,
                None if self.release_unnamed => unnamed_label(info),
                None => continue,
            };
            if !held.iter().any(|task| task.label == label) {
                held.push(HeldTask { label });
            }
        }
        held
    }

    fn perform(&mut self, action: &Action) -> Result<(), StepError> {
        match action {
            Action::Click { target } => {
                let locator = target
                    .locator()
                    .map_err(|error| StepError::Skipped(error.to_string()))?;
                self.harness
                    .locate(locator)
                    .click()
                    .map(drop)
                    .map_err(classify)
            }
            Action::Check { target } | Action::Uncheck { target } => {
                let on = matches!(action, Action::Check { .. });
                self.typed(target, |h, l| {
                    with_checkable(h, l, target.role, SetChecked(on))
                })
            }
            Action::Fill { target, text } => {
                self.typed(target, |h, l| with_editable(h, l, target.role, Fill(text)))
            }
            Action::Choose { target, option } => self.typed(target, |h, l| {
                with_selectable(h, l, target.role, Choose(*option))
            }),
            Action::SetValue { target, value } => self.typed(target, |h, l| {
                with_ranged(h, l, target.role, SetValue(*value))
            }),
            Action::Expand { target } | Action::Collapse { target } => {
                let on = matches!(action, Action::Expand { .. });
                self.typed(target, |h, l| {
                    with_expandable(h, l, target.role, SetExpanded(on))
                })
            }
            Action::Scroll { target, delta } => {
                let locator = target
                    .locator()
                    .map_err(|error| StepError::Skipped(error.to_string()))?;
                self.harness
                    .locate(locator)
                    .scroll(Logical(Vector::new(0.0, *delta)))
                    .map(drop)
                    .map_err(classify)
            }
            Action::Press { chord } => self.harness.keyboard().press(*chord).map_err(classify),
            Action::Advance { by } => match by {
                Advance::Frame => self.harness.next_frame().map_err(classify),
                Advance::Millis(ms) => self
                    .harness
                    .advance(VirtualDuration::from_millis(*ms))
                    .map_err(classify),
            },
            Action::Release { task } => self.release(task),
        }
    }

    fn check(&mut self) -> Result<(), Failure> {
        check_invariants(&mut self.harness, self.invariants)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn errors_sort_into_skips_ends_and_failures() {
        assert_eq!(classify(HarnessError::Exited.into()), StepError::Exited);
        let StepError::Failed(failure) = classify(HarnessError::NoWindow.into()) else {
            panic!("a missing window is not a skip");
        };
        assert_eq!(failure.invariant, STEPS_RUN);
        let StepError::Failed(failure) =
            classify(HarnessError::UnsupportedAction("dragging a window").into())
        else {
            panic!("an unsupported action is not a skip");
        };
        assert_eq!(failure.invariant, STEPS_RUN);
    }

    #[test]
    fn panics_become_the_panic_invariant() {
        let Err(failure) = guard(|| -> u8 { panic!("boom at step 3") }) else {
            panic!("the panic was not caught");
        };
        assert_eq!(failure, Failure::new(NO_PANIC, "panicked: boom at step 3"));
        let Err(failure) = guard(|| -> u8 { std::panic::panic_any(7_u8) }) else {
            panic!("the panic was not caught");
        };
        assert!(failure.message.contains("not text"));
    }
}
