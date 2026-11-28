//! The `icedwright-studio` binary.

use std::process::ExitCode;

use icedwright_studio::Services;
use icedwright_studio::args::{self, Args, USAGE};

fn main() -> ExitCode {
    let start = match args::parse(std::env::args_os().skip(1)) {
        Ok(Args::Start(start)) => start,
        Ok(Args::Help) => {
            print!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        Err(error) => {
            eprintln!("error: {error}\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    let services = Services::real(std::env::var_os("XDG_RUNTIME_DIR").map(Into::into));
    match icedwright_studio::program(services, start)
        .window_size((1280.0, 800.0))
        .run()
    {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}
