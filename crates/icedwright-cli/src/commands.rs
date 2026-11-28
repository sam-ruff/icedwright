//! Each command, wired to the traits in `system`.

use std::ffi::OsString;
use std::path::Path;

use icedwright::snapshot::review::{FsPendingStore, PendingStore};
use icedwright_audit::Rule;

use crate::cli::{AuditCommand, Command, CoverageCommand, MergeArgs, ReviewArgs, TraceCommand};
use crate::coverage::{self, MergePaths};
use crate::error::CliError;
use crate::review::{self, Decision, ReviewOptions};
use crate::system::{Env, Fs, Launcher, Terminal};

/// What the commands run against.
pub struct Deps<'a> {
    /// The file system.
    pub fs: &'a dyn Fs,
    /// Child processes.
    pub launcher: &'a dyn Launcher,
    /// The terminal.
    pub term: &'a mut dyn Terminal,
    /// The environment.
    pub env: &'a Env,
    /// The pending snapshot store for an output directory.
    pub pending: &'a dyn Fn(&Path) -> Box<dyn PendingStore>,
    /// How many insta snapshots wait under the current directory.
    pub insta_pending: &'a dyn Fn() -> std::io::Result<usize>,
}

impl std::fmt::Debug for Deps<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Deps")
            .field("env", self.env)
            .finish_non_exhaustive()
    }
}

/// The real pending snapshot store under `<out>/snapshots-failed`.
#[must_use]
pub fn fs_pending(out: &Path) -> Box<dyn PendingStore> {
    Box::new(FsPendingStore::new(out))
}

/// Runs one parsed command.
pub fn run(command: Command, deps: &mut Deps<'_>) -> Result<(), CliError> {
    match command {
        Command::Review(args) => review_command(&args, deps),
        Command::Trace(TraceCommand::Open(args)) | Command::Open(args) => {
            open_trace(&args.trace, deps)
        }
        Command::Coverage(CoverageCommand::Merge(args)) => merge_command(&args, deps),
        Command::Audit(AuditCommand::Rules) => {
            deps.term.print(&audit_rules());
            Ok(())
        }
    }
}

fn review_command(args: &ReviewArgs, deps: &mut Deps<'_>) -> Result<(), CliError> {
    if args.studio {
        return Err(CliError::NotBuilt(
            "studio's review mode is not built yet; review in the terminal without --studio",
        ));
    }
    let out = args.out_dir.clone().unwrap_or_else(|| deps.env.out_dir());
    let store = (deps.pending)(&out);
    let decision = match (args.accept_all, args.reject_all) {
        (true, _) => Decision::AcceptAll,
        (_, true) => Decision::RejectAll,
        _ => Decision::Ask,
    };
    let root = out.join("snapshots-failed");
    let options = ReviewOptions {
        filter: args.filter.as_deref(),
        decision,
        ci: deps.env.ci(),
        root: &root,
        insta_pending: (deps.insta_pending)()?,
    };
    let summary = review::run(store.as_ref(), deps.term, &options)?;
    if summary.failed > 0 {
        return Err(CliError::ReviewIncomplete(summary.failed));
    }
    Ok(())
}

/// Starts studio's trace viewer on `trace` and waits for it to close.
fn open_trace(trace: &Path, deps: &mut Deps<'_>) -> Result<(), CliError> {
    if !deps.fs.is_file(trace) {
        return Err(CliError::NotFound(trace.to_path_buf()));
    }
    let program = deps.env.studio();
    let args = [OsString::from("trace"), trace.as_os_str().to_owned()];
    let code = deps
        .launcher
        .run(&program, &args)
        .map_err(|source| CliError::StudioMissing {
            program: program.clone(),
            source,
        })?;
    if code != 0 {
        return Err(CliError::Studio(code));
    }
    Ok(())
}

fn merge_command(args: &MergeArgs, deps: &mut Deps<'_>) -> Result<(), CliError> {
    let out = args.out_dir.clone().unwrap_or_else(|| deps.env.out_dir());
    let paths = MergePaths {
        files: args.files.clone(),
        coverage_dir: out.join("coverage"),
        output: args
            .output
            .clone()
            .unwrap_or_else(|| out.join("coverage-merged.json")),
        summary: args.summary.clone(),
    };
    if let Some(text) = coverage::run(deps.fs, &paths)? {
        deps.term.print(&text);
    }
    deps.term.print(&format!(
        "merged coverage written to {}\n",
        paths.output.display()
    ));
    Ok(())
}

/// Every audit rule as a table: id, level, WCAG criteria and summary.
#[must_use]
pub fn audit_rules() -> String {
    let width = Rule::ALL
        .iter()
        .map(|rule| rule.info().id.len())
        .max()
        .unwrap_or(0);
    let mut out = String::new();
    for rule in Rule::ALL {
        let info = rule.info();
        out.push_str(&format!(
            "{:<width$}  {:<7}  {:<6}  {}\n",
            info.id,
            info.level.to_string(),
            info.criteria.join(", "),
            info.summary,
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use mockall::predicate::eq;

    use super::*;
    use crate::cli::OpenArgs;
    use crate::system::{MockFs, MockLauncher, MockTerminal};

    struct Fixture {
        fs: MockFs,
        launcher: MockLauncher,
        term: MockTerminal,
        env: Env,
    }

    impl Fixture {
        fn new(env: &[(&str, &str)]) -> Self {
            Self {
                fs: MockFs::new(),
                launcher: MockLauncher::new(),
                term: MockTerminal::new(),
                env: Env::from_vars(env.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))),
            }
        }

        fn run(&mut self, command: Command) -> Result<(), CliError> {
            let pending = |_: &Path| -> Box<dyn PendingStore> {
                Box::new(FsPendingStore::new(Path::new("/nowhere")))
            };
            let insta = || Ok(0);
            let mut deps = Deps {
                fs: &self.fs,
                launcher: &self.launcher,
                term: &mut self.term,
                env: &self.env,
                pending: &pending,
                insta_pending: &insta,
            };
            run(command, &mut deps)
        }
    }

    fn open(path: &str) -> Command {
        Command::Trace(TraceCommand::Open(OpenArgs {
            trace: PathBuf::from(path),
        }))
    }

    #[test]
    fn trace_open_starts_studio_on_the_trace() -> Result<(), CliError> {
        let mut f = Fixture::new(&[("ICEDWRIGHT_STUDIO", "/opt/studio")]);
        f.fs.expect_is_file().returning(|_| true);
        f.launcher
            .expect_run()
            .with(
                eq(PathBuf::from("/opt/studio")),
                eq(vec![OsString::from("trace"), OsString::from("t.iwtrace")]),
            )
            .times(1)
            .returning(|_, _| Ok(0));
        f.run(open("t.iwtrace"))
    }

    #[test]
    fn a_missing_trace_never_starts_studio() {
        let mut f = Fixture::new(&[]);
        f.fs.expect_is_file().returning(|_| false);
        f.launcher.expect_run().never();
        assert!(matches!(
            f.run(open("gone.iwtrace")),
            Err(CliError::NotFound(_))
        ));
    }

    #[test]
    fn studio_that_cannot_start_says_how_to_find_it() {
        let mut f = Fixture::new(&[]);
        f.fs.expect_is_file().returning(|_| true);
        f.launcher
            .expect_run()
            .returning(|_, _| Err(std::io::Error::from(std::io::ErrorKind::NotFound)));
        let error = f.run(open("t.iwtrace")).err().map(|e| e.to_string());
        assert!(
            error
                .as_deref()
                .is_some_and(|e| e.contains("ICEDWRIGHT_STUDIO")),
            "{error:?}"
        );
    }

    #[test]
    fn studio_failing_is_an_error() {
        let mut f = Fixture::new(&[]);
        f.fs.expect_is_file().returning(|_| true);
        f.launcher.expect_run().returning(|_, _| Ok(2));
        assert!(matches!(f.run(open("t.iwtrace")), Err(CliError::Studio(2))));
    }

    #[test]
    fn review_in_studio_is_refused_until_it_is_built() {
        let mut f = Fixture::new(&[]);
        let result = f.run(Command::Review(ReviewArgs {
            studio: true,
            ..ReviewArgs::default()
        }));
        assert!(matches!(result, Err(CliError::NotBuilt(_))));
    }

    #[test]
    fn review_with_nothing_pending_prints_the_header() -> Result<(), CliError> {
        let mut f = Fixture::new(&[("ICEDWRIGHT_OUT_DIR", "/nowhere")]);
        f.term
            .expect_print()
            .with(eq(
                "0 changed visual snapshots in /nowhere/snapshots-failed\n\n",
            ))
            .times(1)
            .return_const(());
        f.run(Command::Review(ReviewArgs::default()))
    }

    #[test]
    fn audit_rules_prints_every_rule_id() -> Result<(), CliError> {
        let mut f = Fixture::new(&[]);
        f.term
            .expect_print()
            .withf(|text| Rule::ALL.iter().all(|rule| text.contains(rule.info().id)))
            .times(1)
            .return_const(());
        f.run(Command::Audit(AuditCommand::Rules))
    }

    #[test]
    fn the_audit_rule_table_is_stable() {
        insta::assert_snapshot!(audit_rules());
    }
}
