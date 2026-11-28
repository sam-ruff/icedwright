//! What exploration reports: [`ExploreReport`] when it passed, [`ExploreFailure`] when a
//! sequence broke an invariant, and the saved and regression files.

use std::fmt;
use std::path::{Path, PathBuf};

use icedwright::Seed;
use serde::{Deserialize, Serialize};

use crate::action::Action;
use crate::choice::{Case, Choice};
use crate::error::ExploreError;

/// A passing exploration.
#[derive(Debug, Clone, PartialEq, Eq)]
#[must_use]
#[non_exhaustive]
pub struct ExploreReport {
    /// The test the seed came from.
    pub test: String,
    /// The seed.
    pub seed: Seed,
    /// Cases run.
    pub cases: u32,
    /// Steps run over every case.
    pub steps: u64,
    /// Steps skipped because the target was not actionable.
    pub skipped: u64,
    /// The first sixteen skipped steps, each with why.
    pub skips: Vec<String>,
    /// Cases that ended because nothing but time could move, which usually means the scope
    /// is wrong or the app has no annotations.
    pub ended_early: u32,
    /// Saved cases replayed from the regressions file first.
    pub regressions: usize,
}

impl fmt::Display for ExploreReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "explored {} cases, {} steps ({} skipped), seed {}",
            self.cases, self.steps, self.skipped, self.seed
        )?;
        if self.regressions > 0 {
            write!(f, ", after {} regressions", self.regressions)?;
        }
        if self.ended_early > 0 {
            write!(
                f,
                "; {} cases ended with nothing actionable on screen",
                self.ended_early
            )?;
        }
        Ok(())
    }
}

/// A sequence that broke an invariant, shrunk, with everything needed to replay it.
#[derive(Clone, PartialEq)]
#[non_exhaustive]
pub struct ExploreFailure {
    /// The test the seed came from.
    pub test: String,
    /// The invariant that broke.
    pub invariant: String,
    /// What was wrong.
    pub message: String,
    /// The seed.
    pub seed: Seed,
    /// Cases run up to and including the first failing one; zero for a regression.
    pub cases: u32,
    /// The step that broke it, from 1, or 0 for the state at launch.
    pub step: usize,
    /// Each step as a line, the way a test would write it.
    pub steps: Vec<String>,
    /// The case to save or replay, for exploration over the tree.
    pub saved_case: Option<SavedCase>,
    /// Where the case was written, or why it could not be.
    pub saved: Option<Result<PathBuf, String>>,
    /// The regressions file it came from, when it was a replay.
    pub regression: Option<PathBuf>,
    /// Running the shrunk case once more did not fail, so the app is not deterministic.
    pub unrepeatable: bool,
}

impl fmt::Debug for ExploreFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

impl fmt::Display for ExploreFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let total = self.steps.len();
        match &self.regression {
            Some(path) => write!(
                f,
                "a regression from {} broke {:?} at step {} of {total}",
                path.display(),
                self.invariant,
                self.step
            )?,
            None => write!(
                f,
                "exploration broke {:?} at step {} of {total}, after {} cases",
                self.invariant, self.step, self.cases
            )?,
        }
        writeln!(f, ": {}", self.message)?;
        writeln!(f, "seed {}", self.seed)?;
        writeln!(f)?;
        for line in &self.steps {
            writeln!(f, "  {line}")?;
        }
        if self.unrepeatable {
            writeln!(f)?;
            writeln!(
                f,
                "the shrunk case passed when run again, so the app does not behave the same way twice"
            )?;
        }
        if self.regression.is_none() {
            let name = self.test.rsplit("::").next().unwrap_or(&self.test);
            writeln!(f)?;
            write!(
                f,
                "replay with ICEDWRIGHT_SEED={} cargo test {name}",
                self.seed
            )?;
        }
        match &self.saved {
            Some(Ok(path)) => write!(f, "\nsaved to {}", path.display())?,
            Some(Err(reason)) => write!(f, "\nthe case could not be saved: {reason}")?,
            None => {}
        }
        Ok(())
    }
}

/// One failing case as saved: the seed, the choices and the concrete actions.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SavedCase {
    /// The test it came from.
    pub test: String,
    /// The seed, as `0x` and sixteen hex digits.
    #[serde(with = "seed_hex")]
    pub seed: Seed,
    /// The invariant it broke.
    pub broke: String,
    /// The choices, used when a selector no longer matches.
    pub choices: Vec<Choice>,
    /// The texts fills picked from.
    pub texts: Vec<String>,
    /// The actions, replayed by selector first.
    pub actions: Vec<Action>,
}

impl SavedCase {
    /// The generated case behind it.
    #[must_use]
    pub fn case(&self) -> Case {
        Case {
            choices: self.choices.clone(),
            texts: self.texts.clone(),
        }
    }
}

/// A file of saved cases. A saved failure is one of these with one case, so it can be copied
/// to a regressions file as it is.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RegressionFile {
    /// The format version, 1.
    pub version: u32,
    /// The cases, replayed in order.
    pub cases: Vec<SavedCase>,
}

impl RegressionFile {
    /// The current format version.
    pub const VERSION: u32 = 1;

    /// A file of these cases.
    #[must_use]
    pub fn new(cases: Vec<SavedCase>) -> Self {
        Self {
            version: Self::VERSION,
            cases,
        }
    }

    /// Reads a regressions file. A missing file has no cases.
    pub fn read(path: &Path) -> Result<Self, ExploreError> {
        let error = |reason: String| ExploreError::Regressions {
            path: path.to_path_buf(),
            reason,
        };
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Self::new(vec![])),
            Err(e) => return Err(error(e.to_string())),
        };
        let file: Self = serde_json::from_str(&text).map_err(|e| error(e.to_string()))?;
        if file.version != Self::VERSION {
            return Err(error(format!(
                "version {} is not {}",
                file.version,
                Self::VERSION
            )));
        }
        Ok(file)
    }

    /// The file as pretty JSON with a trailing newline.
    pub fn to_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(self).map(|json| json + "\n")
    }
}

mod seed_hex {
    use icedwright::Seed;
    use serde::de::Error as _;
    use serde::{Deserialize, Deserializer, Serializer};

    pub(super) fn serialize<S: Serializer>(seed: &Seed, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(seed)
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Seed, D::Error> {
        String::deserialize(deserializer)?
            .parse()
            .map_err(D::Error::custom)
    }
}

/// The output directory: `ICEDWRIGHT_OUT_DIR`, or `icedwright` in the target directory the
/// test binary was built into.
fn out_dir() -> Result<PathBuf, String> {
    let overrides = icedwright::EnvOverrides::from_env().map_err(|e| e.to_string())?;
    let dir = overrides
        .out_dir
        .clone()
        .unwrap_or_else(|| PathBuf::from("target/icedwright"));
    let Ok(under_target) = dir.strip_prefix("target") else {
        return Ok(dir);
    };
    let exe = std::env::current_exe().ok();
    let target = exe
        .as_deref()
        .and_then(Path::parent)
        .filter(|deps| deps.ends_with("deps"))
        .and_then(Path::parent)
        .and_then(Path::parent);
    Ok(match target {
        Some(target) => target.join(under_target),
        None => dir,
    })
}

/// Where a test's failing case is saved: `explore/` under the output directory, one
/// directory per `::` segment of the test path.
pub(crate) fn saved_path(dir: &Path, test: &str) -> PathBuf {
    let mut path = dir.join("explore");
    let mut segments: Vec<&str> = test.split("::").collect();
    let last = segments.pop().unwrap_or("explore");
    segments.into_iter().for_each(|segment| path.push(segment));
    path.push(format!("{last}.json"));
    path
}

/// Writes `case` as a one-case regressions file under the output directory.
pub(crate) fn save(case: &SavedCase) -> Result<PathBuf, String> {
    let path = saved_path(&out_dir()?, &case.test);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let json = RegressionFile::new(vec![case.clone()])
        .to_json()
        .map_err(|e| e.to_string())?;
    std::fs::write(&path, json).map_err(|e| e.to_string())?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use icedwright::Role;

    use super::*;
    use crate::action::Target;
    use crate::choice::ActionKind;

    fn saved() -> SavedCase {
        SavedCase {
            test: "planted::finds_it".to_owned(),
            seed: Seed::new(0x9f3a_51c2_e07b_4d18),
            broke: "the program does not panic".to_owned(),
            choices: vec![Choice::new(ActionKind::Click, 1, 0)],
            texts: vec![String::new()],
            actions: vec![Action::Click {
                target: Target {
                    selector: "role=button[name=\"B\"]".to_owned(),
                    role: Role::Button,
                },
            }],
        }
    }

    #[test]
    fn saved_cases_round_trip_with_a_hex_seed() {
        let file = RegressionFile::new(vec![saved()]);
        let json = file.to_json().unwrap();
        assert!(json.contains("\"seed\": \"0x9f3a51c2e07b4d18\""), "{json}");
        assert_eq!(serde_json::from_str::<RegressionFile>(&json).unwrap(), file);
    }

    #[test]
    fn saved_files_go_under_explore_by_test_path() {
        assert_eq!(
            saved_path(Path::new("/out"), "planted::finds_it"),
            PathBuf::from("/out/explore/planted/finds_it.json")
        );
    }

    #[test]
    fn a_missing_regressions_file_has_no_cases_and_a_bad_one_is_refused() {
        let missing = RegressionFile::read(Path::new("tests/regressions/none-such.json"));
        assert_eq!(missing.ok().map(|f| f.cases.len()), Some(0));
        let dir = std::env::temp_dir().join(format!("icedwright-explore-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("bad-version.json");
        std::fs::write(&path, r#"{"version":9,"cases":[]}"#).unwrap();
        let Err(error) = RegressionFile::read(&path) else {
            panic!("version 9 was read");
        };
        assert!(error.to_string().contains("version 9 is not 1"), "{error}");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_failure_prints_its_steps_seed_and_replay_line() {
        let failure = ExploreFailure {
            test: "planted::finds_it".to_owned(),
            invariant: "the program does not panic".to_owned(),
            message: "panicked: boom".to_owned(),
            seed: Seed::new(0x9f3a_51c2_e07b_4d18),
            cases: 41,
            step: 1,
            steps: vec!["click role=button[name=\"B\"]".to_owned()],
            saved_case: Some(saved()),
            saved: Some(Ok(PathBuf::from(
                "target/icedwright/explore/planted/finds_it.json",
            ))),
            regression: None,
            unrepeatable: false,
        };
        assert_eq!(
            failure.to_string(),
            "exploration broke \"the program does not panic\" at step 1 of 1, after 41 cases: panicked: boom\n\
             seed 0x9f3a51c2e07b4d18\n\
             \n  click role=button[name=\"B\"]\n\
             \nreplay with ICEDWRIGHT_SEED=0x9f3a51c2e07b4d18 cargo test finds_it\
             \nsaved to target/icedwright/explore/planted/finds_it.json"
        );
    }
}
