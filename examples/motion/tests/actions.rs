//! Actions against `motion`: a click on a moving target waits for it to be still.

mod common;

use icedwright::prelude::*;

// --8<-- [start:stable]
// milestone: Core
#[test]
fn a_click_on_the_sliding_panel_waits_for_it_to_be_still() -> icedwright::Result {
    let mut h = common::still()?;
    h.get_by_role(role::Button).name("Panel").click()?;
    h.next_frame()?;
    let offset = h.state().panel_offset();
    assert!(offset < 0.0, "the panel is still sliding, at {offset}");
    let done = h.get_by_role(role::Button).name("Panel action").click()?;
    assert!(done.report.frames_waited > 0, "{:?}", done.report);
    assert_eq!(h.state().panel_offset(), 0.0);
    assert_eq!(h.state().panel_actions(), 1);
    Ok(())
}
// --8<-- [end:stable]
