//! Tooltips that open after 500 ms of real time. Whether one opens would depend on how fast
//! the machine is, so the harness never leaves the pointer resting on a trigger: hovering one
//! is refused, and after any settled turn that ends with the pointer on one it sends
//! `CursorLeft`. Each test repeats its steps in twenty fresh harnesses.

#![cfg(feature = "tokio")]

mod common;

use icedwright::prelude::*;
use icedwright::{ActionFailure, DiagnosticKind};

const RUNS: usize = 20;

fn tooltip_lefts(diagnostics: &[icedwright::Diagnostic]) -> usize {
    diagnostics
        .iter()
        .filter(|diagnostic| matches!(diagnostic.kind, DiagnosticKind::TooltipLeft { .. }))
        .count()
}

// --8<-- [start:hover-refused]
// milestone: Core
#[test]
fn hovering_the_help_button_is_refused_as_a_real_clock_tooltip() -> icedwright::Result {
    for _ in 0..RUNS {
        let (mut h, _ticks) = common::harness()?;
        let error = match h.get_by_role(role::Button).name("Help").hover() {
            Ok(_) => return Err(common::unexpected("hovering a delayed tooltip was allowed")),
            Err(error) => error,
        };
        let icedwright::Error::Action(action) = &error else {
            return Err(error);
        };
        assert!(
            matches!(action.reason, ActionFailure::RealClockTooltip { .. }),
            "{error}"
        );
        assert!(error.to_string().contains("real clock"), "{error}");
        h.advance(VirtualDuration::from_secs(1))?;
        expect(h.get_by_text("Help opens after 500 ms")).to_have_count(0)?;
    }
    Ok(())
}
// --8<-- [end:hover-refused]

// milestone: Core
#[test]
fn clicking_the_help_button_moves_the_pointer_off_it() -> icedwright::Result {
    for _ in 0..RUNS {
        let (mut h, _ticks) = common::harness()?;
        let done = h.get_by_role(role::Button).name("Help").click()?;
        assert!(done.report.cursor_left, "{:?}", done.report);
        assert_eq!(h.state().helped(), 1);
        h.advance(VirtualDuration::from_secs(1))?;
        expect(h.get_by_text("Help opens after 500 ms")).to_have_count(0)?;
    }
    Ok(())
}

// milestone: Core
#[test]
fn a_row_sliding_under_the_pointer_after_a_delete_never_shows_its_tooltip() -> icedwright::Result {
    for _ in 0..RUNS {
        let (mut h, _ticks) = common::harness()?;
        let done = h
            .get_by_role(role::ListItem)
            .name("Row 1")
            .get_by_role(role::Button)
            .name("Delete")
            .click()?;
        assert!(done.report.cursor_left, "{:?}", done.report);
        assert_eq!(h.state().rows(), [2, 3, 4, 5]);
        h.advance(VirtualDuration::from_secs(1))?;
        expect(h.get_by_text(TextMatch::contains("Deletes row"))).to_have_count(0)?;
    }
    Ok(())
}

// milestone: Core
#[test]
fn a_trigger_moved_under_the_resting_pointer_gets_cursor_left() -> icedwright::Result {
    for _ in 0..RUNS {
        let (mut h, _ticks) = common::harness()?;
        let done = h.get_by_role(role::Button).name("Block").hover()?;
        assert!(!done.report.cursor_left, "{:?}", done.report);
        assert_eq!(tooltip_lefts(h.diagnostics()), 0);
        h.dispatch(leaky::Message::Nudge)?;
        assert!(h.state().nudged());
        assert_eq!(tooltip_lefts(h.diagnostics()), 1, "{:?}", h.diagnostics());
        h.advance(VirtualDuration::from_secs(1))?;
        expect(h.get_by_text(TextMatch::contains("Deletes row"))).to_have_count(0)?;
    }
    Ok(())
}
