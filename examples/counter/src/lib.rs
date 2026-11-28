//! iced's counter, with its two buttons annotated as buttons.

use iced::widget::{button, column, text};
use iced::{Center, Element};
use icedwright_probe::{Messages, role, semantic};

/// What the counter reacts to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Messages)]
pub enum Message {
    /// Adds one.
    Increment,
    /// Takes one away.
    Decrement,
}

/// The counter's state.
#[derive(Debug, Default)]
pub struct Counter {
    value: i64,
}

impl Counter {
    /// The current value.
    #[must_use]
    pub fn value(&self) -> i64 {
        self.value
    }

    /// Applies one message.
    pub fn update(&mut self, message: Message) {
        match message {
            Message::Increment => self.value += 1,
            Message::Decrement => self.value -= 1,
        }
    }

    // --8<-- [start:view]
    /// Draws the counter.
    pub fn view(&self) -> Element<'_, Message> {
        column![
            semantic(button("Increment").on_press(Message::Increment))
                .role(role::Button)
                .name("Increment"),
            text(self.value).size(50),
            semantic(button("Decrement").on_press(Message::Decrement))
                .role(role::Button)
                .name("Decrement"),
        ]
        .padding(20)
        .spacing(10)
        .align_x(Center)
        .into()
    }
    // --8<-- [end:view]
}

/// The counter as a program.
pub fn program()
-> iced::Application<impl iced::Program<State = Counter, Message = Message, Theme = iced::Theme>> {
    iced::application(Counter::default, Counter::update, Counter::view).title("Counter")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_at_zero() {
        assert_eq!(Counter::default().value(), 0);
    }

    #[test]
    fn increment_and_decrement_move_the_value() {
        let mut counter = Counter::default();
        counter.update(Message::Increment);
        counter.update(Message::Increment);
        counter.update(Message::Decrement);
        assert_eq!(counter.value(), 1);
    }

    #[test]
    fn decrement_goes_below_zero() {
        let mut counter = Counter::default();
        counter.update(Message::Decrement);
        assert_eq!(counter.value(), -1);
    }
}
