//! The scrolling page: a click on a row inside two scrollables scrolls both, a wheel scroll
//! moves by exactly its delta, and a log anchored to its end stays there.

mod common;

use icedwright::prelude::*;
use icedwright::units::{Size, Vector};
use widget_zoo::{INNER_ROWS, Ids, Message, Offset, Page, Zoo};

/// A window short enough that the inner list's lower half is below the fold, so reaching its
/// last row needs the outer scrollable too.
fn short_window() -> icedwright::Result<Harness<impl TestProgram<State = Zoo, Message = Message>>> {
    Harness::builder(widget_zoo::program(Page::Scrolling))
        .size(Logical(Size::new(800.0, 300.0)))
        .build()
}

fn last_row() -> Locator {
    get_by_test_id(Ids::Inner).get_by_text(format!("Row {INNER_ROWS}"))
}

/// Clicks the inner list's last row and returns both offsets the app was told about.
fn click_the_last_row() -> icedwright::Result<(Option<Offset>, Option<Offset>)> {
    let mut h = short_window()?;
    h.locate(last_row()).click()?;
    assert_eq!(h.state().scrolling().pressed(), Some(INNER_ROWS));
    Ok((h.state().scrolling().outer(), h.state().scrolling().inner()))
}

/// Scrolls the strip by a fixed wheel delta and returns the offset the app was told about.
fn scroll_the_strip() -> icedwright::Result<Option<Offset>> {
    let mut h = common::harness(Page::Scrolling)?;
    h.get_by_test_id(Ids::Strip)
        .scroll(Logical(Vector::new(-120.0, 0.0)))?;
    Ok(h.state().scrolling().strip())
}

// milestone: Core
#[test]
fn clicking_the_last_inner_row_scrolls_both_scrollables() -> icedwright::Result {
    let mut h = short_window()?;
    expect(h.locate(last_row())).not().to_be_in_viewport()?;
    h.locate(last_row()).click()?;
    expect(h.locate(last_row())).to_be_in_viewport()?;
    let scrolling = h.state().scrolling();
    assert_eq!(scrolling.pressed(), Some(INNER_ROWS));
    let inner = scrolling.inner().map_or(0.0, |offset| offset.y);
    let outer = scrolling.outer().map_or(0.0, |offset| offset.y);
    assert!(
        inner > 0.0,
        "the inner list scrolled: {:?}",
        scrolling.inner()
    );
    assert!(outer > 0.0, "the page scrolled: {:?}", scrolling.outer());
    Ok(())
}

// milestone: Core
#[test]
fn a_wheel_scroll_moves_the_strip_by_its_delta() -> icedwright::Result {
    let strip = scroll_the_strip()?;
    assert_eq!(strip, Some(Offset { x: 120.0, y: 0.0 }));
    Ok(())
}

// milestone: Core
#[test]
fn clicking_and_scrolling_give_the_same_offsets_twice_in_one_process() -> icedwright::Result {
    let first = (click_the_last_row()?, scroll_the_strip()?);
    let second = (click_the_last_row()?, scroll_the_strip()?);
    assert_eq!(first, second);
    Ok(())
}

// --8<-- [start:scroll-into-view]
// milestone: Core
#[test]
fn scroll_into_view_brings_a_row_into_the_viewport() -> icedwright::Result {
    let mut h = common::harness(Page::Scrolling)?;
    let row = get_by_test_id(Ids::Inner).get_by_text("Row 30");
    expect(h.locate(&row)).not().to_be_in_viewport()?;
    h.locate(&row).scroll_into_view()?;
    expect(h.locate(&row)).to_be_in_viewport()?;
    Ok(())
}
// --8<-- [end:scroll-into-view]

// milestone: Core
#[test]
fn the_anchored_log_stays_at_its_end_after_a_line_is_added() -> icedwright::Result {
    let mut h = common::harness(Page::Scrolling)?;
    let log = get_by_test_id(Ids::Log);
    expect(h.locate(log.clone().get_by_text("Log line 20"))).to_be_in_viewport()?;
    expect(h.locate(log.clone().get_by_text("Log line 1")))
        .not()
        .to_be_in_viewport()?;
    h.get_by_text("Add log line").click()?;
    expect(h.locate(log.clone().get_by_text("Log line 21"))).to_be_in_viewport()?;
    expect(h.locate(log.get_by_text("Log line 20"))).to_be_in_viewport()?;
    Ok(())
}
