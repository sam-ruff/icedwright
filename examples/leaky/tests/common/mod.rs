//! Builds `leaky` with the sending end of its ticker channel kept by the test.

use std::sync::mpsc;

use iced::futures::channel::mpsc::{UnboundedSender, unbounded};
use icedwright::HarnessBuilder;
use icedwright::prelude::*;
use leaky::{Feeds, Leaky, Message};

/// The two feeds and the sending end of the ticker. The gate's sender is dropped, so
/// `Block` returns at once in these tests.
pub fn feeds() -> (Feeds, UnboundedSender<u64>) {
    let (ticks, receiver) = unbounded();
    let (_, gate) = mpsc::channel();
    (
        Feeds {
            ticks: receiver,
            gate,
        },
        ticks,
    )
}

/// A builder for the app, with the ticker's sending end.
pub fn builder() -> (
    HarnessBuilder<impl TestProgram<State = Leaky, Message = Message>>,
    UnboundedSender<u64>,
) {
    let (feeds, ticks) = feeds();
    (Harness::builder(leaky::program(feeds)), ticks)
}

/// The booted app, with the ticker's sending end.
pub fn harness() -> icedwright::Result<(
    Harness<impl TestProgram<State = Leaky, Message = Message>>,
    UnboundedSender<u64>,
)> {
    let (builder, ticks) = builder();
    Ok((builder.build()?, ticks))
}

/// An error for a test that found something other than what it expected.
pub fn unexpected(what: impl Into<String>) -> icedwright::Error {
    icedwright::Error::other(std::io::Error::other(what.into()))
}
