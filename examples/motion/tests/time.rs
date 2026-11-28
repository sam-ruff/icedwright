//! Virtual time against `motion`: the clock ticks, the sliding panel, the toast and the
//! spinner each move only as far as the test advances.

mod common;

use icedwright::prelude::*;

fn secs(secs: u64) -> VirtualDuration {
    VirtualDuration::from_secs(secs)
}

fn ms(ms: u64) -> VirtualDuration {
    VirtualDuration::from_millis(ms)
}

// --8<-- [start:ticks]
// milestone: Core
#[test]
fn the_clock_ticks_three_times_in_three_seconds_and_never_on_settle() -> icedwright::Result {
    let mut h = common::harness()?;
    h.settle()?;
    assert_eq!(h.state().ticks(), 0);
    h.advance(secs(3))?;
    assert_eq!(h.state().ticks(), 3);
    expect(h.get_by_test_id(motion::Ids::Clock)).to_have_text("00:00:03")?;
    h.settle()?;
    h.settle()?;
    assert_eq!(h.state().ticks(), 3);
    Ok(())
}
// --8<-- [end:ticks]

// milestone: Core
#[test]
fn the_sliding_panel_is_in_the_same_place_in_twenty_harnesses() -> icedwright::Result {
    let mut seen = Vec::new();
    for _ in 0..20 {
        let mut h = common::still()?;
        h.get_by_role(role::Button).name("Panel").click()?;
        h.advance(ms(150))?;
        let offset = h.state().panel_offset();
        let window = h.main_window()?.id();
        let frame = h.render(window)?;
        seen.push((offset, frame.into_rgba()));
    }
    let (offset, _) = &seen[0];
    assert!(*offset > -240.0 && *offset < 0.0, "mid-slide, at {offset}");
    assert!(
        seen.windows(2).all(|pair| pair[0] == pair[1]),
        "every harness drew the same frame"
    );
    Ok(())
}

// --8<-- [start:toast]
// milestone: Core
#[test]
fn the_toast_leaves_at_four_seconds_and_not_at_three_point_nine_nine() -> icedwright::Result {
    let mut h = common::still()?;
    h.get_by_role(role::Button).name("Notify").click()?;
    expect(h.get_by_role(role::Status).name("Saved")).to_be_visible()?;
    // The click's own frame is already out, so the toast's 4 s start at the next one.
    h.next_frame()?;
    h.advance(ms(3990))?;
    assert!(h.state().toast_shown());
    expect(h.get_by_role(role::Status).name("Saved")).to_be_visible()?;
    h.advance(ms(10))?;
    assert!(!h.state().toast_shown());
    expect(h.get_by_role(role::Status).name("Saved")).to_be_hidden()?;
    Ok(())
}
// --8<-- [end:toast]

// --8<-- [start:spinner]
// milestone: Core
#[test]
fn the_spinner_keeps_advance_stepping_frames_and_settle_returns_at_once() -> icedwright::Result {
    let mut h = common::holding_load()?;
    h.advance(VirtualDuration::from(motion::CHART_GROW))?;
    h.get_by_role(role::Button).name("Load").click()?;
    expect(h.get_by_role(role::ProgressIndicator).name("Loading")).to_be_visible()?;
    let before = h.now();
    let frames = common::frames(&h);
    h.settle()?;
    assert_eq!(h.now(), before);
    assert_eq!(common::frames(&h), frames);
    h.advance(secs(1))?;
    assert_eq!(common::frames(&h) - frames, 100);
    assert!(h.state().loading());
    Ok(())
}
// --8<-- [end:spinner]
