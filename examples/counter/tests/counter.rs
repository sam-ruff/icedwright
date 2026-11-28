//! The counter through the harness: boot, clicks that run `update`, `dispatch` to seed state,
//! `state()` and the typed message log.

mod common;

use counter::Message;
use icedwright::prelude::*;

// milestone: Core
#[test]
fn boot_shows_the_initial_value() -> icedwright::Result {
    let mut h = common::harness()?;
    expect(h.get_by_text("0")).to_be_visible()?;
    assert_eq!(h.state().value(), 0);
    assert!(h.messages().is_empty());
    Ok(())
}

// --8<-- [start:click-twice]
// milestone: Core
#[test]
fn clicking_increment_twice_shows_two() -> icedwright::Result {
    let mut h = common::harness()?;
    let mut increment = h.get_by_role(role::Button).name("Increment");
    increment.click()?;
    increment.click()?;
    expect(h.get_by_text("2")).to_be_visible()?;
    assert_eq!(h.state().value(), 2);
    Ok(())
}
// --8<-- [end:click-twice]

// milestone: Core
#[test]
fn a_click_runs_update_and_the_next_tree_shows_it() -> icedwright::Result {
    let mut h = common::harness()?;
    h.get_by_role(role::Button).name("Decrement").click()?;
    let tree = h.tree()?;
    assert!(
        tree.iter()
            .any(|node| node.role == Role::Text && node.name.as_deref() == Some("-1")),
        "the tree after the click shows -1"
    );
    Ok(())
}

// --8<-- [start:dispatch]
// milestone: Core
#[test]
fn a_dispatched_message_before_the_first_action_seeds_the_state() -> icedwright::Result {
    let mut h = common::harness()?;
    h.dispatch(Message::Decrement)?;
    let mut increment = h.get_by_role(role::Button).name("Increment");
    increment.click()?;
    increment.click()?;
    expect(h.get_by_text("1")).to_be_visible()?;
    assert_eq!(h.state().value(), 1);
    Ok(())
}
// --8<-- [end:dispatch]

// --8<-- [start:message-log]
// milestone: Core
#[test]
fn the_message_log_holds_typed_messages_and_their_origin() -> icedwright::Result {
    let mut h = common::harness()?;
    h.dispatch(Message::Decrement)?;
    h.get_by_role(role::Button).name("Increment").click()?;
    let window = h.main_window()?.id();
    let log: Vec<(Message, MessageOrigin)> = h
        .messages()
        .iter()
        .map(|record| (record.message, record.origin))
        .collect();
    assert_eq!(
        log,
        [
            (Message::Decrement, MessageOrigin::Test),
            (Message::Increment, MessageOrigin::Input(window)),
        ]
    );
    h.expect_messages().to_contain(Message::Increment)?;
    Ok(())
}
// --8<-- [end:message-log]
