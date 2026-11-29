//! A trace to open in studio first: every kind of step studio marks. It types an item and
//! clicks Add with the mouse, types another and presses Enter, ticks the first with the
//! mouse, and expects the second. The trace is always written, under
//! `target/icedwright/traces/examples-todo/`. With `TODO_RUN_STUDIO_DEMO` set the expectation
//! looks for a misspelt item, so the run fails and the trace shows a failure as well:
//!
//! ```sh
//! TODO_RUN_STUDIO_DEMO=1 cargo test -p examples-todo --test studio_demo
//! cargo icedwright trace open target/icedwright/traces/examples-todo/the_studio_demo.iwtrace
//! ```

mod common;

use icedwright::prelude::*;
use icedwright_trace::{TraceConfig, TraceMode};
use todo::store::MemoryStore;
use todo::{Annotations, Ids};

const FAIL: &str = "TODO_RUN_STUDIO_DEMO";

// milestone: Traces and studio
#[test]
fn the_studio_demo() -> icedwright::Result {
    let wanted = if std::env::var_os(FAIL).is_some() {
        "Water the bean"
    } else {
        "Water the beans"
    };
    let mut ui = common::builder(MemoryStore::default(), Annotations::On)
        .trace(TraceConfig::new().mode(TraceMode::Always))
        .build()?;
    let mut field = ui.get_by_test_id(Ids::NewItem).into_role::<role::TextBox>();
    field.fill("Buy milk")?;
    ui.get_by_role(role::Button).name("Add").click()?;
    let mut field = ui.get_by_test_id(Ids::NewItem).into_role::<role::TextBox>();
    field.fill("Water the beans")?;
    field.press(chord!(Enter))?;
    ui.get_by_role(role::CheckBox).name("Buy milk").check()?;
    expect(ui.get_by_role(role::ListItem).name(wanted)).to_be_visible()?;
    Ok(())
}

// milestone: Traces and studio
#[test]
fn a_check_presses_the_box_not_the_middle_of_its_label() -> icedwright::Result {
    let mut ui = common::builder(MemoryStore::default(), Annotations::On).build()?;
    let mut field = ui.get_by_test_id(Ids::NewItem).into_role::<role::TextBox>();
    field.fill("Buy milk")?;
    field.press(chord!(Enter))?;
    let mut item = ui.get_by_role(role::CheckBox).name("Buy milk");
    let resolved = item.resolve()?;
    let bounds = resolved.node().map(|n| n.bounds);
    let point = item.check()?.report.point;
    let (Some(bounds), Some(Logical(point))) = (bounds, point) else {
        return Err(icedwright::Error::other(std::io::Error::other(
            "the check box or the point it was pressed at is missing",
        )));
    };
    assert!(bounds.width > 2.0 * bounds.height, "{bounds:?}");
    assert!(
        point.x >= bounds.x && point.x <= bounds.x + bounds.height,
        "{point:?} is not on the box at the start of {bounds:?}"
    );
    Ok(())
}
