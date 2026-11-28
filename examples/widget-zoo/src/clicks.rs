//! The clicks page: a text input and a counter button.

use iced::Element;
use iced::widget::{button, column, text, text_input};
use icedwright_probe::Messages;

/// What the clicks page reacts to.
#[derive(Debug, Clone, Messages)]
pub enum ClicksMessage {
    /// The input changed.
    Input(String),
    /// The counter button was clicked.
    Count,
}

/// The clicks page's state.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Clicks {
    input: String,
    count: u32,
}

impl Clicks {
    /// The input's value.
    #[must_use]
    pub fn input(&self) -> &str {
        &self.input
    }

    /// How many clicks the button has had.
    #[must_use]
    pub fn count(&self) -> u32 {
        self.count
    }

    pub(crate) fn update(&mut self, message: ClicksMessage) {
        match message {
            ClicksMessage::Input(value) => self.input = value,
            ClicksMessage::Count => self.count += 1,
        }
    }

    pub(crate) fn view(&self) -> Element<'_, ClicksMessage> {
        column![
            text_input("Type here", &self.input).on_input(ClicksMessage::Input),
            button("Count").on_press(ClicksMessage::Count),
            text(format!("Clicks: {}", self.count)),
        ]
        .spacing(12)
        .into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_count_adds_one() {
        let mut clicks = Clicks::default();
        for _ in 0..5 {
            clicks.update(ClicksMessage::Count);
        }
        assert_eq!(clicks.count(), 5);
    }

    #[test]
    fn input_replaces_the_value() {
        let mut clicks = Clicks::default();
        clicks.update(ClicksMessage::Input("a".to_owned()));
        clicks.update(ClicksMessage::Input("ab".to_owned()));
        assert_eq!(clicks.input(), "ab");
    }
}
