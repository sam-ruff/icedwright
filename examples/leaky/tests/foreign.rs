//! Ticks sent from a thread the harness does not own: a wake from that thread is not an
//! error, and the harness notes which task it woke.

#![cfg(feature = "tokio")]

mod common;

use icedwright::prelude::*;
use icedwright::{DiagnosticKind, Spawn};

// --8<-- [start:foreign-wake]
// milestone: Core
#[test]
fn a_tick_from_a_joined_thread_passes_with_a_foreign_wake_diagnostic() -> icedwright::Result {
    let (mut h, ticks) = common::harness()?;
    let sent = std::thread::spawn(move || ticks.unbounded_send(7).is_ok())
        .join()
        .map_err(|_| common::unexpected("the ticker thread panicked"))?;
    assert!(sent);
    h.settle()?;
    assert_eq!(h.state().last_tick(), Some(7));
    expect(h.get_by_text("Ticks: 1 (last 7)")).to_be_visible()?;
    let woken: Vec<_> = h
        .diagnostics()
        .iter()
        .filter_map(|diagnostic| match diagnostic.kind {
            DiagnosticKind::ForeignWake { task } => Some(task),
            _ => None,
        })
        .collect();
    let [task] = woken[..] else {
        return Err(common::unexpected(format!(
            "expected one foreign wake, found {:?}",
            h.diagnostics()
        )));
    };
    let tasks = h.tasks();
    let ticker = tasks.info(task)?;
    assert_eq!(ticker.spawn(), &Spawn::Boot);
    assert_eq!(ticker.foreign_wakes(), 1);
    Ok(())
}
// --8<-- [end:foreign-wake]
