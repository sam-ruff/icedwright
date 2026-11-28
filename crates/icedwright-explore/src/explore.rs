//! [`Explore`]: random action sequences drawn from the live tree, checked after every step.

use std::fmt;
use std::ops::RangeInclusive;
use std::path::PathBuf;

use icedwright::{Chord, Harness, Locator, RoleKind, Seed, SemanticTree, TaskName, TestProgram};
use proptest::strategy::BoxedStrategy;

use crate::choice::{self, Case};
use crate::driver::{Driver, HarnessDriver, Invariant, Releaser};
use crate::error::ExploreError;
use crate::model::{Model, ModelDriver, ModelExplore};
use crate::report::{ExploreFailure, ExploreReport, RegressionFile, SavedCase, save};
use crate::runner::{self, CaseRun, Explored, Launch, Settings, Stats, Tracing};
use crate::seeded::Setting;
use crate::space::ActionSpace;

/// The launch closure: a fresh harness for each case.
pub(crate) type LaunchFn<P> = Box<dyn Fn() -> icedwright::Result<Harness<P>>>;

/// An exploration of one app: cases of random actions chosen from what is on screen at each
/// step, invariants checked after every step, and the first failure shrunk.
///
/// The built-in invariants always apply: the program does not panic in `update`, `view` or a
/// task, the hang detector does not fire, and no timer runs on real time. `invariant` adds
/// checks over the state and the tree.
#[must_use = "an exploration does nothing until it is run"]
pub struct Explore<P: TestProgram> {
    pub(crate) launch: LaunchFn<P>,
    pub(crate) name: Option<String>,
    pub(crate) cases: u32,
    pub(crate) steps: RangeInclusive<usize>,
    pub(crate) seed: Option<Seed>,
    pub(crate) space: ActionSpace,
    pub(crate) text: BoxedStrategy<String>,
    pub(crate) release_unnamed: bool,
    pub(crate) releasers: Vec<Releaser<P>>,
    pub(crate) invariants: Vec<Invariant<P>>,
    pub(crate) regressions: Option<PathBuf>,
}

impl<P: TestProgram> fmt::Debug for Explore<P> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Explore")
            .field("name", &self.name)
            .field("cases", &self.cases)
            .field("steps", &self.steps)
            .field("seed", &self.seed)
            .field("space", &self.space)
            .field("release_unnamed", &self.release_unnamed)
            .field("releasers", &self.releasers)
            .field("invariants", &self.invariants)
            .field("regressions", &self.regressions)
            .finish_non_exhaustive()
    }
}

impl<P: TestProgram> Explore<P> {
    /// An exploration that calls `launch` for a fresh harness at the start of every case.
    pub fn new(launch: impl Fn() -> icedwright::Result<Harness<P>> + 'static) -> Self {
        Self {
            launch: Box::new(launch),
            name: None,
            cases: 64,
            steps: 1..=30,
            seed: None,
            space: ActionSpace::default(),
            text: choice::default_text(),
            release_unnamed: false,
            releasers: Vec::new(),
            invariants: Vec::new(),
            regressions: None,
        }
    }

    /// The test path the seed and the saved case are named after. Defaults to the name of
    /// the test thread, which libtest and nextest set to the test's path.
    pub fn name(mut self, name: impl Into<String>) -> Self {
        self.name = Some(name.into());
        self
    }

    /// How many cases to run. Default 64.
    pub fn cases(mut self, n: u32) -> Self {
        self.cases = n;
        self
    }

    /// How many steps each case has. Default `1..=30`.
    pub fn steps(mut self, range: RangeInclusive<usize>) -> Self {
        let (start, end) = range.into_inner();
        self.steps = start.min(end)..=start.max(end);
        self
    }

    /// The seed, such as the `Seed` fixture of `#[icedwright::test]`. Without one, the seed
    /// is `ICEDWRIGHT_SEED` when set, else the hash of the test path.
    pub fn seed(mut self, seed: Seed) -> Self {
        self.seed = Some(seed);
        self
    }

    /// Acts only on nodes inside what `scope` matches.
    pub fn within<R: RoleKind>(mut self, scope: &Locator<R>) -> Self {
        self.space.within = Some(scope.clone().any_role());
        self
    }

    /// Never acts on what `locator` matches, or anything inside it, such as "Sign out".
    pub fn avoid<R: RoleKind>(mut self, locator: &Locator<R>) -> Self {
        self.space.avoid.push(locator.clone().any_role());
        self
    }

    /// Chords a `Press` step may send to the focused widget.
    pub fn keys(mut self, chords: impl IntoIterator<Item = Chord>) -> Self {
        self.space.keys.extend(chords);
        self
    }

    /// The texts `Fill` steps type. Each case draws up to three.
    pub fn text(mut self, strategy: BoxedStrategy<String>) -> Self {
        self.text = strategy;
        self
    }

    /// Lets `Release` steps release unnamed tasks held with `TaskRules::hold_unnamed`, so
    /// exploration reorders when they finish too.
    pub fn release_held_tasks(mut self, yes: bool) -> Self {
        self.release_unnamed = yes;
        self
    }

    /// Lets `Release` steps release held tasks named `N`, oldest first.
    pub fn release<N: TaskName>(mut self) -> Self {
        fn is<N: TaskName>(info: &icedwright::TaskInfo) -> bool {
            info.is::<N>()
        }
        fn release<N: TaskName, P: TestProgram>(harness: &mut Harness<P>) -> icedwright::Result {
            harness.tasks().release::<N>()
        }
        self.releasers.push(Releaser {
            name: N::NAME,
            is: is::<N>,
            release: release::<N, P>,
        });
        self
    }

    /// A check over the program's state and the tree after every step. A panic inside it is
    /// reported as this invariant failing.
    pub fn invariant<F>(mut self, name: &'static str, check: F) -> Self
    where
        F: Fn(&P::State, &SemanticTree) -> Result<(), String> + 'static,
    {
        self.invariants.push(Invariant {
            name,
            check: Box::new(check),
        });
        self
    }

    /// A file of saved cases, replayed before any new case. A missing file has none.
    pub fn regressions(mut self, path: impl Into<PathBuf>) -> Self {
        self.regressions = Some(path.into());
        self
    }

    /// Model-based testing: actions generated from `model`, performed by `driver`, and the
    /// app checked against the model after every step.
    pub fn against<M: Model>(
        self,
        model: M,
        driver: impl ModelDriver<M, P> + 'static,
    ) -> ModelExplore<P, M> {
        ModelExplore::new(self, model, Box::new(driver))
    }

    /// The test path.
    pub(crate) fn test_name(&self) -> Result<String, ExploreError> {
        if let Some(name) = &self.name {
            return Ok(name.clone());
        }
        let thread = std::thread::current();
        match thread.name() {
            Some(name) if name != "main" => Ok(name.to_owned()),
            _ => Err(ExploreError::NoTestName),
        }
    }

    /// The seed and whether it was drawn fresh.
    pub(crate) fn resolve_seed(&self, test: &str) -> Result<Seed, ExploreError> {
        if let Some(seed) = self.seed {
            return Ok(seed);
        }
        let (seed, fresh) = Setting::from_env()?.seed_for(test);
        if fresh {
            eprintln!("icedwright: {test} explores with the random seed {seed}");
        }
        Ok(seed)
    }

    fn settings(&self) -> Settings {
        Settings {
            cases: self.cases,
            steps: self.steps.clone(),
            text: self.text.clone(),
            space: self.space.clone(),
        }
    }

    /// Replays the regressions file, then explores. Every case starts from a fresh harness.
    pub fn run(self) -> Result<ExploreReport, ExploreError> {
        let test = self.test_name()?;
        let seed = self.resolve_seed(&test)?;
        let launch = |tracing| driver(&self, tracing);
        let regressions = self.replay_regressions(&launch)?;
        let explored = runner::explore(&self.settings(), seed, &launch)?;
        match explored {
            Explored::Passed(stats) => Ok(ExploreReport {
                test,
                seed,
                cases: stats.cases,
                steps: stats.steps,
                skipped: stats.skipped,
                skips: stats.skips,
                ended_early: stats.ended_early,
                regressions,
            }),
            Explored::Failed {
                case,
                run,
                reason,
                stats,
            } => Err(failed(&test, seed, case, &run, &reason, stats)),
        }
    }

    fn replay_regressions(&self, launch: &Launch<'_>) -> Result<usize, ExploreError> {
        let Some(path) = &self.regressions else {
            return Ok(0);
        };
        let file = RegressionFile::read(path)?;
        for saved in &file.cases {
            let case = saved.case();
            let (run, _) = runner::replay(launch, &saved.actions, &case, &self.space)?;
            let Some(failure) = &run.failure else {
                continue;
            };
            let saved_case = SavedCase {
                actions: actions_of(&run),
                broke: failure.invariant.clone(),
                ..saved.clone()
            };
            return Err(ExploreError::Failed(Box::new(ExploreFailure {
                test: saved.test.clone(),
                invariant: failure.invariant.clone(),
                message: failure.message.clone(),
                seed: saved.seed,
                cases: 0,
                step: run.steps.len(),
                steps: lines(&run),
                saved_case: Some(saved_case),
                saved: None,
                regression: Some(path.clone()),
                unrepeatable: false,
            })));
        }
        Ok(file.cases.len())
    }
}

/// A fresh harness from the launch closure, its trace dropped unless `tracing` keeps it.
pub(crate) fn launch<P: TestProgram>(
    launch: &LaunchFn<P>,
    tracing: Tracing,
) -> icedwright::Result<Harness<P>> {
    let mut harness = launch()?;
    if tracing == Tracing::Dropped {
        harness.stop_tracing();
    }
    Ok(harness)
}

fn driver<P: TestProgram>(
    explore: &Explore<P>,
    tracing: Tracing,
) -> Result<Box<dyn Driver + '_>, icedwright::Error> {
    Ok(Box::new(HarnessDriver {
        harness: launch(&explore.launch, tracing)?,
        invariants: &explore.invariants,
        releasers: &explore.releasers,
        release_unnamed: explore.release_unnamed,
    }))
}

fn actions_of(run: &CaseRun) -> Vec<crate::action::Action> {
    run.steps.iter().map(|step| step.action.clone()).collect()
}

fn lines(run: &CaseRun) -> Vec<String> {
    run.steps
        .iter()
        .map(|step| match &step.skipped {
            Some(reason) => format!("{} (skipped: {reason})", step.action),
            None => step.action.to_string(),
        })
        .collect()
}

fn failed(
    test: &str,
    seed: Seed,
    case: Case,
    run: &CaseRun,
    reason: &str,
    stats: Stats,
) -> ExploreError {
    let (invariant, message, unrepeatable) = match &run.failure {
        Some(failure) => (failure.invariant.clone(), failure.message.clone(), false),
        None => ("an invariant".to_owned(), reason.to_owned(), true),
    };
    let saved_case = SavedCase {
        test: test.to_owned(),
        seed,
        broke: invariant.clone(),
        choices: case.choices,
        texts: case.texts,
        actions: actions_of(run),
    };
    let saved = Some(save(&saved_case));
    ExploreError::Failed(Box::new(ExploreFailure {
        test: test.to_owned(),
        invariant,
        message,
        seed,
        cases: stats.cases,
        step: run.steps.len(),
        steps: lines(run),
        saved_case: Some(saved_case),
        saved,
        regression: None,
        unrepeatable,
    }))
}
