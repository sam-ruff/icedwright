//! The harness every `windows` suite starts from.

use iced::theme::Mode;
use icedwright::Draw;
use icedwright::prelude::*;
use windows::{Message, Windows};

/// The daemon booted with a light system theme.
pub fn harness() -> icedwright::Result<Harness<impl TestProgram<State = Windows, Message = Message>>>
{
    harness_in(Mode::Light)
}

// --8<-- [start:builder]
/// The daemon booted with the system theme in `mode`. Every frame is drawn, so a window
/// that fails to draw fails the step that showed it.
pub fn harness_in(
    mode: Mode,
) -> icedwright::Result<Harness<impl TestProgram<State = Windows, Message = Message>>> {
    Harness::builder(windows::program())
        .system_theme(mode)
        .draw(Draw::EveryFrame)
        .build()
}
// --8<-- [end:builder]
