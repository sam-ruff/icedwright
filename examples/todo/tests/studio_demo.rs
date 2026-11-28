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
