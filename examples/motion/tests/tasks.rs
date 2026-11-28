//! The spinner against a held named task: it shows while `LoadDashboard` is held and goes
//! when the test lets it run.

mod common;

use icedwright::prelude::*;
use motion::LoadDashboard;

// --8<-- [start:held-load]
// milestone: Core
#[test]
fn the_spinner_shows_while_the_load_is_held_and_goes_after_release() -> icedwright::Result {
    let mut h = common::holding_load()?;
    h.get_by_role(role::Button).name("Load").click()?;
    h.expect_tasks().to_have_held::<LoadDashboard>()?;
    expect(h.get_by_role(role::ProgressIndicator).name("Loading")).to_be_visible()?;
    h.advance(VirtualDuration::from_secs(2))?;
    expect(h.get_by_role(role::ProgressIndicator).name("Loading")).to_be_visible()?;
    h.tasks().release::<LoadDashboard>()?;
    expect(h.get_by_role(role::ProgressIndicator).name("Loading")).to_be_hidden()?;
    assert_eq!(h.state().figures(), [0.6, 0.35, 0.8, 0.5, 0.95]);
    Ok(())
}
// --8<-- [end:held-load]
