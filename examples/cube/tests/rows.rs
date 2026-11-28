//! The 500-row virtual list: only the rows on screen are in the tree, and a row far down can
//! be scrolled to and clicked.

mod common;

use icedwright::prelude::*;
use icedwright::units::Vector;

/// A row is 32 px tall, so this brings row 480 near the top of the list. Wheel deltas follow
/// iced, where a negative `y` scrolls down.
const TO_ROW_480: f32 = -32.0 * 475.0;

// milestone: Tasks, fakes and iced-cube
#[test]
fn only_the_rows_on_screen_are_in_the_tree() -> icedwright::Result {
    let mut h = common::harness()?;
    common::show(&mut h, "Rows")?;
    let rows = get_by_role(role::List)
        .name("Rows")
        .get_by_role(role::ListItem);
    let attached = h.locate(&rows).count()?;
    assert!(
        (20..40).contains(&attached),
        "{attached} of {} rows are in the tree",
        cube::ROW_COUNT
    );
    expect(h.locate(rows.clone().name("Row 1"))).to_be_in_viewport()?;
    expect(h.locate(rows.name("Row 480"))).to_have_count(0)?;
    Ok(())
}

// milestone: Tasks, fakes and iced-cube
#[test]
fn row_480_can_be_scrolled_to_and_clicked() -> icedwright::Result {
    let mut h = common::harness()?;
    common::show(&mut h, "Rows")?;
    h.get_by_role(role::List)
        .name("Rows")
        .scroll(Logical(Vector::new(0.0, TO_ROW_480)))?;
    let row = get_by_role(role::List)
        .name("Rows")
        .get_by_role(role::ListItem)
        .name("Row 480");
    expect(h.locate(&row)).to_be_in_viewport()?;
    expect(h.get_by_role(role::ListItem).name("Row 1")).to_have_count(0)?;
    h.locate(&row).click()?;
    expect(h.get_by_text("Chosen: Row 480")).to_be_visible()?;
    Ok(())
}
