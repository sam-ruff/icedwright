//! Actions: input a person would send, aimed at a widget once it can take it.
//!
//! Every action resolves its locator on a fresh tree, scrolls the node into view, waits in
//! virtual time until it is visible, stable, enabled and not covered, then sends iced the
//! events a person would, one batch per frame. iced counts clicks and times tooltip delays
//! with the real clock, so presses are kept at least 6 px apart in every frame a widget can
//! compare them in, multi-clicks are refused on widgets that count with iced's clock, and
//! the pointer never rests on a tooltip with a delay. Those refusals return at once.

mod devices;
mod engine;
mod error;
mod handle;
mod ops;
mod options;
mod pointer;
mod slider;
#[cfg(test)]
mod tests;

pub(crate) use devices::Devices;
pub use devices::{Ime, Keyboard, Mouse};
pub use error::{ActionError, ActionFailure, Blocker};
pub use handle::Done;
pub use icedwright_check::input::{ControlText, KeyboardLayout};
pub use icedwright_check::{ActionReport, ClickCount, ClickRefused, NotActionable};
pub use options::{Click, Drag, Hover, MouseClick, OptionMatch, Type};
