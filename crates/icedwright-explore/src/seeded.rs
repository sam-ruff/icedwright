//! Seeds: fixed from the test name in CI, replayed or drawn fresh only through
//! `ICEDWRIGHT_SEED`.

use std::hash::{BuildHasher, Hasher};

use icedwright::Seed;
use proptest::test_runner::{Config, RngAlgorithm, RngSeed, TestRng, TestRunner};

use crate::error::ExploreError;

/// The variable that overrides every seed.
pub const SEED_VARIABLE: &str = "ICEDWRIGHT_SEED";

/// What `ICEDWRIGHT_SEED` asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Setting {
    /// Not set: the seed comes from the test name.
    Named,
    /// A hex seed to replay.
    Fixed(Seed),
    /// A fresh seed, printed before the first case.
    Random,
}

impl Setting {
    /// Parses the variable's value, or `None` when it is not set.
    pub(crate) fn parse(value: Option<&str>) -> Result<Self, ExploreError> {
        let Some(value) = value else {
            return Ok(Self::Named);
        };
        if value == "random" {
            return Ok(Self::Random);
        }
        value
            .parse()
            .map(Self::Fixed)
            .map_err(|_| ExploreError::BadSeed {
                variable: SEED_VARIABLE,
                value: value.to_owned(),
            })
    }

    /// The variable in this process.
    pub(crate) fn from_env() -> Result<Self, ExploreError> {
        let value = std::env::var(SEED_VARIABLE).ok();
        Self::parse(value.as_deref())
    }

    /// The seed for `name` under this setting, and whether it was drawn fresh.
    pub(crate) fn seed_for(self, name: &str) -> (Seed, bool) {
        match self {
            Self::Named => (Seed::for_test(name), false),
            Self::Fixed(seed) => (seed, false),
            Self::Random => (random_seed(), true),
        }
    }
}

fn random_seed() -> Seed {
    Seed::new(std::hash::RandomState::new().build_hasher().finish())
}

/// A proptest config with its seed fixed from `name`, for any property test.
///
/// The seed is the FNV-1a hash of `name`, the same one exploration derives, so every run on
/// every machine generates the same cases. `ICEDWRIGHT_SEED=0x...` replays one seed and
/// `ICEDWRIGHT_SEED=random` draws a fresh one, which is printed. A malformed value is printed
/// and ignored, since a config cannot carry an error; exploration refuses it instead.
/// Failure persistence is off, because failures belong in checked-in regression cases.
///
/// ```
/// use icedwright_explore::seeded;
/// use proptest::prelude::*;
///
/// proptest! {
///     #![proptest_config(seeded("addition_commutes"))]
///     fn addition_commutes(a in 0..100u32, b in 0..100u32) {
///         prop_assert_eq!(a + b, b + a);
///     }
/// }
/// # addition_commutes();
/// ```
#[must_use]
pub fn seeded(name: &str) -> Config {
    let setting = Setting::from_env().unwrap_or_else(|error| {
        eprintln!("icedwright: {error}; {name} keeps the seed from its name");
        Setting::Named
    });
    let (seed, fresh) = setting.seed_for(name);
    if fresh {
        eprintln!("icedwright: {name} uses the random seed {seed}");
    }
    config_for(seed)
}

/// The config `seeded` builds for one seed.
pub(crate) fn config_for(seed: Seed) -> Config {
    Config {
        rng_seed: RngSeed::Fixed(seed.get()),
        failure_persistence: None,
        ..Config::default()
    }
}

/// How many shrinking steps exploration takes at most, each one a case from a fresh harness.
const MAX_SHRINK_ITERS: u32 = 2048;

/// proptest's runner for `cases` cases, on ChaCha seeded with `seed`.
pub(crate) fn runner(seed: Seed, cases: u32) -> TestRunner {
    let rng = TestRng::from_seed(RngAlgorithm::ChaCha, &seed.to_bytes());
    TestRunner::new_with_rng(
        Config {
            cases,
            max_shrink_iters: MAX_SHRINK_ITERS,
            ..crate::seeded::config_for(seed)
        },
        rng,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_always_gives_the_same_seed() {
        let (seed, fresh) = Setting::Named.seed_for("planted::finds_the_panic");
        assert!(!fresh);
        assert_eq!(seed, Seed::for_test("planted::finds_the_panic"));
        assert_ne!(seed, Setting::Named.seed_for("planted::other").0);
        assert_eq!(
            config_for(seed).rng_seed,
            RngSeed::Fixed(Seed::for_test("planted::finds_the_panic").get())
        );
    }

    #[test]
    fn the_variable_overrides_the_name() {
        assert_eq!(Setting::parse(None).ok(), Some(Setting::Named));
        let setting = Setting::parse(Some("0x2a")).ok();
        assert_eq!(setting, Some(Setting::Fixed(Seed::new(0x2a))));
        assert_eq!(
            Setting::Fixed(Seed::new(0x2a)).seed_for("any::name"),
            (Seed::new(0x2a), false)
        );
        assert_eq!(Setting::parse(Some("random")).ok(), Some(Setting::Random));
        assert!(Setting::Random.seed_for("any::name").1);
    }

    #[test]
    fn a_malformed_value_names_the_variable() {
        let Err(error) = Setting::parse(Some("soon")) else {
            panic!("soon parsed as a seed");
        };
        assert_eq!(
            error.to_string(),
            "ICEDWRIGHT_SEED=\"soon\" is not a seed; expected 0x followed by up to sixteen hex digits, or random"
        );
    }

    #[test]
    fn seeded_turns_persistence_off() {
        assert!(config_for(Seed::new(1)).failure_persistence.is_none());
    }
}
