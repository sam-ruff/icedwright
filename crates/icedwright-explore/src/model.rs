//! Model-based testing: the user's reference model generates actions, a driver performs each
//! one on the app through typed handles, and the app is checked against the model after every
//! step.

use std::cell::{Cell, RefCell};
use std::fmt;
use std::ops::RangeInclusive;

use icedwright::{Harness, TestProgram};
use proptest::strategy::{BoxedStrategy, NewTree, Strategy, ValueTree};
use proptest::test_runner::{TestCaseError, TestError, TestRunner};

use crate::driver::{Failure, STEPS_RUN, StepError, check_invariants, classify, guard};
use crate::error::ExploreError;
use crate::explore::Explore;
use crate::report::{ExploreFailure, ExploreReport};
use crate::runner::Tracing;
use crate::seeded;

/// The invariant a driver breaks when it cannot perform an action the model allows.
pub(crate) const PERFORMS: &str = "the driver performs every action";
/// The invariant the app breaks when it disagrees with the model.
pub(crate) const AGREES: &str = "the app agrees with the model";

/// A reference model of the app: the actions it allows and what each one does.
///
/// Sequences are generated from the model, so preconditions keep them meaningful, and
/// shrinking drops any action whose precondition no longer holds.
pub trait Model: Clone + fmt::Debug + 'static {
    /// The model's own actions, usually an enum.
    type Action: Clone + fmt::Debug + 'static;

    /// The actions that may come next in this state.
    fn actions(&self) -> BoxedStrategy<Self::Action>;

    /// Whether `action` makes sense in this state.
    fn precondition(&self, action: &Self::Action) -> bool {
        let _ = action;
        true
    }

    /// The model after `action`.
    fn apply(&mut self, action: &Self::Action);
}

/// Performs a model's actions on the app, and checks that the app agrees with the model.
///
/// The driver goes through typed handles, so an action the UI cannot take on that role does
/// not compile.
#[diagnostic::on_unimplemented(
    message = "`{Self}` does not drive the model `{M}`",
    label = "this driver performs another model's actions",
    note = "a driver performs one model's actions; implement `ModelDriver<{M}, P>` for it"
)]
pub trait ModelDriver<M: Model, P: TestProgram> {
    /// Performs `action` on the app.
    fn perform(&self, harness: &mut Harness<P>, action: &M::Action) -> icedwright::Result;

    /// Checks that the app shows what `model` says, usually with retrying `expect` calls.
    fn agrees(&self, harness: &mut Harness<P>, model: &M) -> icedwright::Result;
}

/// A model-based exploration, from [`Explore::against`].
#[must_use = "an exploration does nothing until it is run"]
pub struct ModelExplore<P: TestProgram, M: Model> {
    explore: Explore<P>,
    model: M,
    driver: Box<dyn ModelDriver<M, P>>,
}

impl<P: TestProgram, M: Model> fmt::Debug for ModelExplore<P, M> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ModelExplore")
            .field("explore", &self.explore)
            .field("model", &self.model)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Default)]
struct ModelRun {
    steps: Vec<String>,
    failure: Option<Failure>,
}

impl<P: TestProgram, M: Model> ModelExplore<P, M> {
    pub(crate) fn new(explore: Explore<P>, model: M, driver: Box<dyn ModelDriver<M, P>>) -> Self {
        Self {
            explore,
            model,
            driver,
        }
    }

    /// Runs the cases, each from a fresh harness and the initial model, and shrinks the first
    /// failure.
    pub fn run(self) -> Result<ExploreReport, ExploreError> {
        let test = self.explore.test_name()?;
        let seed = self.explore.resolve_seed(&test)?;
        let mut runner = seeded::runner(seed, self.explore.cases);
        let strategy = Sequence {
            initial: self.model.clone(),
            steps: self.explore.steps.clone(),
        };
        let counting = Cell::new(true);
        let stats = Cell::new((0_u32, 0_u64));
        let launch_error: RefCell<Option<icedwright::Error>> = RefCell::new(None);
        let launched = Cell::new(0_u32);
        let outcome = runner.run(&strategy, |actions| {
            let tracing = Tracing::for_case(launched.get());
            launched.set(launched.get().saturating_add(1));
            let run = match self.run_case(&actions, tracing) {
                Ok(run) => run,
                Err(error) => {
                    launch_error.replace(Some(error));
                    return Err(TestCaseError::fail("the app did not start"));
                }
            };
            if counting.get() {
                let (cases, steps) = stats.get();
                let ran = u64::try_from(run.steps.len()).unwrap_or(u64::MAX);
                stats.set((cases + 1, steps.saturating_add(ran)));
            }
            match run.failure {
                Some(failure) => {
                    counting.set(false);
                    Err(TestCaseError::fail(failure.to_string()))
                }
                None => Ok(()),
            }
        });
        if let Some(error) = launch_error.take() {
            return Err(ExploreError::Launch(error));
        }
        let (cases, steps) = stats.get();
        match outcome {
            Ok(()) => Ok(ExploreReport {
                test,
                seed,
                cases,
                steps,
                skipped: 0,
                skips: Vec::new(),
                ended_early: 0,
                regressions: 0,
            }),
            Err(TestError::Abort(reason)) => Err(ExploreError::Aborted(reason.to_string())),
            Err(TestError::Fail(reason, actions)) => {
                let run = self
                    .run_case(&actions, Tracing::Kept)
                    .map_err(ExploreError::Launch)?;
                let (invariant, message, unrepeatable) = match &run.failure {
                    Some(failure) => (failure.invariant.clone(), failure.message.clone(), false),
                    None => ("an invariant".to_owned(), reason.to_string(), true),
                };
                Err(ExploreError::Failed(Box::new(ExploreFailure {
                    test,
                    invariant,
                    message,
                    seed,
                    cases,
                    step: run.steps.len(),
                    steps: run.steps,
                    saved_case: None,
                    saved: None,
                    regression: None,
                    unrepeatable,
                })))
            }
        }
    }

    fn run_case(
        &self,
        actions: &[M::Action],
        tracing: Tracing,
    ) -> Result<ModelRun, icedwright::Error> {
        let mut run = ModelRun::default();
        let mut harness = match guard(|| crate::explore::launch(&self.explore.launch, tracing)) {
            Ok(Ok(harness)) => harness,
            Ok(Err(error)) => return Err(error),
            Err(failure) => {
                run.failure = Some(failure);
                return Ok(run);
            }
        };
        let mut model = self.model.clone();
        if let Err(failure) = self.check(&mut harness, &model) {
            run.failure = Some(failure);
            return Ok(run);
        }
        for action in actions {
            run.steps.push(format!("{action:?}"));
            let performed = guard(|| self.driver.perform(&mut harness, action));
            let failure = match performed {
                Ok(Ok(())) => None,
                Ok(Err(error)) => match classify(error) {
                    StepError::Exited => break,
                    StepError::Skipped(reason) => Some(Failure::new(PERFORMS, reason)),
                    StepError::Failed(failure) if failure.invariant == STEPS_RUN => {
                        Some(Failure::new(PERFORMS, failure.message))
                    }
                    StepError::Failed(failure) => Some(failure),
                },
                Err(failure) => Some(failure),
            };
            if let Some(failure) = failure {
                run.failure = Some(failure);
                break;
            }
            model.apply(action);
            if let Err(failure) = self.check(&mut harness, &model) {
                run.failure = Some(failure);
                break;
            }
        }
        Ok(run)
    }

    fn check(&self, harness: &mut Harness<P>, model: &M) -> Result<(), Failure> {
        match guard(|| self.driver.agrees(harness, model))? {
            Ok(()) => {}
            Err(error) => match classify(error) {
                StepError::Exited => return Ok(()),
                StepError::Skipped(reason) => return Err(Failure::new(AGREES, reason)),
                StepError::Failed(failure) if failure.invariant == STEPS_RUN => {
                    return Err(Failure::new(AGREES, failure.message));
                }
                StepError::Failed(failure) => return Err(failure),
            },
        }
        guard(|| check_invariants(harness, &self.explore.invariants))?
    }
}

/// Sequences of model actions, each drawn from the model's state after the ones before.
#[derive(Debug)]
pub(crate) struct Sequence<M: Model> {
    pub(crate) initial: M,
    pub(crate) steps: RangeInclusive<usize>,
}

/// How many draws a step gets to find an action whose precondition holds.
const ATTEMPTS: usize = 16;

type ActionTree<M> = <BoxedStrategy<<M as Model>::Action> as Strategy>::Tree;

impl<M: Model> Strategy for Sequence<M> {
    type Tree = SequenceTree<M>;
    type Value = Vec<M::Action>;

    fn new_tree(&self, runner: &mut TestRunner) -> NewTree<Self> {
        let len = self.steps.clone().new_tree(runner)?.current();
        let mut model = self.initial.clone();
        let mut trees: Vec<ActionTree<M>> = Vec::with_capacity(len);
        for _ in 0..len {
            let strategy = model.actions();
            let mut accepted = None;
            for _ in 0..ATTEMPTS {
                let tree = strategy.new_tree(runner)?;
                let action = tree.current();
                if model.precondition(&action) {
                    model.apply(&action);
                    accepted = Some(tree);
                    break;
                }
            }
            let Some(tree) = accepted else {
                break;
            };
            trees.push(tree);
        }
        Ok(SequenceTree {
            initial: self.initial.clone(),
            included: vec![true; trees.len()],
            trees,
            phase: Phase::Delete(0),
            last: None,
            deleted: false,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Delete(usize),
    Shrink(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Last {
    Deleted(usize),
    Shrunk(usize),
}

/// Shrinks a sequence by deleting actions one at a time, then shrinking each one. The value
/// replays the preconditions from the initial model, dropping actions that no longer apply.
pub(crate) struct SequenceTree<M: Model> {
    initial: M,
    trees: Vec<ActionTree<M>>,
    included: Vec<bool>,
    phase: Phase,
    last: Option<Last>,
    deleted: bool,
}

impl<M: Model> ValueTree for SequenceTree<M> {
    type Value = Vec<M::Action>;

    fn current(&self) -> Vec<M::Action> {
        let mut model = self.initial.clone();
        let mut actions = Vec::new();
        for (tree, included) in self.trees.iter().zip(&self.included) {
            if !included {
                continue;
            }
            let action = tree.current();
            if model.precondition(&action) {
                model.apply(&action);
                actions.push(action);
            }
        }
        actions
    }

    fn simplify(&mut self) -> bool {
        // A deletion that was not undone before this call is kept.
        if let Some(Last::Deleted(_)) = self.last.take() {
            self.deleted = true;
        }
        loop {
            match self.phase {
                Phase::Delete(index) => {
                    let Some(included) = self.included.get_mut(index) else {
                        // Another pass while the last one deleted anything.
                        self.phase = match std::mem::take(&mut self.deleted) {
                            true => Phase::Delete(0),
                            false => Phase::Shrink(0),
                        };
                        continue;
                    };
                    self.phase = Phase::Delete(index + 1);
                    if *included {
                        *included = false;
                        self.last = Some(Last::Deleted(index));
                        return true;
                    }
                }
                Phase::Shrink(index) => {
                    let Some(tree) = self.trees.get_mut(index) else {
                        return false;
                    };
                    let included = self.included.get(index).copied().unwrap_or(false);
                    if included && tree.simplify() {
                        self.last = Some(Last::Shrunk(index));
                        return true;
                    }
                    self.phase = Phase::Shrink(index + 1);
                }
            }
        }
    }

    fn complicate(&mut self) -> bool {
        match self.last.take() {
            Some(Last::Deleted(index)) => match self.included.get_mut(index) {
                Some(included) => {
                    *included = true;
                    true
                }
                None => false,
            },
            Some(Last::Shrunk(index)) => {
                let Some(tree) = self.trees.get_mut(index) else {
                    return false;
                };
                let changed = tree.complicate();
                if changed {
                    self.last = Some(Last::Shrunk(index));
                }
                changed
            }
            None => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;
    use crate::seeded::seeded;

    /// A counter that may only go down while above zero.
    #[derive(Debug, Clone, Default)]
    struct Counter(u32);

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum Step {
        Up,
        Down,
    }

    impl Model for Counter {
        type Action = Step;

        fn actions(&self) -> BoxedStrategy<Step> {
            prop_oneof![Just(Step::Up), Just(Step::Down)].boxed()
        }

        fn precondition(&self, action: &Step) -> bool {
            *action == Step::Up || self.0 > 0
        }

        fn apply(&mut self, action: &Step) {
            match action {
                Step::Up => self.0 += 1,
                Step::Down => self.0 -= 1,
            }
        }
    }

    fn holds(actions: &[Step]) -> bool {
        let mut model = Counter::default();
        actions.iter().all(|action| {
            if !model.precondition(action) {
                return false;
            }
            model.apply(action);
            true
        })
    }

    #[test]
    fn generated_sequences_keep_their_preconditions() {
        let mut runner = TestRunner::new(seeded("model::generated_sequences"));
        let strategy = Sequence {
            initial: Counter::default(),
            steps: 1..=20,
        };
        for _ in 0..32 {
            let tree = strategy.new_tree(&mut runner).unwrap();
            assert!(holds(&tree.current()));
        }
    }

    #[test]
    fn shrinking_keeps_preconditions_and_finds_the_minimal_sequence() {
        // Fails once the counter reaches two and comes back down.
        let fails = |actions: &[Step]| {
            let mut model = Counter::default();
            let mut peak = 0;
            for action in actions {
                model.apply(action);
                peak = peak.max(model.0);
                if peak >= 2 && *action == Step::Down {
                    return true;
                }
            }
            false
        };
        // Pinned, ignoring ICEDWRIGHT_SEED: the test needs the fault to be found.
        let seed = icedwright::Seed::for_test("model::shrinking");
        let mut runner = TestRunner::new(seeded::config_for(seed));
        let strategy = Sequence {
            initial: Counter::default(),
            steps: 1..=30,
        };
        let result = runner.run(&strategy, |actions| {
            prop_assert!(holds(&actions), "{actions:?}");
            prop_assert!(!fails(&actions));
            Ok(())
        });
        let Err(TestError::Fail(_, shrunk)) = result else {
            panic!("the fault was not found: {result:?}");
        };
        assert_eq!(shrunk, [Step::Up, Step::Up, Step::Down]);
    }
}
