//! The ticker's channel is fed from a thread the harness does not own. Undeclared, idle
//! means idle: an `expect` on a value no task can produce reaches its deadline in one jump
//! of virtual time and fails, without waiting on the thread.

#![cfg(feature = "tokio")]

mod common;

use icedwright::prelude::*;

// --8<-- [start:undeclared]
// milestone: Tasks, fakes and iced-cube
#[test]
fn an_undeclared_ticker_ends_an_expect_idle() -> icedwright::Result {
    let (mut h, ticks) = common::harness()?;
    let sent = std::thread::spawn(move || ticks.unbounded_send(1).is_ok())
        .join()
        .map_err(|_| common::unexpected("the ticker thread panicked"))?;
    assert!(sent);
    h.settle()?;
    expect(h.get_by_text("Ticks: 1 (last 1)")).to_be_visible()?;
    let before = h.now();
    let error = match expect(h.get_by_text("Ticks: 2 (last 2)")).to_be_visible() {
        Ok(()) => return Err(common::unexpected("a tick nobody sent arrived")),
        Err(error) => error,
    };
    let report = error.to_string();
    assert!(report.contains("The app was idle"), "{report}");
    assert_eq!(h.now(), before + h.default_timeout());
    Ok(())
}
// --8<-- [end:undeclared]
