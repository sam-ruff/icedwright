//! Generated values: abstract choices, resolved against the live tree at each step, so every
//! choice vector runs against any state and shrinking never makes a sequence that cannot run.

use std::ops::RangeInclusive;

use proptest::collection::vec;
use proptest::prelude::*;
use proptest::sample::select;
use proptest::strategy::{NewTree, ValueTree};
use proptest::test_runner::TestRunner;
use serde::{Deserialize, Serialize};

/// The kind of action a choice asks for. Shrinking moves towards the first, `Click`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionKind {
    /// Click an interactive node.
    Click,
    /// Check or uncheck a checkable node, from its current state.
    Toggle,
    /// Fill an editable node.
    Fill,
    /// Pick an option of a selectable node.
    Choose,
    /// Set a ranged node's value.
    SetValue,
    /// Expand or collapse an expandable node, from its current state.
    Expand,
    /// Scroll a scrollable node.
    Scroll,
    /// Press one of the configured chords.
    Press,
    /// Move virtual time on.
    Advance,
    /// Release a held task.
    Release,
}

impl ActionKind {
    /// Every kind, in shrinking order.
    pub const ALL: &'static [ActionKind] = &[
        ActionKind::Click,
        ActionKind::Toggle,
        ActionKind::Fill,
        ActionKind::Choose,
        ActionKind::SetValue,
        ActionKind::Expand,
        ActionKind::Scroll,
        ActionKind::Press,
        ActionKind::Advance,
        ActionKind::Release,
    ];
}

/// One generated step. `target` picks among the kind's candidates, `target % len`, and
/// `arg` picks the text, option, value, delta or duration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Choice {
    /// What to do.
    pub kind: ActionKind,
    /// Which candidate.
    pub target: u32,
    /// The argument.
    pub arg: u64,
}

impl Choice {
    /// A choice.
    #[must_use]
    pub const fn new(kind: ActionKind, target: u32, arg: u64) -> Self {
        Self { kind, target, arg }
    }
}

/// One generated case: the choices, and the texts `Fill` picks from.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Case {
    /// The steps.
    pub choices: Vec<Choice>,
    /// The texts a fill picks from with its `arg`.
    pub texts: Vec<String>,
}

/// The texts a fill types when no `text` strategy is given.
pub(crate) const DEFAULT_TEXTS: &[&str] = &["", "a", "Garden plan", "  spaced  ", "Grüße", "0"];

/// The default text strategy: one of a few short, awkward strings.
pub(crate) fn default_text() -> BoxedStrategy<String> {
    select(DEFAULT_TEXTS)
        .prop_map(|text: &str| text.to_owned())
        .boxed()
}

/// How many smaller values an ordinal tries when it shrinks.
const SHRINK_TRIES: u32 = 64;

/// A number below `below` that shrinks by trying 0, 1, 2 and so on in turn.
///
/// Choices are read modulo the number of candidates, so a smaller value does not mean an
/// earlier candidate and binary search would skip the one that still fails. Trying values in
/// order finds the smallest that does, since every candidate list is far shorter than the
/// number of tries.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Ordinal {
    pub(crate) below: u32,
}

/// The value tree of an [`Ordinal`].
#[derive(Debug, Clone, Copy)]
pub(crate) struct OrdinalTree {
    /// The smallest value known to fail.
    failing: u32,
    current: u32,
    next: u32,
    limit: u32,
}

impl Strategy for Ordinal {
    type Tree = OrdinalTree;
    type Value = u32;

    fn new_tree(&self, runner: &mut TestRunner) -> NewTree<Self> {
        let value = (0..self.below.max(1)).new_tree(runner)?.current();
        Ok(OrdinalTree {
            failing: value,
            current: value,
            next: 0,
            limit: value.min(SHRINK_TRIES),
        })
    }
}

impl ValueTree for OrdinalTree {
    type Value = u32;

    fn current(&self) -> u32 {
        self.current
    }

    fn simplify(&mut self) -> bool {
        if self.current != self.failing {
            // Smaller values were tried first and passed, so this is the smallest.
            self.failing = self.current;
            self.limit = 0;
            return false;
        }
        self.try_next()
    }

    fn complicate(&mut self) -> bool {
        if self.try_next() {
            return true;
        }
        if self.current == self.failing {
            return false;
        }
        self.current = self.failing;
        true
    }
}

impl OrdinalTree {
    fn try_next(&mut self) -> bool {
        if self.next >= self.limit {
            return false;
        }
        self.current = self.next;
        self.next += 1;
        true
    }
}

/// Any single choice.
pub(crate) fn choice() -> impl Strategy<Value = Choice> {
    let kinds = u32::try_from(ActionKind::ALL.len()).unwrap_or(1);
    let wide = Ordinal {
        below: u32::from(u16::MAX),
    };
    (Ordinal { below: kinds }, wide, wide).prop_map(|(kind, target, arg)| Choice {
        kind: usize::try_from(kind)
            .ok()
            .and_then(|kind| ActionKind::ALL.get(kind))
            .copied()
            .unwrap_or(ActionKind::Click),
        target,
        arg: u64::from(arg),
    })
}

/// A case of `steps` choices and up to three texts.
pub(crate) fn case(
    steps: RangeInclusive<usize>,
    text: BoxedStrategy<String>,
) -> impl Strategy<Value = Case> {
    (vec(choice(), steps), vec(text, 1..=3)).prop_map(|(choices, texts)| Case { choices, texts })
}

#[cfg(test)]
mod tests {
    use proptest::strategy::ValueTree;
    use proptest::test_runner::{TestRng, TestRunner};

    use super::*;
    use crate::seeded::{self, seeded};

    fn sample(name: &str) -> Vec<Case> {
        let seed = icedwright::Seed::for_test(name);
        let rng = TestRng::from_seed(
            proptest::test_runner::RngAlgorithm::ChaCha,
            &seed.to_bytes(),
        );
        let mut runner = TestRunner::new_with_rng(seeded::config_for(seed), rng);
        let strategy = case(1..=30, default_text());
        (0..8)
            .filter_map(|_| strategy.new_tree(&mut runner).ok())
            .map(|tree| tree.current())
            .collect()
    }

    #[test]
    fn one_name_always_generates_the_same_cases() {
        let first = sample("explore::one_name");
        assert_eq!(first.len(), 8);
        assert_eq!(first, sample("explore::one_name"));
        assert_ne!(first, sample("explore::another_name"));
    }

    #[test]
    fn seeded_configs_generate_the_same_values() {
        let draw = || {
            let seed = icedwright::Seed::for_test("choice::seeded_configs");
            let mut runner = TestRunner::new(seeded::config_for(seed));
            choice()
                .new_tree(&mut runner)
                .map(|tree| tree.current())
                .ok()
        };
        assert!(draw().is_some());
        assert_eq!(draw(), draw());
    }

    #[test]
    fn choices_shrink_towards_the_first_click() {
        let mut runner = TestRunner::new(seeded("choice::shrink"));
        let Ok(mut tree) = choice().new_tree(&mut runner) else {
            panic!("no tree");
        };
        while tree.simplify() {}
        assert_eq!(tree.current(), Choice::new(ActionKind::Click, 0, 0));
    }

    #[test]
    fn ordinals_shrink_to_the_smallest_value_with_the_same_remainder() {
        // Pinned, ignoring ICEDWRIGHT_SEED: the test needs a failing value to be found.
        let seed = icedwright::Seed::for_test("choice::ordinals");
        let mut runner = TestRunner::new(seeded::config_for(seed));
        let result = runner.run(&Ordinal { below: 60_000 }, |value| {
            prop_assert_ne!(value % 3, 2);
            Ok(())
        });
        let Err(proptest::test_runner::TestError::Fail(_, value)) = result else {
            panic!("no value fails: {result:?}");
        };
        assert_eq!(value, 2);
    }

    #[test]
    fn cases_round_trip_through_json() {
        let case = Case {
            choices: vec![Choice::new(ActionKind::SetValue, 3, 9)],
            texts: vec!["a".to_owned()],
        };
        let json = serde_json::to_string(&case).unwrap();
        assert_eq!(
            json,
            r#"{"choices":[{"kind":"set_value","target":3,"arg":9}],"texts":["a"]}"#
        );
        assert_eq!(serde_json::from_str::<Case>(&json).unwrap(), case);
    }
}
