//! `cargo icedwright`, installed as the `cargo-icedwright` binary.
//!
//! It exits with 0 when the command did what it was asked, 1 when it could not, 2 when the
//! command line is wrong, 3 when `tests run` finished with a test failing, and 4 when
//! `trace query` was given a locator that does not parse.

mod cli;
mod commands;
mod coverage;
mod draw;
mod error;
mod nextest;
mod review;
mod system;
mod traces;

use std::process::ExitCode;

use icedwright::snapshot::review::pending_insta;

use crate::commands::{Deps, fs_pending};
use crate::system::{Env, ProcessCargo, ProcessLauncher, RealFs, StdTerminal};

/// The exit code of a command line clap refuses.
const USAGE: u8 = 2;

fn main() -> ExitCode {
    let cli = match cli::parse(std::env::args_os().skip(1)) {
        Ok(cli) => cli,
        Err(error) => {
            let _ = error.print();
            return if error.use_stderr() {
                ExitCode::from(USAGE)
            } else {
                ExitCode::SUCCESS
            };
        }
    };
    let env = Env::current();
    let mut term = StdTerminal;
    let cargo = ProcessCargo::new(&env);
    let insta = || pending_insta(std::path::Path::new("."));
    let mut deps = Deps {
        fs: &RealFs,
        launcher: &ProcessLauncher,
        cargo: &cargo,
        term: &mut term,
        env: &env,
        pending: &fs_pending,
        insta_pending: &insta,
    };
    match commands::run(cli.command, &mut deps) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::from(error.exit_code())
        }
    }
}
