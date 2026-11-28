//! Shared helpers for the `motion` suites.

#![allow(dead_code, reason = "each suite uses its own subset of these helpers")]

use icedwright::prelude::*;
use icedwright::{Draw, units};
use motion::{CHART_GROW, LoadDashboard, Message, Motion};

/// The window size every suite uses.
pub fn size() -> Logical<units::Size> {
    Logical(units::Size::new(1280.0, 820.0))
}

/// Frames every 10 ms, so the instants the tests name, such as 3.99 s, are frame boundaries.
/// tokio's timers have millisecond resolution, which a 60 Hz interval does not divide.
pub fn frame() -> VirtualDuration {
    VirtualDuration::from_millis(10)
}

/// The app at boot, drawing every frame so a widget that panics in `draw` fails at once.
pub fn harness() -> icedwright::Result<Harness<impl TestProgram<State = Motion, Message = Message>>>
{
    Harness::builder(motion::program())
        .size(size())
        .frame_interval(frame())
        .draw(Draw::EveryFrame)
        .build()
}

/// The app with the dashboard's load held, so the spinner stays up until the test answers.
pub fn holding_load()
-> icedwright::Result<Harness<impl TestProgram<State = Motion, Message = Message>>> {
    Harness::builder(motion::program())
        .size(size())
        .frame_interval(frame())
        .draw(Draw::EveryFrame)
        .tasks(|rules| {
            rules.hold::<LoadDashboard>();
        })
        .build()
}

/// The app once the chart has grown in, so no frame is due and nothing moves.
pub fn still() -> icedwright::Result<Harness<impl TestProgram<State = Motion, Message = Message>>> {
    let mut h = harness()?;
    h.advance(VirtualDuration::from(CHART_GROW))?;
    Ok(h)
}

/// How many frames the app has been sent.
pub fn frames<P: TestProgram<Message = Message>>(h: &Harness<P>) -> usize {
    h.messages()
        .iter()
        .filter(|record| matches!(record.message, Message::Frame(_)))
        .count()
}
