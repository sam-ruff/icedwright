//! Running cases: one case against a [`Driver`], a whole exploration on proptest's own runner
//! with a fresh driver per case, and selector-first replay of a saved case.

use std::cell::{Cell, RefCell};
use std::ops::RangeInclusive;

use icedwright::Seed;
use proptest::strategy::BoxedStrategy;
use proptest::test_runner::{TestCaseError, TestError};

use crate::action::Action;
use crate::choice::{self, Case, Choice};
use crate::driver::{Driver, Failure, StepError, guard};
use crate::error::ExploreError;
use crate::seeded;
use crate::space::{ActionSpace, resolve};

/// One step of a case as it ran.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct StepRecord {
    /// The choice it came from, when it came from one.
    pub(crate) choice: Option<Choice>,
    /// What was done.
    pub(crate) action: Action,
    /// Why it was skipped, when it was.
    pub(crate) skipped: Option<String>,
}

/// One case as it ran.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct CaseRun {
    pub(crate) steps: Vec<StepRecord>,
    /// The invariant that broke, after the last step in `steps`, or at launch when empty.
    pub(crate) failure: Option<Failure>,
    /// Nothing but time could move, so the case stopped.
    pub(crate) ended_early: bool,
}

/// How one action went.
enum Stepped {
    Done,
    Skipped(String),
    Exited,
    Failed(Failure),
}

fn step(driver: &mut dyn Driver, action: &Action) -> Stepped {
    let skipped = match guard(|| driver.perform(action)) {
        Err(failure) | Ok(Err(StepError::Failed(failure))) => return Stepped::Failed(failure),
        Ok(Err(StepError::Exited)) => return Stepped::Exited,
        Ok(Err(StepError::Skipped(reason))) => Some(reason),
        Ok(Ok(())) => None,
    };
    match guard(|| driver.check()) {
        Err(failure) | Ok(Err(failure)) => Stepped::Failed(failure),
        Ok(Ok(())) => skipped.map_or(Stepped::Done, Stepped::Skipped),
    }
}

/// Records one action; true when the case goes on.
fn record(run: &mut CaseRun, choice: Option<Choice>, action: Action, stepped: Stepped) -> bool {
    let (skipped, failure, go_on) = match stepped {
        Stepped::Done => (None, None, true),
        Stepped::Skipped(reason) => (Some(reason), None, true),
        Stepped::Exited => (None, None, false),
        Stepped::Failed(failure) => (None, Some(failure), false),
    };
    run.steps.push(StepRecord {
        choice,
        action,
        skipped,
    });
    run.failure = failure;
    go_on
}

/// Checks the state the driver starts in; a failure there is a failure at launch.
fn check_start(driver: &mut dyn Driver, run: &mut CaseRun) -> bool {
    match guard(|| driver.check()) {
        Err(failure) | Ok(Err(failure)) => {
            run.failure = Some(failure);
            false
        }
        Ok(Ok(())) => true,
    }
}

/// Runs `case`, resolving each choice against the tree the step before left.
pub(crate) fn run_case(driver: &mut dyn Driver, case: &Case, space: &ActionSpace) -> CaseRun {
    let mut run = CaseRun::default();
    if !check_start(driver, &mut run) {
        return run;
    }
    for choice in &case.choices {
        let tree = match guard(|| driver.tree()) {
            Ok(Ok(tree)) => tree,
            Ok(Err(StepError::Exited)) => break,
            Ok(Err(StepError::Skipped(reason))) => {
                run.failure = Some(Failure::new(crate::driver::STEPS_RUN, reason));
                break;
            }
            Err(failure) | Ok(Err(StepError::Failed(failure))) => {
                run.failure = Some(failure);
                break;
            }
        };
        let held = driver.held();
        let Some(action) = resolve(&tree, *choice, &case.texts, space, &held) else {
            run.ended_early = true;
            break;
        };
        let stepped = step(driver, &action);
        if !record(&mut run, Some(*choice), action, stepped) {
            break;
        }
    }
    run
}

/// Runs saved actions by their selectors, or `None` as soon as a selector no longer matches
/// the tree, so the caller falls back to the choices.
pub(crate) fn run_actions(driver: &mut dyn Driver, actions: &[Action]) -> Option<CaseRun> {
    let mut run = CaseRun::default();
    if !check_start(driver, &mut run) {
        return Some(run);
    }
    for action in actions {
        if let Some(target) = action.target() {
            let tree = match guard(|| driver.tree()) {
                Ok(Ok(tree)) => tree,
                _ => return None,
            };
            let matches = target.locator().map(|locator| locator.count(&tree));
            if !matches.is_ok_and(|count| count > 0) {
                return None;
            }
        }
        let stepped = step(driver, action);
        if !record(&mut run, None, action.clone(), stepped) {
            break;
        }
    }
    Some(run)
}

/// What exploration does, apart from the app.
#[derive(Debug, Clone)]
pub(crate) struct Settings {
    pub(crate) cases: u32,
    pub(crate) steps: RangeInclusive<usize>,
    pub(crate) text: BoxedStrategy<String>,
    pub(crate) space: ActionSpace,
}

/// How many skipped steps a report lists.
pub(crate) const LISTED_SKIPS: usize = 16;

/// Counts over the cases that ran up to the first failure.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct Stats {
    pub(crate) cases: u32,
    pub(crate) steps: u64,
    pub(crate) skipped: u64,
    pub(crate) ended_early: u32,
    /// The first skipped steps, each with why.
    pub(crate) skips: Vec<String>,
}

impl Stats {
    fn add(&mut self, run: &CaseRun) {
        self.cases += 1;
        let steps = u64::try_from(run.steps.len()).unwrap_or(u64::MAX);
        self.steps = self.steps.saturating_add(steps);
        for step in &run.steps {
            let Some(reason) = &step.skipped else {
                continue;
            };
            self.skipped = self.skipped.saturating_add(1);
            if self.skips.len() < LISTED_SKIPS {
                self.skips.push(format!("{}: {reason}", step.action));
            }
        }
        self.ended_early += u32::from(run.ended_early);
    }
}

/// How an exploration ended.
#[derive(Debug, Clone)]
pub(crate) enum Explored {
    Passed(Stats),
    Failed {
        /// The shrunk case.
        case: Case,
        /// The shrunk case run once more, for its concrete steps.
        run: CaseRun,
        /// proptest's reason, which is the failure the shrunk case gave while shrinking.
        reason: String,
        stats: Stats,
    },
}

/// Whether a launched case keeps its harness's trace.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tracing {
    /// The trace is recorded and written as the harness's configuration says.
    Kept,
    /// The trace is dropped at launch.
    Dropped,
}

impl Tracing {
    /// Of the cases proptest runs, only the first keeps its trace, so a passing exploration
    /// writes one trace that is the same on every run, and the hundreds of other cases and
    /// every shrinking attempt cost no frames. The shrunk failing case is run once more with
    /// its trace kept, which then replaces the first case's.
    pub(crate) fn for_case(launched: u32) -> Self {
        match launched {
            0 => Tracing::Kept,
            _ => Tracing::Dropped,
        }
    }
}

/// A driver for one case, or why none could be made.
pub(crate) type Launch<'a> =
    dyn Fn(Tracing) -> Result<Box<dyn Driver + 'a>, icedwright::Error> + 'a;

/// A fresh driver, a panic while launching counting as the panic invariant at launch.
fn launch_one<'a>(launch: &Launch<'a>, tracing: Tracing) -> Result<Box<dyn Driver + 'a>, Launched> {
    match guard(|| launch(tracing)) {
        Ok(Ok(driver)) => Ok(driver),
        Ok(Err(error)) => Err(Launched::Error(error)),
        Err(failure) => Err(Launched::Panicked(failure)),
    }
}

enum Launched {
    Error(icedwright::Error),
    Panicked(Failure),
}

/// Runs `settings.cases` cases from `seed` on proptest's runner, with a fresh driver per case,
/// and shrinks the first failure.
pub(crate) fn explore(
    settings: &Settings,
    seed: Seed,
    launch: &Launch<'_>,
) -> Result<Explored, ExploreError> {
    let mut runner = seeded::runner(seed, settings.cases);
    let strategy = choice::case(settings.steps.clone(), settings.text.clone());
    let counting = Cell::new(true);
    let stats = RefCell::new(Stats::default());
    let launch_error: RefCell<Option<icedwright::Error>> = RefCell::new(None);
    let launched = Cell::new(0_u32);
    let outcome = runner.run(&strategy, |case| {
        let tracing = Tracing::for_case(launched.get());
        launched.set(launched.get().saturating_add(1));
        let run = match launch_one(launch, tracing) {
            Ok(mut driver) => run_case(driver.as_mut(), &case, &settings.space),
            Err(Launched::Panicked(failure)) => CaseRun {
                failure: Some(failure),
                ..CaseRun::default()
            },
            Err(Launched::Error(error)) => {
                launch_error.replace(Some(error));
                return Err(TestCaseError::fail("the app did not start"));
            }
        };
        if counting.get() {
            stats.borrow_mut().add(&run);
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
    let stats = stats.into_inner();
    match outcome {
        Ok(()) => Ok(Explored::Passed(stats)),
        Err(TestError::Abort(reason)) => Err(ExploreError::Aborted(reason.to_string())),
        Err(TestError::Fail(reason, case)) => {
            let run = match launch_one(launch, Tracing::Kept) {
                Ok(mut driver) => run_case(driver.as_mut(), &case, &settings.space),
                Err(Launched::Panicked(failure)) => CaseRun {
                    failure: Some(failure),
                    ..CaseRun::default()
                },
                Err(Launched::Error(error)) => return Err(ExploreError::Launch(error)),
            };
            Ok(Explored::Failed {
                case,
                run,
                reason: reason.to_string(),
                stats,
            })
        }
    }
}

/// Replays a saved case: its actions by selector, or its choices when a selector no longer
/// matches.
pub(crate) fn replay(
    launch: &Launch<'_>,
    actions: &[Action],
    case: &Case,
    space: &ActionSpace,
) -> Result<(CaseRun, bool), ExploreError> {
    let fresh = || match launch_one(launch, Tracing::Kept) {
        Ok(driver) => Ok(Ok(driver)),
        Err(Launched::Panicked(failure)) => Ok(Err(CaseRun {
            failure: Some(failure),
            ..CaseRun::default()
        })),
        Err(Launched::Error(error)) => Err(ExploreError::Launch(error)),
    };
    let mut driver = match fresh()? {
        Ok(driver) => driver,
        Err(run) => return Ok((run, true)),
    };
    if let Some(run) = run_actions(driver.as_mut(), actions) {
        return Ok((run, true));
    }
    drop(driver);
    let mut driver = match fresh()? {
        Ok(driver) => driver,
        Err(run) => return Ok((run, false)),
    };
    Ok((run_case(driver.as_mut(), case, space), false))
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;
    use std::sync::Arc;

    use icedwright::SemanticTree;
    use icedwright_semantics::TreeBuilder;
    use icedwright_types::role;

    use super::*;
    use crate::choice::ActionKind;
    use crate::space::HeldTask;

    /// Buttons A, B and C over a pure state machine that breaks when B follows A, with other
    /// steps allowed in between.
    struct Machine {
        tree: Arc<SemanticTree>,
        armed: bool,
        broken: bool,
        log: Rc<RefCell<Vec<String>>>,
        renamed: bool,
    }

    impl Machine {
        fn new(log: Rc<RefCell<Vec<String>>>, renamed: bool) -> Self {
            let (a, b) = if renamed { ("A2", "B2") } else { ("A", "B") };
            let tree = TreeBuilder::window("Machine")
                .child(role::Button, a, |n| n)
                .child(role::Button, b, |n| n)
                .child(role::Button, "C", |n| n)
                .build();
            Self {
                tree: Arc::new(tree),
                armed: false,
                broken: false,
                log,
                renamed,
            }
        }
    }

    impl Driver for Machine {
        fn tree(&mut self) -> Result<Arc<SemanticTree>, StepError> {
            Ok(self.tree.clone())
        }

        fn held(&mut self) -> Vec<HeldTask> {
            Vec::new()
        }

        fn perform(&mut self, action: &Action) -> Result<(), StepError> {
            self.log.borrow_mut().push(action.to_string());
            let Action::Click { target } = action else {
                return Ok(());
            };
            let (a, b) = if self.renamed {
                ("A2", "B2")
            } else {
                ("A", "B")
            };
            if target.selector.contains(&format!("\"{a}\"")) {
                self.armed = true;
            }
            if target.selector.contains(&format!("\"{b}\"")) && self.armed {
                self.broken = true;
            }
            Ok(())
        }

        fn check(&mut self) -> Result<(), Failure> {
            match self.broken {
                true => Err(Failure::new("B never follows A", "it did")),
                false => Ok(()),
            }
        }
    }

    fn settings() -> Settings {
        Settings {
            cases: 64,
            steps: 1..=30,
            text: choice::default_text(),
            space: ActionSpace::default(),
        }
    }

    fn explore_machine(seed: Seed) -> Explored {
        explore_machine_traced(seed).0
    }

    /// Explores the machine and lists each launch's tracing, in launch order.
    fn explore_machine_traced(seed: Seed) -> (Explored, Vec<Tracing>) {
        let log = Rc::new(RefCell::new(Vec::new()));
        let tracings = Rc::new(RefCell::new(Vec::new()));
        let launch = {
            let tracings = tracings.clone();
            move |tracing| -> Result<Box<dyn Driver>, icedwright::Error> {
                tracings.borrow_mut().push(tracing);
                Ok(Box::new(Machine::new(log.clone(), false)))
            }
        };
        let Ok(explored) = explore(&settings(), seed, &launch) else {
            panic!("exploration stopped");
        };
        let tracings = tracings.borrow().clone();
        (explored, tracings)
    }

    #[test]
    fn only_the_first_case_and_the_shrunk_replay_keep_their_traces() {
        let (explored, tracings) = explore_machine_traced(Seed::for_test("runner::a_b"));
        assert!(matches!(explored, Explored::Failed { .. }));
        assert!(tracings.len() > 2, "shrinking ran cases: {tracings:?}");
        assert_eq!(tracings.first(), Some(&Tracing::Kept));
        assert_eq!(tracings.last(), Some(&Tracing::Kept), "the shrunk replay");
        let middle = tracings.get(1..tracings.len() - 1).unwrap_or_default();
        assert!(
            middle.iter().all(|t| *t == Tracing::Dropped),
            "{tracings:?}"
        );
    }

    #[test]
    fn the_tracing_decision_keeps_only_the_first_case() {
        assert_eq!(Tracing::for_case(0), Tracing::Kept);
        for launched in [1, 2, 63, u32::MAX] {
            assert_eq!(Tracing::for_case(launched), Tracing::Dropped);
        }
    }

    #[test]
    fn a_bug_after_a_then_b_shrinks_to_exactly_a_b() {
        let Explored::Failed { run, case, .. } = explore_machine(Seed::for_test("runner::a_b"))
        else {
            panic!("the bug was not found");
        };
        let steps: Vec<String> = run.steps.iter().map(|s| s.action.to_string()).collect();
        assert_eq!(
            steps,
            [
                "click role=button[name=\"A\"]",
                "click role=button[name=\"B\"]",
            ]
        );
        assert_eq!(
            case.choices,
            [
                Choice::new(ActionKind::Click, 0, 0),
                Choice::new(ActionKind::Click, 1, 0),
            ]
        );
        assert_eq!(
            run.failure,
            Some(Failure::new("B never follows A", "it did"))
        );
    }

    #[test]
    fn the_same_seed_explores_the_same_way() {
        let seed = Seed::for_test("runner::same_seed");
        let summary = |explored: Explored| match explored {
            Explored::Failed { case, stats, .. } => (case, stats),
            Explored::Passed(stats) => (Case::default(), stats),
        };
        assert_eq!(
            summary(explore_machine(seed)),
            summary(explore_machine(seed))
        );
    }

    #[test]
    fn a_passing_space_runs_every_case() {
        struct Calm(Arc<SemanticTree>);
        impl Driver for Calm {
            fn tree(&mut self) -> Result<Arc<SemanticTree>, StepError> {
                Ok(self.0.clone())
            }
            fn held(&mut self) -> Vec<HeldTask> {
                Vec::new()
            }
            fn perform(&mut self, _: &Action) -> Result<(), StepError> {
                Err(StepError::Skipped("covered by a toast".to_owned()))
            }
            fn check(&mut self) -> Result<(), Failure> {
                Ok(())
            }
        }
        let tree = Arc::new(
            TreeBuilder::window("Calm")
                .child(role::Button, "Go", |n| n)
                .build(),
        );
        let launch = move |_: Tracing| -> Result<Box<dyn Driver>, icedwright::Error> {
            Ok(Box::new(Calm(tree.clone())))
        };
        let settings = Settings {
            cases: 10,
            ..settings()
        };
        let Ok(Explored::Passed(stats)) = explore(&settings, Seed::new(7), &launch) else {
            panic!("a calm app passed");
        };
        assert_eq!(stats.cases, 10);
        assert_eq!(
            stats.skipped, stats.steps,
            "every step was skipped, not failed"
        );
    }

    #[test]
    fn nothing_actionable_ends_a_case_early() {
        let empty = Arc::new(TreeBuilder::window("Empty").build());
        struct Empty(Arc<SemanticTree>);
        impl Driver for Empty {
            fn tree(&mut self) -> Result<Arc<SemanticTree>, StepError> {
                Ok(self.0.clone())
            }
            fn held(&mut self) -> Vec<HeldTask> {
                Vec::new()
            }
            fn perform(&mut self, _: &Action) -> Result<(), StepError> {
                Ok(())
            }
            fn check(&mut self) -> Result<(), Failure> {
                Ok(())
            }
        }
        let case = Case {
            choices: vec![Choice::new(ActionKind::Click, 0, 0)],
            texts: Vec::new(),
        };
        let run = run_case(&mut Empty(empty), &case, &ActionSpace::default());
        assert!(run.ended_early);
        assert!(run.steps.is_empty());
    }

    #[test]
    fn replay_uses_the_selectors_first() {
        let log = Rc::new(RefCell::new(Vec::new()));
        let saved = vec![
            Action::Click {
                target: crate::action::Target {
                    selector: "role=button[name=\"A\"]".to_owned(),
                    role: icedwright::Role::Button,
                },
            },
            Action::Click {
                target: crate::action::Target {
                    selector: "role=button[name=\"B\"]".to_owned(),
                    role: icedwright::Role::Button,
                },
            },
        ];
        // The choices alone would click C twice, which never fails.
        let case = Case {
            choices: vec![
                Choice::new(ActionKind::Click, 2, 0),
                Choice::new(ActionKind::Click, 2, 0),
            ],
            texts: Vec::new(),
        };
        let launch = {
            let log = log.clone();
            move |_: Tracing| -> Result<Box<dyn Driver>, icedwright::Error> {
                Ok(Box::new(Machine::new(log.clone(), false)))
            }
        };
        let Ok((run, by_selector)) = replay(&launch, &saved, &case, &ActionSpace::default()) else {
            panic!("replay stopped");
        };
        assert!(by_selector);
        assert!(run.failure.is_some());
        assert_eq!(log.borrow().len(), 2);
    }

    #[test]
    fn replay_falls_back_to_the_choices_when_a_selector_no_longer_matches() {
        let log = Rc::new(RefCell::new(Vec::new()));
        let saved = vec![Action::Click {
            target: crate::action::Target {
                selector: "role=button[name=\"A\"]".to_owned(),
                role: icedwright::Role::Button,
            },
        }];
        let case = Case {
            choices: vec![
                Choice::new(ActionKind::Click, 0, 0),
                Choice::new(ActionKind::Click, 1, 0),
            ],
            texts: Vec::new(),
        };
        let launch = {
            let log = log.clone();
            move |_: Tracing| -> Result<Box<dyn Driver>, icedwright::Error> {
                Ok(Box::new(Machine::new(log.clone(), true)))
            }
        };
        let Ok((run, by_selector)) = replay(&launch, &saved, &case, &ActionSpace::default()) else {
            panic!("replay stopped");
        };
        assert!(!by_selector);
        assert_eq!(
            log.borrow().as_slice(),
            [
                "click role=button[name=\"A2\"]",
                "click role=button[name=\"B2\"]",
            ]
        );
        assert!(run.failure.is_some());
    }

    #[test]
    fn a_panicking_step_breaks_the_panic_invariant() {
        struct Panics(Arc<SemanticTree>);
        impl Driver for Panics {
            fn tree(&mut self) -> Result<Arc<SemanticTree>, StepError> {
                Ok(self.0.clone())
            }
            fn held(&mut self) -> Vec<HeldTask> {
                Vec::new()
            }
            fn perform(&mut self, _: &Action) -> Result<(), StepError> {
                panic!("update fell over");
            }
            fn check(&mut self) -> Result<(), Failure> {
                Ok(())
            }
        }
        let tree = Arc::new(
            TreeBuilder::window("Panics")
                .child(role::Button, "Go", |n| n)
                .build(),
        );
        let case = Case {
            choices: vec![Choice::new(ActionKind::Click, 0, 0); 3],
            texts: Vec::new(),
        };
        let run = run_case(&mut Panics(tree), &case, &ActionSpace::default());
        assert_eq!(run.steps.len(), 1);
        assert_eq!(
            run.failure,
            Some(Failure::new(
                crate::driver::NO_PANIC,
                "panicked: update fell over"
            ))
        );
    }
}
