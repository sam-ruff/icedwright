//! Where icedwright writes, worked out the same way for `cargo icedwright` and studio:
//! `ICEDWRIGHT_OUT_DIR`, else `icedwright` under the workspace's target directory, which is
//! `CARGO_TARGET_DIR`, else the one `cargo metadata` reports (it follows `build.target-dir`),
//! else `target`. Empty variables count as unset.

use std::ffi::OsString;
use std::path::PathBuf;
use std::process::{Command, Stdio};

/// The arguments [`CargoMetadata::metadata`] runs cargo with.
pub const METADATA_ARGS: [&str; 4] = ["metadata", "--format-version", "1", "--no-deps"];

/// Reads environment variables.
#[cfg_attr(test, mockall::automock)]
pub trait Vars {
    /// The variable's value, `None` when unset.
    fn var(&self, name: &str) -> Option<OsString>;
}

/// Asks cargo about the workspace.
#[cfg_attr(test, mockall::automock)]
pub trait CargoMetadata {
    /// What `cargo` run with [`METADATA_ARGS`] printed on stdout, `None` when it could not
    /// start or failed.
    fn metadata(&self) -> Option<Vec<u8>>;
}

/// The variable's value, `None` when unset or empty.
fn set(vars: &impl Vars, name: &str) -> Option<PathBuf> {
    vars.var(name)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

/// Where icedwright writes: `ICEDWRIGHT_OUT_DIR`, else `icedwright` under [`target_dir`].
/// Cargo runs only when the variable is unset.
#[must_use]
pub fn out_dir(vars: &impl Vars, cargo: &impl CargoMetadata) -> PathBuf {
    if let Some(dir) = set(vars, "ICEDWRIGHT_OUT_DIR") {
        return dir;
    }
    target_dir(vars, cargo).join("icedwright")
}

/// The workspace's target directory: `CARGO_TARGET_DIR`, else the one `cargo metadata`
/// reports, else `target`.
#[must_use]
pub fn target_dir(vars: &impl Vars, cargo: &impl CargoMetadata) -> PathBuf {
    if let Some(dir) = set(vars, "CARGO_TARGET_DIR") {
        return dir;
    }
    metadata_target_dir(cargo).unwrap_or_else(|| PathBuf::from("target"))
}

/// Where test runs write traces: `ICEDWRIGHT_TRACE_DIR`, else `traces` under the output
/// directory `out_dir` gives, which is only asked for when the variable is unset.
#[must_use]
pub fn traces_dir(vars: &impl Vars, out_dir: impl FnOnce() -> PathBuf) -> PathBuf {
    set(vars, "ICEDWRIGHT_TRACE_DIR").unwrap_or_else(|| out_dir().join("traces"))
}

#[derive(serde::Deserialize)]
struct Metadata {
    target_directory: PathBuf,
}

fn metadata_target_dir(cargo: &impl CargoMetadata) -> Option<PathBuf> {
    let stdout = cargo.metadata()?;
    let metadata: Metadata = serde_json::from_slice(&stdout).ok()?;
    Some(metadata.target_directory)
}

/// The output and trace directories, resolved once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutDirs {
    /// Where icedwright writes, as [`out_dir`] gives it.
    pub out: PathBuf,
    /// Where traces go, as [`traces_dir`] gives it.
    pub traces: PathBuf,
}

impl OutDirs {
    /// Both directories from `vars`, running cargo at most once.
    #[must_use]
    pub fn resolve(vars: &impl Vars, cargo: &impl CargoMetadata) -> Self {
        let out = out_dir(vars, cargo);
        let traces = traces_dir(vars, || out.clone());
        Self { out, traces }
    }
}

/// The process environment.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemEnv;

impl Vars for SystemEnv {
    fn var(&self, name: &str) -> Option<OsString> {
        std::env::var_os(name)
    }
}

/// Runs `CARGO` when cargo started this program, else the `cargo` on `PATH`, in the current
/// directory.
#[derive(Debug, Clone)]
pub struct SystemCargo {
    program: PathBuf,
}

impl SystemCargo {
    /// Cargo as `vars` name it.
    #[must_use]
    pub fn new(vars: &impl Vars) -> Self {
        Self {
            program: set(vars, "CARGO").unwrap_or_else(|| PathBuf::from("cargo")),
        }
    }
}

impl CargoMetadata for SystemCargo {
    fn metadata(&self) -> Option<Vec<u8>> {
        let output = Command::new(&self.program)
            .args(METADATA_ARGS)
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .ok()?;
        output.status.success().then_some(output.stdout)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vars(pairs: &'static [(&'static str, &'static str)]) -> MockVars {
        let mut vars = MockVars::new();
        vars.expect_var().returning(move |name| {
            pairs
                .iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| OsString::from(value))
        });
        vars
    }

    fn reporting(target_directory: &'static str) -> MockCargoMetadata {
        let mut cargo = MockCargoMetadata::new();
        cargo.expect_metadata().times(1).returning(move || {
            Some(
                format!(r#"{{"target_directory":"{target_directory}","packages":[]}}"#)
                    .into_bytes(),
            )
        });
        cargo
    }

    fn unused() -> MockCargoMetadata {
        let mut cargo = MockCargoMetadata::new();
        cargo.expect_metadata().never();
        cargo
    }

    #[test]
    fn icedwright_out_dir_wins_and_cargo_never_runs() {
        assert_eq!(
            out_dir(
                &vars(&[
                    ("ICEDWRIGHT_OUT_DIR", "/out"),
                    ("CARGO_TARGET_DIR", "/build")
                ]),
                &unused()
            ),
            PathBuf::from("/out")
        );
    }

    #[test]
    fn cargo_target_dir_comes_before_cargo_metadata() {
        assert_eq!(
            out_dir(&vars(&[("CARGO_TARGET_DIR", "/build")]), &unused()),
            PathBuf::from("/build/icedwright")
        );
    }

    #[test]
    fn without_variables_the_target_directory_is_the_one_cargo_reports() {
        assert_eq!(
            out_dir(&vars(&[]), &reporting("/ws/build")),
            PathBuf::from("/ws/build/icedwright")
        );
    }

    #[test]
    fn empty_variables_count_as_unset() {
        assert_eq!(
            out_dir(
                &vars(&[("ICEDWRIGHT_OUT_DIR", ""), ("CARGO_TARGET_DIR", "")]),
                &reporting("/ws/build")
            ),
            PathBuf::from("/ws/build/icedwright")
        );
        assert_eq!(
            traces_dir(&vars(&[("ICEDWRIGHT_TRACE_DIR", "")]), || PathBuf::from(
                "/out"
            )),
            PathBuf::from("/out/traces")
        );
    }

    #[test]
    fn the_target_dir_is_target_when_cargo_cannot_say() {
        let answers: [Option<&'static str>; 3] =
            [None, Some("not json"), Some(r#"{"packages":[]}"#)];
        for answer in answers {
            let mut cargo = MockCargoMetadata::new();
            cargo
                .expect_metadata()
                .times(1)
                .returning(move || answer.map(|text| text.as_bytes().to_vec()));
            assert_eq!(target_dir(&vars(&[]), &cargo), PathBuf::from("target"));
        }
    }

    #[test]
    fn the_trace_dir_variable_skips_the_output_directory() {
        let traces = traces_dir(&vars(&[("ICEDWRIGHT_TRACE_DIR", "/t")]), || {
            PathBuf::from("/never")
        });
        assert_eq!(traces, PathBuf::from("/t"));
    }

    #[test]
    fn resolving_both_runs_cargo_once() {
        assert_eq!(
            OutDirs::resolve(&vars(&[]), &reporting("/ws/build")),
            OutDirs {
                out: PathBuf::from("/ws/build/icedwright"),
                traces: PathBuf::from("/ws/build/icedwright/traces"),
            }
        );
        assert_eq!(
            OutDirs::resolve(&vars(&[("ICEDWRIGHT_TRACE_DIR", "/t")]), &reporting("/b")),
            OutDirs {
                out: PathBuf::from("/b/icedwright"),
                traces: PathBuf::from("/t"),
            }
        );
    }

    #[test]
    fn cargo_is_the_one_that_started_this_program() {
        assert_eq!(
            SystemCargo::new(&vars(&[("CARGO", "/opt/cargo")])).program,
            PathBuf::from("/opt/cargo")
        );
        assert_eq!(
            SystemCargo::new(&vars(&[("CARGO", "")])).program,
            PathBuf::from("cargo")
        );
    }
}
