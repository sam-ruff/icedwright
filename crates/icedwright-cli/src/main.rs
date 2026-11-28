//! `cargo icedwright`, installed as the `cargo-icedwright` binary.

mod cli;
mod commands;
mod coverage;
mod error;
mod review;
mod system;

use std::process::ExitCode;

use icedwright::snapshot::review::pending_insta;

use crate::commands::{Deps, fs_pending};
use crate::system::{Env, ProcessLauncher, RealFs, StdTerminal};

fn main() -> ExitCode {
    let cli = match cli::parse(std::env::args_os().skip(1)) {
        Ok(cli) => cli,
        Err(error) => {
            let _ = error.print();
            return if error.use_stderr() {
                ExitCode::from(2)
            } else {
                ExitCode::SUCCESS
            };
        }
    };
    let env = Env::current();
    let mut term = StdTerminal;
    let insta = || pending_insta(std::path::Path::new("."));
    let mut deps = Deps {
        fs: &RealFs,
        launcher: &ProcessLauncher,
        term: &mut term,
        env: &env,
        pending: &fs_pending,
        insta_pending: &insta,
    };
    match commands::run(cli.command, &mut deps) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}
