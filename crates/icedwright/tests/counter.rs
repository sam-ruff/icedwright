//! A counter: boot, a click through `update`, `dispatch`, the typed message log, rendering.

mod common;

use iced::widget::{button, column, text};
use iced::{Element, Theme};
use icedwright::prelude::*;
use icedwright_probe::semantic;

#[derive(Debug, Clone, PartialEq)]
enum Message {
    Increment,
    Set(i64),
}

#[derive(Debug, Default)]
struct Counter {
    value: i64,
}

impl Counter {
    fn update(&mut self, message: Message) {
        match message {
            Message::Increment => self.value += 1,
            Message::Set(value) => self.value = value,
        }
    }

    fn view(&self) -> Element<'_, Message> {
        column![
            text(self.value.to_string()),
            semantic(button(text("+")).on_press(Message::Increment))
                .role(role::Button)
                .name("Increment"),
        ]
        .into()
    }
}

fn program()
-> iced::Application<impl iced::Program<State = Counter, Message = Message, Theme = Theme>> {
    iced::application(Counter::default, Counter::update, Counter::view)
}

fn harness() -> icedwright::Result<Harness<impl TestProgram<State = Counter, Message = Message>>> {
    Harness::new(program())
}

#[test]
fn boot_shows_the_initial_value() -> icedwright::Result {
    let mut h = harness()?;
    assert!(common::shows(&mut h, "0")?);
    assert_eq!(h.state().value, 0);
    assert!(h.messages().is_empty());
    Ok(())
}

#[test]
fn a_click_runs_update_and_the_next_tree_shows_it() -> icedwright::Result {
    let mut h = harness()?;
    common::click(h.get_by_role(role::Button).name("Increment"))?;
    assert!(common::shows(&mut h, "1")?);
    assert_eq!(h.state().value, 1);
    let window = h.focused().expect("the main window has focus");
    let record = h.messages().last().expect("one message");
    assert_eq!(record.message, Message::Increment);
    assert_eq!(record.debug, "Increment");
    assert_eq!(record.origin, MessageOrigin::Input(window));
    Ok(())
}

#[test]
fn a_dispatched_message_does_the_same() -> icedwright::Result {
    let mut h = harness()?;
    h.dispatch(Message::Set(41))?;
    h.dispatch(Message::Increment)?;
    assert!(common::shows(&mut h, "42")?);
    assert_eq!(h.state().value, 42);
    let messages: Vec<Message> = h.messages().iter().map(|r| r.message.clone()).collect();
    assert_eq!(messages, vec![Message::Set(41), Message::Increment]);
    assert!(h.messages().iter().all(|r| r.origin == MessageOrigin::Test));
    Ok(())
}

#[test]
fn settle_never_moves_virtual_time() -> icedwright::Result {
    let mut h = harness()?;
    let before = h.now();
    h.settle()?;
    h.dispatch(Message::Increment)?;
    assert_eq!(h.now(), before);
    Ok(())
}

#[test]
fn render_draws_the_window_at_its_physical_size() -> icedwright::Result {
    let mut h = harness()?;
    let window = h.focused().expect("the main window has focus");
    let frame = h.render(window)?;
    let size = frame.size().get();
    assert_eq!((size.width, size.height), (1024, 768));
    assert!(
        frame
            .rgba()
            .chunks(4)
            .any(|pixel| pixel != frame.rgba().get(..4).unwrap_or_default())
    );
    Ok(())
}

#[test]
fn a_resolved_handle_is_the_annotated_button() -> icedwright::Result {
    let mut h = harness()?;
    let resolved = h.get_by_role(role::Button).name("Increment").resolve()?;
    let node = resolved.node().expect("the node is in its tree");
    assert_eq!(node.name.as_deref(), Some("Increment"));
    assert!(
        h.get_by_role(role::Button)
            .name("Decrement")
            .resolve()
            .is_err()
    );
    Ok(())
}
