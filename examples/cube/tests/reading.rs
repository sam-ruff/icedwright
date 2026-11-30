//! Selectable text on the reading page. With iced-cube's `icedwright` feature its selection
//! area counts clicks on the probe's clock, so a double click selects a word on every run.

mod common;

use icedwright::prelude::*;
use icedwright::units::Point;

// milestone: Upstream catch-up
#[test]
fn double_clicking_a_word_selects_it() -> icedwright::Result {
    let mut h = common::harness()?;
    common::show(&mut h, "Reading")?;
    expect(h.get_by_text("Selected: nothing")).to_be_visible()?;
    h.get_by_role(role::Document).name("Reading").click_with(
        Click::new()
            .count(ClickCount::Double)
            .position(Logical(Point::new(4.0, 8.0))),
    )?;
    expect(h.get_by_text("Selected: Double")).to_be_visible()?;
    Ok(())
}
