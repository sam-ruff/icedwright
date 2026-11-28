//! The planted panic is three actions from boot: "Add", then "Undo" twice, clicked by hand.
//! `explore.rs` finds the same sequence by exploration.

mod common;

use std::panic::{AssertUnwindSafe, catch_unwind};

use faults::Faults;
use icedwright::prelude::*;

fn add_then_undo_twice(faults: Faults) -> icedwright::Result {
    let mut h = common::harness(faults)?;
    h.get_by_role(role::Button).name("Add").click()?;
    h.get_by_role(role::Button).name("Undo").click()?;
    h.get_by_role(role::Button)
        .name("Undo")
        .click_with(Click::new().timeout(VirtualDuration::from_millis(100)))?;
    Ok(())
}

// milestone: Audits and exploration
#[test]
fn add_then_undo_twice_reaches_the_planted_panic() {
    let unwound = catch_unwind(AssertUnwindSafe(|| add_then_undo_twice(Faults::UNDO_PANIC)));
    assert!(unwound.is_err(), "the third action panicked in update");
}

// milestone: Audits and exploration
#[test]
fn without_the_fault_a_second_undo_does_nothing() -> icedwright::Result {
    add_then_undo_twice(Faults::NONE)
}
