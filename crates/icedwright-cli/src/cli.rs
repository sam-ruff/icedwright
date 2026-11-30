//! The command line, parsed with clap.

use std::ffi::OsString;
use std::path::PathBuf;

use clap::{Args, Parser, Subcommand, ValueEnum};

/// `cargo icedwright`: read traces, run tests, review visual snapshots and show coverage from
/// a terminal or an agent, open traces in studio, and list audit rules.
#[derive(Debug, Parser, PartialEq)]
#[command(name = "cargo icedwright", bin_name = "cargo icedwright", version)]
pub struct Cli {
    /// What to do.
    #[command(subcommand)]
    pub command: Command,
}

/// Every command.
#[derive(Debug, Subcommand, PartialEq)]
pub enum Command {
    /// Accept or reject visual snapshots that changed or have no baseline.
    Review(ReviewArgs),
    /// Read traces, or open one in studio.
    #[command(subcommand)]
    Trace(TraceCommand),
    /// Open a trace in studio; the same as `trace open`.
    Open(OpenArgs),
    /// List and run the workspace's tests through cargo nextest.
    #[command(subcommand)]
    Tests(TestsCommand),
    /// Work with coverage files.
    #[command(subcommand)]
    Coverage(CoverageCommand),
    /// Accessibility audit rules.
    #[command(subcommand)]
    Audit(AuditCommand),
}

/// `review`.
#[derive(Debug, Args, PartialEq, Eq, Default)]
#[command(args_conflicts_with_subcommands = true)]
pub struct ReviewArgs {
    /// Only list them.
    #[command(subcommand)]
    pub command: Option<ReviewCommand>,
    /// Only snapshots whose test path contains this text.
    pub filter: Option<String>,
    /// Accept every listed snapshot without asking.
    #[arg(long, conflicts_with = "reject_all")]
    pub accept_all: bool,
    /// Reject every listed snapshot without asking.
    #[arg(long)]
    pub reject_all: bool,
    /// Review in studio instead of the terminal; studio lists every pending snapshot.
    #[arg(long, conflicts_with_all = ["accept_all", "reject_all", "filter"])]
    pub studio: bool,
    /// The output directory, instead of `ICEDWRIGHT_OUT_DIR` or `icedwright` under the target
    /// directory.
    #[arg(long)]
    pub out_dir: Option<PathBuf>,
}

/// `review ..`.
#[derive(Debug, Subcommand, PartialEq, Eq)]
pub enum ReviewCommand {
    /// List the pending visual snapshots without deciding anything.
    List(ReviewListArgs),
}

/// `review list`.
#[derive(Debug, Args, PartialEq, Eq, Default)]
pub struct ReviewListArgs {
    /// Only snapshots whose test path contains this text.
    pub filter: Option<String>,
    /// The output directory, instead of `ICEDWRIGHT_OUT_DIR` or `icedwright` under the target
    /// directory.
    #[arg(long)]
    pub out_dir: Option<PathBuf>,
    /// Print JSON instead of text.
    #[arg(long)]
    pub json: bool,
}

/// `trace ..`.
#[derive(Debug, Subcommand, PartialEq)]
pub enum TraceCommand {
    /// Open a trace in studio.
    Open(OpenArgs),
    /// Summarise a trace: its test, outcome, failure and every step.
    Show(ShowArgs),
    /// One step in full, or its tree, or one of its frames as a PNG.
    Step(StepArgs),
    /// The locators for the node at a point of a step's frame, as studio's picker suggests.
    Locate(LocateArgs),
    /// What a typed locator matches in a step's tree.
    Query(QueryArgs),
}

/// A trace to open.
#[derive(Debug, Args, PartialEq, Eq)]
pub struct OpenArgs {
    /// The `.iwtrace` file.
    pub trace: PathBuf,
}

/// `trace show`.
#[derive(Debug, Args, PartialEq, Eq)]
pub struct ShowArgs {
    /// The `.iwtrace` file.
    pub trace: PathBuf,
    /// Print JSON instead of text.
    #[arg(long)]
    pub json: bool,
}

/// Which frame of a step.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum FrameChoice {
    /// The frame before the step.
    Before,
    /// The frame before the step with what it acted on outlined and its point marked.
    Action,
    /// The frame once the step settled.
    After,
}

impl FrameChoice {
    /// The choice as typed.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            FrameChoice::Before => "before",
            FrameChoice::Action => "action",
            FrameChoice::After => "after",
        }
    }
}

/// `trace step`.
#[derive(Debug, Args, PartialEq, Eq)]
pub struct StepArgs {
    /// The `.iwtrace` file.
    pub trace: PathBuf,
    /// The step, counted from 1 as `trace show` numbers them.
    pub step: usize,
    /// Print the semantic tree once the step settled, as YAML.
    #[arg(long, conflicts_with = "frame")]
    pub tree: bool,
    /// With `--tree`, the tree before the step instead.
    #[arg(long, requires = "tree")]
    pub before: bool,
    /// Write this frame as a PNG to `--out` and print its path.
    #[arg(long, value_enum, requires = "out")]
    pub frame: Option<FrameChoice>,
    /// Where `--frame` writes.
    #[arg(long, requires = "frame")]
    pub out: Option<PathBuf>,
    /// Print JSON instead of text.
    #[arg(long)]
    pub json: bool,
}

/// A point in logical pixels, typed as `x,y`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct At {
    /// Across.
    pub x: f32,
    /// Down.
    pub y: f32,
}

impl std::str::FromStr for At {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        let wrong = || format!("{text:?} is not a point; write it as x,y such as 120,48");
        let (x, y) = text.split_once(',').ok_or_else(wrong)?;
        let x: f32 = x.trim().parse().map_err(|_| wrong())?;
        let y: f32 = y.trim().parse().map_err(|_| wrong())?;
        if !x.is_finite() || !y.is_finite() {
            return Err(wrong());
        }
        Ok(Self { x, y })
    }
}

/// `trace locate`.
#[derive(Debug, Args, PartialEq)]
pub struct LocateArgs {
    /// The `.iwtrace` file.
    pub trace: PathBuf,
    /// The step, counted from 1.
    pub step: usize,
    /// The point, in the logical pixels of the step's frame, as `x,y`.
    #[arg(long)]
    pub at: At,
    /// Look in the tree before the step instead of the one it left.
    #[arg(long)]
    pub before: bool,
    /// Print JSON instead of text.
    #[arg(long)]
    pub json: bool,
}

/// `trace query`.
#[derive(Debug, Args, PartialEq, Eq)]
pub struct QueryArgs {
    /// The `.iwtrace` file.
    pub trace: PathBuf,
    /// The step, counted from 1.
    pub step: usize,
    /// A selector, such as `role=button[name="Add"]`.
    pub locator: String,
    /// Look in the tree before the step instead of the one it left.
    #[arg(long)]
    pub before: bool,
    /// Print JSON instead of text.
    #[arg(long)]
    pub json: bool,
}

/// `tests ..`.
#[derive(Debug, Subcommand, PartialEq, Eq)]
pub enum TestsCommand {
    /// List every test nextest would run, leaving out ignored ones.
    List(TestsListArgs),
    /// Run the tests headless and say where their traces went.
    Run(TestsRunArgs),
}

/// `tests list`.
#[derive(Debug, Args, PartialEq, Eq, Default)]
pub struct TestsListArgs {
    /// Only tests whose binary and name contain this text.
    pub filter: Option<String>,
    /// Print JSON instead of text.
    #[arg(long)]
    pub json: bool,
}

/// When a test run writes traces.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum TraceChoice {
    /// Never.
    Off,
    /// For each failing test, the harness's default.
    OnFailure,
    /// For every test.
    Always,
}

impl TraceChoice {
    /// The value `ICEDWRIGHT_TRACE` takes for it.
    #[must_use]
    pub const fn value(self) -> &'static str {
        match self {
            TraceChoice::Off => "off",
            TraceChoice::OnFailure => "on-failure",
            TraceChoice::Always => "always",
        }
    }
}

/// `tests run`.
#[derive(Debug, Args, PartialEq, Eq, Default)]
pub struct TestsRunArgs {
    /// Only tests whose binary and name contain this text; every test when not given.
    pub filter: Option<String>,
    /// When traces are written, instead of the environment's `ICEDWRIGHT_TRACE`.
    #[arg(long, value_enum)]
    pub trace: Option<TraceChoice>,
    /// Print JSON once the run ends instead of text as it goes.
    #[arg(long)]
    pub json: bool,
}

/// `coverage ..`.
#[derive(Debug, Subcommand, PartialEq, Eq)]
pub enum CoverageCommand {
    /// Union every coverage file into one report and a Markdown summary.
    Merge(MergeArgs),
    /// What one coverage file or merged report says the tests exercised and missed.
    Show(CoverageShowArgs),
}

/// `coverage merge`.
#[derive(Debug, Args, PartialEq, Eq, Default)]
pub struct MergeArgs {
    /// Coverage files to merge; every `.json` under `<out>/coverage` when none are given.
    pub files: Vec<PathBuf>,
    /// The output directory, instead of `ICEDWRIGHT_OUT_DIR` or `icedwright` under the target
    /// directory.
    #[arg(long)]
    pub out_dir: Option<PathBuf>,
    /// Where the merged report goes, `<out>/coverage-merged.json` by default.
    #[arg(long)]
    pub output: Option<PathBuf>,
    /// Where the Markdown summary goes; printed when not given.
    #[arg(long)]
    pub summary: Option<PathBuf>,
}

/// `coverage show`.
#[derive(Debug, Args, PartialEq, Eq, Default)]
pub struct CoverageShowArgs {
    /// The coverage file; `<out>/coverage-merged.json` when not given.
    pub file: Option<PathBuf>,
    /// The output directory, instead of `ICEDWRIGHT_OUT_DIR` or `icedwright` under the target
    /// directory.
    #[arg(long)]
    pub out_dir: Option<PathBuf>,
    /// Print JSON instead of text.
    #[arg(long)]
    pub json: bool,
}

/// `audit ..`.
#[derive(Debug, Subcommand, PartialEq, Eq)]
pub enum AuditCommand {
    /// List every audit rule id with its level, WCAG criteria and summary.
    Rules,
}

/// Parses the arguments, without the program name. Cargo runs a subcommand as
/// `cargo-icedwright icedwright ..`, so a leading `icedwright` is skipped.
pub fn parse(args: impl IntoIterator<Item = OsString>) -> Result<Cli, clap::Error> {
    let mut args: Vec<OsString> = args.into_iter().collect();
    if args.first().is_some_and(|first| first == "icedwright") {
        args.remove(0);
    }
    Cli::try_parse_from(std::iter::once(OsString::from("cargo-icedwright")).chain(args))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(args: &[&str]) -> Result<Command, clap::Error> {
        parse(args.iter().map(OsString::from)).map(|cli| cli.command)
    }

    #[test]
    fn cargo_passes_the_subcommand_name_first() -> Result<(), clap::Error> {
        assert_eq!(
            parsed(&["icedwright", "audit", "rules"])?,
            Command::Audit(AuditCommand::Rules)
        );
        assert_eq!(
            parsed(&["audit", "rules"])?,
            Command::Audit(AuditCommand::Rules)
        );
        Ok(())
    }

    #[test]
    fn review_takes_a_filter_and_one_bulk_decision() -> Result<(), clap::Error> {
        assert_eq!(
            parsed(&["review", "reader_dark", "--accept-all"])?,
            Command::Review(ReviewArgs {
                filter: Some("reader_dark".to_owned()),
                accept_all: true,
                ..ReviewArgs::default()
            })
        );
        assert!(parsed(&["review", "--accept-all", "--reject-all"]).is_err());
        assert!(parsed(&["review", "--studio", "--reject-all"]).is_err());
        assert!(parsed(&["review", "reader_dark", "--studio"]).is_err());
        assert_eq!(
            parsed(&["review", "--studio", "--out-dir", "out"])?,
            Command::Review(ReviewArgs {
                studio: true,
                out_dir: Some(PathBuf::from("out")),
                ..ReviewArgs::default()
            })
        );
        Ok(())
    }

    #[test]
    fn review_list_is_its_own_command() -> Result<(), clap::Error> {
        assert_eq!(
            parsed(&["review", "list", "reader", "--json"])?,
            Command::Review(ReviewArgs {
                command: Some(ReviewCommand::List(ReviewListArgs {
                    filter: Some("reader".to_owned()),
                    json: true,
                    ..ReviewListArgs::default()
                })),
                ..ReviewArgs::default()
            })
        );
        assert!(parsed(&["review", "list", "--accept-all"]).is_err());
        Ok(())
    }

    #[test]
    fn open_is_trace_open() -> Result<(), clap::Error> {
        let path = PathBuf::from("a.iwtrace");
        assert_eq!(
            parsed(&["trace", "open", "a.iwtrace"])?,
            Command::Trace(TraceCommand::Open(OpenArgs {
                trace: path.clone()
            }))
        );
        assert_eq!(
            parsed(&["open", "a.iwtrace"])?,
            Command::Open(OpenArgs { trace: path })
        );
        assert!(parsed(&["trace", "open"]).is_err());
        Ok(())
    }

    #[test]
    fn a_step_prints_its_tree_or_writes_one_frame() -> Result<(), clap::Error> {
        assert_eq!(
            parsed(&[
                "trace",
                "step",
                "a.iwtrace",
                "3",
                "--frame",
                "action",
                "--out",
                "a.png"
            ])?,
            Command::Trace(TraceCommand::Step(StepArgs {
                trace: PathBuf::from("a.iwtrace"),
                step: 3,
                tree: false,
                before: false,
                frame: Some(FrameChoice::Action),
                out: Some(PathBuf::from("a.png")),
                json: false,
            }))
        );
        assert!(parsed(&["trace", "step", "a.iwtrace", "3", "--frame", "after"]).is_err());
        assert!(parsed(&["trace", "step", "a.iwtrace", "3", "--before"]).is_err());
        assert!(
            parsed(&[
                "trace",
                "step",
                "a.iwtrace",
                "3",
                "--tree",
                "--frame",
                "after"
            ])
            .is_err()
        );
        assert!(parsed(&["trace", "step", "a.iwtrace", "three"]).is_err());
        Ok(())
    }

    #[test]
    fn locate_takes_a_point_as_x_comma_y() -> Result<(), clap::Error> {
        let Command::Trace(TraceCommand::Locate(args)) =
            parsed(&["trace", "locate", "a.iwtrace", "2", "--at", "120.5, 48"])?
        else {
            panic!("not trace locate");
        };
        assert_eq!(args.at, At { x: 120.5, y: 48.0 });
        assert!(parsed(&["trace", "locate", "a.iwtrace", "2", "--at", "120"]).is_err());
        assert!(parsed(&["trace", "locate", "a.iwtrace", "2", "--at", "x,1"]).is_err());
        assert!(parsed(&["trace", "locate", "a.iwtrace", "2", "--at", "inf,1"]).is_err());
        Ok(())
    }

    #[test]
    fn tests_run_takes_a_filter_and_a_trace_mode() -> Result<(), clap::Error> {
        assert_eq!(
            parsed(&["tests", "run", "todo", "--trace", "always", "--json"])?,
            Command::Tests(TestsCommand::Run(TestsRunArgs {
                filter: Some("todo".to_owned()),
                trace: Some(TraceChoice::Always),
                json: true,
            }))
        );
        assert_eq!(
            parsed(&["tests", "list"])?,
            Command::Tests(TestsCommand::List(TestsListArgs::default()))
        );
        assert!(parsed(&["tests", "run", "--trace", "sometimes"]).is_err());
        Ok(())
    }

    #[test]
    fn coverage_merge_takes_files_and_destinations() -> Result<(), clap::Error> {
        assert_eq!(
            parsed(&[
                "coverage",
                "merge",
                "a.json",
                "b.json",
                "--summary",
                "summary.md"
            ])?,
            Command::Coverage(CoverageCommand::Merge(MergeArgs {
                files: vec![PathBuf::from("a.json"), PathBuf::from("b.json")],
                summary: Some(PathBuf::from("summary.md")),
                ..MergeArgs::default()
            }))
        );
        assert_eq!(
            parsed(&["coverage", "show", "--json"])?,
            Command::Coverage(CoverageCommand::Show(CoverageShowArgs {
                json: true,
                ..CoverageShowArgs::default()
            }))
        );
        Ok(())
    }

    #[test]
    fn an_unknown_command_is_an_error() {
        assert!(parsed(&["frobnicate"]).is_err());
        assert!(parsed(&[]).is_err());
    }
}
