//! The command line, parsed with clap.

use std::ffi::OsString;
use std::path::PathBuf;

use clap::{Args, Parser, Subcommand};

/// `cargo icedwright`: review visual snapshots, merge coverage, open traces and list audit
/// rules.
#[derive(Debug, Parser, PartialEq, Eq)]
#[command(name = "cargo icedwright", bin_name = "cargo icedwright", version)]
pub struct Cli {
    /// What to do.
    #[command(subcommand)]
    pub command: Command,
}

/// Every command.
#[derive(Debug, Subcommand, PartialEq, Eq)]
pub enum Command {
    /// Accept or reject visual snapshots that changed or have no baseline.
    Review(ReviewArgs),
    /// Work with traces.
    #[command(subcommand)]
    Trace(TraceCommand),
    /// Open a trace in studio; the same as `trace open`.
    Open(OpenArgs),
    /// Work with coverage files.
    #[command(subcommand)]
    Coverage(CoverageCommand),
    /// Accessibility audit rules.
    #[command(subcommand)]
    Audit(AuditCommand),
}

/// `review`.
#[derive(Debug, Args, PartialEq, Eq, Default)]
pub struct ReviewArgs {
    /// Only snapshots whose test path contains this text.
    pub filter: Option<String>,
    /// Accept every listed snapshot without asking.
    #[arg(long, conflicts_with = "reject_all")]
    pub accept_all: bool,
    /// Reject every listed snapshot without asking.
    #[arg(long)]
    pub reject_all: bool,
    /// Review in studio instead of the terminal.
    #[arg(long, conflicts_with_all = ["accept_all", "reject_all"])]
    pub studio: bool,
    /// The output directory, instead of `ICEDWRIGHT_OUT_DIR` or `target/icedwright`.
    #[arg(long)]
    pub out_dir: Option<PathBuf>,
}

/// `trace ..`.
#[derive(Debug, Subcommand, PartialEq, Eq)]
pub enum TraceCommand {
    /// Open a trace in studio.
    Open(OpenArgs),
}

/// A trace to open.
#[derive(Debug, Args, PartialEq, Eq)]
pub struct OpenArgs {
    /// The `.iwtrace` file.
    pub trace: PathBuf,
}

/// `coverage ..`.
#[derive(Debug, Subcommand, PartialEq, Eq)]
pub enum CoverageCommand {
    /// Union every coverage file into one report and a Markdown summary.
    Merge(MergeArgs),
}

/// `coverage merge`.
#[derive(Debug, Args, PartialEq, Eq, Default)]
pub struct MergeArgs {
    /// Coverage files to merge; every `.json` under `<out>/coverage` when none are given.
    pub files: Vec<PathBuf>,
    /// The output directory, instead of `ICEDWRIGHT_OUT_DIR` or `target/icedwright`.
    #[arg(long)]
    pub out_dir: Option<PathBuf>,
    /// Where the merged report goes, `<out>/coverage-merged.json` by default.
    #[arg(long)]
    pub output: Option<PathBuf>,
    /// Where the Markdown summary goes; printed when not given.
    #[arg(long)]
    pub summary: Option<PathBuf>,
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
        Ok(())
    }

    #[test]
    fn an_unknown_command_is_an_error() {
        assert!(parsed(&["frobnicate"]).is_err());
        assert!(parsed(&[]).is_err());
    }
}
