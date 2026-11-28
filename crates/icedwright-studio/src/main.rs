//! The `icedwright-studio` binary.

use std::process::ExitCode;

use icedwright_studio::args::{self, Args, USAGE};
use icedwright_studio::{Appearance, Services};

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
    let appearance = std::env::var("ICEDWRIGHT_STUDIO_THEME")
        .ok()
        .and_then(|value| Appearance::parse(&value))
        .unwrap_or_default();
    match icedwright_studio::program(services, start, appearance)
        .window_size((1280.0, 800.0))
        .window(iced::window::Settings {
            size: iced::Size::new(1280.0, 800.0),
            min_size: Some(iced::Size::new(
                icedwright_studio::style::metric::MIN_WIDTH,
                icedwright_studio::style::metric::MIN_HEIGHT,
            )),
            ..iced::window::Settings::default()
        })
        .run()
    {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}
