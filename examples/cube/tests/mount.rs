//! Component tests: iced-cube's document tabs, tree and select, each mounted alone with its
//! state as props and typed on the component's own event.

// --8<-- [start:mount-imports]
use cube::Status;
use iced::Element;
use iced_cube::data::tree::{self, node};
use iced_cube::navigation::document_tabs::{self, document};
use iced_cube::select;
use icedwright::prelude::*;
use icedwright_probe::semantic;
// --8<-- [end:mount-imports]

// --8<-- [start:mount-from-fn]
// milestone: Audits and exploration
#[test]
fn a_tab_click_reaches_the_typed_log_and_activates_it() -> icedwright::Result {
    let mut m = Mount::from_fn(
        || document_tabs::State::new([document(10_u32, "Roadmap"), document(11, "Budget")]),
        |state| -> Element<'_, document_tabs::Event<u32>> {
            semantic(document_tabs::document_tabs(state).on_event(|event| event))
                .role(role::TabList)
                .name("Documents")
                .into()
        },
    )?
    .on_message(|state, event| {
        let _ = state.update(*event);
    });
    assert_eq!(m.state().active(), Some(10));
    // The strip reports each label twice in one place; the later copy is the one on top.
    m.get_by_role(role::TabList)
        .name("Documents")
        .get_by_text("Budget")
        .last()
        .click()?;
    m.expect_messages()
        .to_contain(document_tabs::Event::Activate(11))?;
    assert_eq!(m.state().active(), Some(11));
    Ok(())
}
// --8<-- [end:mount-from-fn]

// milestone: Audits and exploration
#[test]
fn a_tree_row_press_selects_it() -> icedwright::Result {
    let mut m = Mount::from_fn(
        || {
            tree::State::new([
                node(1_u32, "Projects").children([node(10, "Roadmap")]),
                node(3, "Readme"),
            ])
        },
        |state| -> Element<'_, tree::Event<u32>> {
            semantic(tree::tree(state).on_event(|event| event))
                .role(role::Tree)
                .name("Library")
                .into()
        },
    )?
    .on_message(|state, event| {
        let _ = state.update(event.clone());
    });
    m.get_by_text("Readme").click()?;
    let pressed = m
        .messages()
        .iter()
        .any(|record| matches!(record.message, tree::Event::Press(3, _)));
    assert!(pressed, "{:?}", m.messages());
    assert!(m.state().is_selected(3));
    assert!(!m.state().is_selected(1));
    Ok(())
}

// --8<-- [start:mount-new]
// milestone: Audits and exploration
#[test]
fn choosing_a_select_option_reaches_the_props() -> icedwright::Result {
    let mut m = Mount::new(Status::Draft, |status| -> Element<'_, Status> {
        semantic(select(&Status::ALL[..], Some(*status)).on_select(|chosen| chosen))
            .role(role::ComboBox)
            .name("Status")
            .value(status.to_string())
            .into()
    })?
    .on_message(|status, chosen| *status = *chosen);
    m.get_by_role(role::ComboBox).name("Status").click()?;
    m.get_by_widget_id("iced-cube-select-list")
        .get_by_text("Published")
        .click()?;
    m.expect_messages().to_contain(Status::Published)?;
    assert_eq!(*m.state(), Status::Published);
    expect(m.get_by_role(role::ComboBox).name("Status")).to_have_value("Published")?;
    Ok(())
}
// --8<-- [end:mount-new]
