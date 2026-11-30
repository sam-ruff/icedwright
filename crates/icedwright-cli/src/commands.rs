//! Each command, wired to the traits in `system`.

use std::ffi::OsString;
use std::path::Path;

use icedwright::snapshot::review::{FsPendingStore, PendingStore};
use icedwright_audit::Rule;
use serde::Serialize;

use crate::cli::{
    AuditCommand, Command, CoverageCommand, CoverageShowArgs, LocateArgs, MergeArgs, QueryArgs,
    ReviewArgs, ReviewCommand, ReviewListArgs, ShowArgs, StepArgs, TestsCommand, TestsListArgs,
    TestsRunArgs, TraceCommand,
};
use crate::coverage::{self, MergePaths};
use crate::error::CliError;
use crate::nextest::{self, ListReport, RunOptions};
use crate::review::{self, Decision, ReviewOptions};
use crate::system::{Cargo, Env, Fs, Launcher, Terminal};
use crate::traces::{self, LocateReport, Opened, QueryReport, ShowReport, StepReport, TreeReport};

/// What the commands run against.
pub struct Deps<'a> {
    /// The file system.
    pub fs: &'a dyn Fs,
    /// Child processes.
    pub launcher: &'a dyn Launcher,
    /// Cargo, for the workspace's tests.
    pub cargo: &'a dyn Cargo,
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
        Command::Review(ReviewArgs {
            command: Some(ReviewCommand::List(args)),
            ..
        }) => review_list(&args, deps),
        Command::Review(args) => review_command(&args, deps),
        Command::Trace(TraceCommand::Open(args)) | Command::Open(args) => {
            open_trace(&args.trace, deps)
        }
        Command::Trace(TraceCommand::Show(args)) => trace_show(&args, deps),
        Command::Trace(TraceCommand::Step(args)) => trace_step(&args, deps),
        Command::Trace(TraceCommand::Locate(args)) => trace_locate(&args, deps),
        Command::Trace(TraceCommand::Query(args)) => trace_query(&args, deps),
        Command::Tests(TestsCommand::List(args)) => tests_list(&args, deps),
        Command::Tests(TestsCommand::Run(args)) => tests_run(&args, deps),
        Command::Coverage(CoverageCommand::Merge(args)) => merge_command(&args, deps),
        Command::Coverage(CoverageCommand::Show(args)) => coverage_show(&args, deps),
        Command::Audit(AuditCommand::Rules) => {
            deps.term.print(&audit_rules());
            Ok(())
        }
    }
}

/// Prints `report` as pretty JSON when `json` is set, or as `text` otherwise.
fn emit(
    term: &mut dyn Terminal,
    json: bool,
    report: &impl Serialize,
    text: impl FnOnce() -> String,
) -> Result<(), CliError> {
    if json {
        let mut out = serde_json::to_string_pretty(report)?;
        out.push('\n');
        term.print(&out);
        return Ok(());
    }
    term.print(&text());
    Ok(())
}

fn trace_show(args: &ShowArgs, deps: &mut Deps<'_>) -> Result<(), CliError> {
    let trace = Opened::read(deps.fs, &args.trace)?;
    let report = ShowReport::new(&trace);
    emit(deps.term, args.json, &report, || report.text())
}

fn trace_step(args: &StepArgs, deps: &mut Deps<'_>) -> Result<(), CliError> {
    let trace = Opened::read(deps.fs, &args.trace)?;
    if let (Some(choice), Some(out)) = (args.frame, &args.out) {
        let report = traces::write_frame(deps.fs, &trace, args.step, choice, out)?;
        return emit(deps.term, args.json, &report, || report.text());
    }
    if args.tree {
        let report = TreeReport::new(&trace, args.step, args.before)?;
        let step = trace.step(args.step)?;
        return emit(deps.term, args.json, &report, || report.text(step));
    }
    let report = StepReport::new(&trace, args.step)?;
    emit(deps.term, args.json, &report, || report.text())
}

fn trace_locate(args: &LocateArgs, deps: &mut Deps<'_>) -> Result<(), CliError> {
    let trace = Opened::read(deps.fs, &args.trace)?;
    let report = LocateReport::new(&trace, args.step, args.at, args.before)?;
    emit(deps.term, args.json, &report, || report.text())
}

fn trace_query(args: &QueryArgs, deps: &mut Deps<'_>) -> Result<(), CliError> {
    let trace = Opened::read(deps.fs, &args.trace)?;
    let report = QueryReport::new(&trace, args.step, &args.locator, args.before)?;
    emit(deps.term, args.json, &report, || report.text())?;
    match report.error {
        Some(reason) => Err(CliError::BadLocator {
            locator: report.locator,
            reason,
        }),
        None => Ok(()),
    }
}

fn tests_list(args: &TestsListArgs, deps: &mut Deps<'_>) -> Result<(), CliError> {
    let tests = nextest::matching(nextest::list(deps.cargo)?, args.filter.as_deref());
    let report = ListReport::new(&tests);
    emit(deps.term, args.json, &report, || report.text())
}

fn tests_run(args: &TestsRunArgs, deps: &mut Deps<'_>) -> Result<(), CliError> {
    let tests = match &args.filter {
        None => Vec::new(),
        Some(filter) => {
            let chosen = nextest::matching(nextest::list(deps.cargo)?, Some(filter));
            if chosen.is_empty() {
                return Err(CliError::NoTests(filter.clone()));
            }
            chosen
        }
    };
    let traces_dir = deps.env.traces_dir(deps.cargo);
    let options = RunOptions {
        tests: &tests,
        trace: args.trace,
        traces_dir: &traces_dir,
        stream: !args.json,
    };
    let report = nextest::run(deps.cargo, deps.fs, deps.term, &options)?;
    emit(deps.term, args.json, &report, || report.text())?;
    nextest::outcome(&report)
}

fn review_list(args: &ReviewListArgs, deps: &mut Deps<'_>) -> Result<(), CliError> {
    let out = args
        .out_dir
        .clone()
        .unwrap_or_else(|| deps.env.out_dir(deps.cargo));
    let store = (deps.pending)(&out);
    let report = review::ListReport::new(
        store.as_ref(),
        args.filter.as_deref(),
        &out.join("snapshots-failed"),
        (deps.insta_pending)()?,
    )?;
    emit(deps.term, args.json, &report, || report.text())
}

fn coverage_show(args: &CoverageShowArgs, deps: &mut Deps<'_>) -> Result<(), CliError> {
    let file = match &args.file {
        Some(file) => file.clone(),
        None => args
            .out_dir
            .clone()
            .unwrap_or_else(|| deps.env.out_dir(deps.cargo))
            .join("coverage-merged.json"),
    };
    let report = coverage::ShowReport::read(deps.fs, &file)?;
    emit(deps.term, args.json, &report, || report.text())
}

fn review_command(args: &ReviewArgs, deps: &mut Deps<'_>) -> Result<(), CliError> {
    let out = args
        .out_dir
        .clone()
        .unwrap_or_else(|| deps.env.out_dir(deps.cargo));
    if args.studio {
        let studio_args = [
            OsString::from("review"),
            OsString::from("--out-dir"),
            out.into_os_string(),
        ];
        return run_studio(&studio_args, deps);
    }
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
    run_studio(
        &[OsString::from("trace"), trace.as_os_str().to_owned()],
        deps,
    )
}

/// Runs studio with `args` and waits for it to close.
fn run_studio(args: &[OsString], deps: &Deps<'_>) -> Result<(), CliError> {
    let program = deps.env.studio();
    let code = deps
        .launcher
        .run(&program, args)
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
    let out = args
        .out_dir
        .clone()
        .unwrap_or_else(|| deps.env.out_dir(deps.cargo));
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
    use crate::system::{Captured, MockCargo, MockFs, MockLauncher, MockTerminal};

    struct Fixture {
        fs: MockFs,
        launcher: MockLauncher,
        cargo: MockCargo,
        term: MockTerminal,
        env: Env,
    }

    impl Fixture {
        fn new(env: &[(&str, &str)]) -> Self {
            Self {
                fs: MockFs::new(),
                launcher: MockLauncher::new(),
                cargo: MockCargo::new(),
                term: MockTerminal::new(),
                env: Env::from_vars(env.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))),
            }
        }

        /// A file system holding the fixture trace at every path.
        fn with_trace(mut self) -> Result<Self, CliError> {
            let bytes = icedwright_insight::fixture::trace_bytes()?;
            self.fs.expect_is_file().returning(|_| true);
            self.fs.expect_read().returning(move |_| Ok(bytes.clone()));
            Ok(self)
        }

        /// A terminal that keeps everything printed in `printed`.
        fn printing(mut self, printed: &std::sync::Arc<std::sync::Mutex<String>>) -> Self {
            let keep = std::sync::Arc::clone(printed);
            self.term.expect_print().returning(move |text| {
                if let Ok(mut all) = keep.lock() {
                    all.push_str(text);
                }
            });
            self
        }

        fn run(&mut self, command: Command) -> Result<(), CliError> {
            let pending = |_: &Path| -> Box<dyn PendingStore> {
                Box::new(FsPendingStore::new(Path::new("/nowhere")))
            };
            let insta = || Ok(0);
            let mut deps = Deps {
                fs: &self.fs,
                launcher: &self.launcher,
                cargo: &self.cargo,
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
    fn review_in_studio_opens_studio_on_the_output_directory() -> Result<(), CliError> {
        let mut f = Fixture::new(&[
            ("ICEDWRIGHT_STUDIO", "/opt/studio"),
            ("ICEDWRIGHT_OUT_DIR", "/out"),
        ]);
        f.launcher
            .expect_run()
            .with(
                eq(PathBuf::from("/opt/studio")),
                eq(vec![
                    OsString::from("review"),
                    OsString::from("--out-dir"),
                    OsString::from("/out"),
                ]),
            )
            .times(1)
            .returning(|_, _| Ok(0));
        f.run(Command::Review(ReviewArgs {
            studio: true,
            ..ReviewArgs::default()
        }))
    }

    #[test]
    fn review_with_nothing_pending_prints_the_header() -> Result<(), CliError> {
        let mut f = Fixture::new(&[("ICEDWRIGHT_OUT_DIR", "/nowhere")]);
        let root = Path::new("/nowhere").join("snapshots-failed");
        f.term
            .expect_print()
            .with(eq(format!(
                "0 changed visual snapshots in {}\n\n",
                root.display()
            )))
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

    fn printed() -> std::sync::Arc<std::sync::Mutex<String>> {
        std::sync::Arc::default()
    }

    fn text(printed: &std::sync::Arc<std::sync::Mutex<String>>) -> String {
        printed.lock().map(|p| p.clone()).unwrap_or_default()
    }

    fn show(json: bool) -> Command {
        Command::Trace(TraceCommand::Show(ShowArgs {
            trace: PathBuf::from("t.iwtrace"),
            json,
        }))
    }

    #[test]
    fn trace_show_prints_text_or_json() -> Result<(), CliError> {
        let out = printed();
        Fixture::new(&[])
            .with_trace()?
            .printing(&out)
            .run(show(false))?;
        assert!(text(&out).starts_with("trace       t.iwtrace\n"));
        let out = printed();
        Fixture::new(&[])
            .with_trace()?
            .printing(&out)
            .run(show(true))?;
        let json: serde_json::Value = serde_json::from_str(&text(&out))?;
        assert_eq!(json["schema"], traces::SHOW_SCHEMA);
        Ok(())
    }

    #[test]
    fn trace_step_picks_the_report_its_flags_ask_for() -> Result<(), CliError> {
        let step = |tree: bool| {
            Command::Trace(TraceCommand::Step(StepArgs {
                trace: PathBuf::from("t.iwtrace"),
                step: 2,
                tree,
                before: false,
                frame: None,
                out: None,
                json: true,
            }))
        };
        for (tree, schema) in [(false, traces::STEP_SCHEMA), (true, traces::TREE_SCHEMA)] {
            let out = printed();
            Fixture::new(&[])
                .with_trace()?
                .printing(&out)
                .run(step(tree))?;
            let json: serde_json::Value = serde_json::from_str(&text(&out))?;
            assert_eq!(json["schema"], schema);
        }
        let mut f = Fixture::new(&[]).with_trace()?;
        f.fs.expect_write_bytes().times(1).returning(|_, _| Ok(()));
        let out = printed();
        f.printing(&out)
            .run(Command::Trace(TraceCommand::Step(StepArgs {
                trace: PathBuf::from("t.iwtrace"),
                step: 1,
                tree: false,
                before: false,
                frame: Some(crate::cli::FrameChoice::Before),
                out: Some(PathBuf::from("before.png")),
                json: false,
            })))?;
        assert_eq!(text(&out), "before.png\n");
        Ok(())
    }

    #[test]
    fn a_step_past_the_end_is_an_error() -> Result<(), CliError> {
        let mut f = Fixture::new(&[]).with_trace()?;
        let result = f.run(Command::Trace(TraceCommand::Locate(LocateArgs {
            trace: PathBuf::from("t.iwtrace"),
            step: 9,
            at: crate::cli::At { x: 1.0, y: 1.0 },
            before: false,
            json: false,
        })));
        assert!(matches!(
            result,
            Err(CliError::NoSuchStep { step: 9, count: 3 })
        ));
        Ok(())
    }

    #[test]
    fn a_locator_that_does_not_parse_prints_why_and_exits_with_its_own_code() -> Result<(), CliError>
    {
        let out = printed();
        let result = Fixture::new(&[])
            .with_trace()?
            .printing(&out)
            .run(Command::Trace(TraceCommand::Query(QueryArgs {
                trace: PathBuf::from("t.iwtrace"),
                step: 2,
                locator: "role=nonsense".to_owned(),
                before: false,
                json: true,
            })));
        let error = result.err();
        assert_eq!(error.as_ref().map(CliError::exit_code), Some(4));
        let json: serde_json::Value = serde_json::from_str(&text(&out))?;
        assert!(json["error"].is_string());
        Ok(())
    }

    #[test]
    fn a_filter_that_matches_no_test_never_runs_nextest() {
        let mut f = Fixture::new(&[]);
        f.cargo.expect_output().returning(|_| {
            Ok(Captured {
                code: 0,
                stdout: br#"{"rust-suites":{"a":{"testcases":{"one":{}}}}}"#.to_vec(),
                stderr: String::new(),
            })
        });
        f.cargo.expect_stream().never();
        let result = f.run(Command::Tests(TestsCommand::Run(TestsRunArgs {
            filter: Some("nothing".to_owned()),
            ..TestsRunArgs::default()
        })));
        assert!(matches!(result, Err(CliError::NoTests(filter)) if filter == "nothing"));
    }

    #[test]
    fn tests_run_watches_the_trace_directory_the_environment_names() -> Result<(), CliError> {
        let mut f = Fixture::new(&[("ICEDWRIGHT_TRACE_DIR", "/traces")]);
        f.fs.expect_files_under()
            .with(eq(std::path::absolute("/traces")?), eq("iwtrace"))
            .times(2)
            .returning(|_, _| Ok(Vec::new()));
        f.cargo.expect_stream().times(1).returning(|_, _, _| Ok(0));
        let out = printed();
        f.printing(&out)
            .run(Command::Tests(TestsCommand::Run(TestsRunArgs::default())))?;
        assert!(text(&out).contains("0 passed, 0 failed\nno traces written\n"));
        Ok(())
    }

    #[test]
    fn coverage_show_reads_the_merged_report_by_default() {
        let mut f = Fixture::new(&[("ICEDWRIGHT_OUT_DIR", "/out")]);
        f.fs.expect_is_file()
            .with(eq(PathBuf::from("/out/coverage-merged.json")))
            .returning(|_| false);
        let result = f.run(Command::Coverage(CoverageCommand::Show(
            CoverageShowArgs::default(),
        )));
        assert!(
            matches!(result, Err(CliError::NotFound(path)) if path == Path::new("/out/coverage-merged.json"))
        );
    }

    fn metadata(target_directory: &str) -> Captured {
        Captured {
            code: 0,
            stdout: serde_json::json!({ "target_directory": target_directory, "packages": [] })
                .to_string()
                .into_bytes(),
            stderr: String::new(),
        }
    }

    #[test]
    fn the_default_out_dir_is_the_target_directory_cargo_reports() {
        let mut f = Fixture::new(&[]);
        f.cargo
            .expect_output()
            .withf(|args| args.first().is_some_and(|a| a == "metadata"))
            .times(1)
            .returning(|_| Ok(metadata("/ws/build")));
        f.fs.expect_is_file()
            .with(eq(PathBuf::from(
                "/ws/build/icedwright/coverage-merged.json",
            )))
            .returning(|_| false);
        let result = f.run(Command::Coverage(CoverageCommand::Show(
            CoverageShowArgs::default(),
        )));
        assert!(
            matches!(&result, Err(CliError::NotFound(path)) if path == Path::new("/ws/build/icedwright/coverage-merged.json")),
            "{result:?}"
        );
    }

    #[test]
    fn cargo_target_dir_wins_over_what_cargo_metadata_reports() {
        let mut f = Fixture::new(&[("CARGO_TARGET_DIR", "/env")]);
        f.cargo.expect_output().never();
        f.fs.expect_is_file().returning(|_| false);
        let result = f.run(Command::Coverage(CoverageCommand::Show(
            CoverageShowArgs::default(),
        )));
        assert!(
            matches!(&result, Err(CliError::NotFound(path)) if path == Path::new("/env/icedwright/coverage-merged.json")),
            "{result:?}"
        );
    }

    #[test]
    fn tests_run_watches_traces_under_the_target_directory_cargo_reports() -> Result<(), CliError> {
        let mut f = Fixture::new(&[]);
        f.cargo
            .expect_output()
            .withf(|args| args.first().is_some_and(|a| a == "metadata"))
            .returning(|_| Ok(metadata("/ws/build")));
        f.fs.expect_files_under()
            .with(
                eq(std::path::absolute("/ws/build/icedwright/traces")?),
                eq("iwtrace"),
            )
            .times(2)
            .returning(|_, _| Ok(Vec::new()));
        f.cargo.expect_stream().times(1).returning(|_, _, _| Ok(0));
        let out = printed();
        f.printing(&out)
            .run(Command::Tests(TestsCommand::Run(TestsRunArgs::default())))
    }

    #[test]
    fn review_list_decides_nothing() -> Result<(), CliError> {
        let out = printed();
        Fixture::new(&[("ICEDWRIGHT_OUT_DIR", "/nowhere")])
            .printing(&out)
            .run(Command::Review(ReviewArgs {
                command: Some(ReviewCommand::List(ReviewListArgs {
                    json: true,
                    ..ReviewListArgs::default()
                })),
                ..ReviewArgs::default()
            }))?;
        let json: serde_json::Value = serde_json::from_str(&text(&out))?;
        assert_eq!(json["count"], 0);
        assert_eq!(
            json["root"].as_str().map(Path::new),
            Some(Path::new("/nowhere/snapshots-failed"))
        );
        Ok(())
    }
}
