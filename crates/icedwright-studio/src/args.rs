//! Studio's command line: `trace <file>`, `attach [--socket <path>]`, `headed`,
//! `review [--out-dir <dir>]`, `coverage <file>`, or nothing.

use std::ffi::OsString;
use std::path::PathBuf;

use crate::studio::StartMode;

/// What the command line asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Args {
    /// Open studio in a mode.
    Start(StartMode),
    /// Print the usage.
    Help,
}

/// The usage text.
pub const USAGE: &str = "usage:
  icedwright-studio trace <file.iwtrace>   open a trace
  icedwright-studio attach [--socket <path>]   inspect and record a running app
  icedwright-studio headed   wait for headed tests to connect
  icedwright-studio review [--out-dir <dir>]   accept or reject pending snapshots
  icedwright-studio coverage <file.json>   show a coverage file or merged report
";

/// Parses the arguments after the program name.
pub fn parse(args: impl IntoIterator<Item = OsString>) -> Result<Args, String> {
    let mut args = args.into_iter();
    let Some(command) = args.next() else {
        return Ok(Args::Start(StartMode::Empty));
    };
    let rest: Vec<OsString> = args.collect();
    match command.to_str() {
        Some("trace") => match rest.as_slice() {
            [path] => Ok(Args::Start(StartMode::Trace(PathBuf::from(path)))),
            _ => Err("trace takes one file".to_owned()),
        },
        Some("attach") => match rest.as_slice() {
            [] => Ok(Args::Start(StartMode::Attach { socket: None })),
            [flag, path] if flag == "--socket" => Ok(Args::Start(StartMode::Attach {
                socket: Some(PathBuf::from(path)),
            })),
            _ => Err("attach takes only --socket <path>".to_owned()),
        },
        Some("headed") if rest.is_empty() => Ok(Args::Start(StartMode::Headed)),
        Some("review") => match rest.as_slice() {
            [] => Ok(Args::Start(StartMode::Review(None))),
            [flag, dir] if flag == "--out-dir" => {
                Ok(Args::Start(StartMode::Review(Some(PathBuf::from(dir)))))
            }
            _ => Err("review takes only --out-dir <dir>".to_owned()),
        },
        Some("coverage") => match rest.as_slice() {
            [path] => Ok(Args::Start(StartMode::Coverage(PathBuf::from(path)))),
            _ => Err("coverage takes one file".to_owned()),
        },
        Some("-h" | "--help" | "help") => Ok(Args::Help),
        _ => Err(format!("unknown command {}", command.to_string_lossy())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(args: &[&str]) -> Result<Args, String> {
        parse(args.iter().map(OsString::from))
    }

    #[test]
    fn each_mode_parses() {
        assert_eq!(parsed(&[]), Ok(Args::Start(StartMode::Empty)));
        assert_eq!(
            parsed(&["trace", "a.iwtrace"]),
            Ok(Args::Start(StartMode::Trace(PathBuf::from("a.iwtrace"))))
        );
        assert_eq!(
            parsed(&["attach"]),
            Ok(Args::Start(StartMode::Attach { socket: None }))
        );
        assert_eq!(
            parsed(&["attach", "--socket", "/run/a.sock"]),
            Ok(Args::Start(StartMode::Attach {
                socket: Some(PathBuf::from("/run/a.sock"))
            }))
        );
        assert_eq!(parsed(&["headed"]), Ok(Args::Start(StartMode::Headed)));
        assert_eq!(parsed(&["--help"]), Ok(Args::Help));
        assert_eq!(
            parsed(&["review"]),
            Ok(Args::Start(StartMode::Review(None)))
        );
        assert_eq!(
            parsed(&["review", "--out-dir", "out"]),
            Ok(Args::Start(StartMode::Review(Some(PathBuf::from("out")))))
        );
        assert_eq!(
            parsed(&["coverage", "coverage-merged.json"]),
            Ok(Args::Start(StartMode::Coverage(PathBuf::from(
                "coverage-merged.json"
            ))))
        );
    }

    #[test]
    fn mistakes_are_explained() {
        assert!(parsed(&["trace"]).is_err());
        assert!(parsed(&["attach", "--port", "1"]).is_err());
        assert!(parsed(&["headed", "x"]).is_err());
        assert!(parsed(&["review", "x"]).is_err());
        assert!(parsed(&["coverage"]).is_err());
        assert!(parsed(&["frobnicate"]).is_err_and(|e| e.contains("unknown command")));
    }
}
