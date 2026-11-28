//! The scrolling page: a long list in a scrollable in another, a log anchored to its end and
//! a horizontal strip.

use iced::widget::scrollable::{Direction, Scrollbar, Viewport};
use iced::widget::{button, column, container, row, scrollable, text};
use iced::{Element, Fill};
use icedwright_probe::{Messages, test_id};

use crate::Ids;

/// Rows in the inner list.
pub const INNER_ROWS: usize = 40;

/// Items in the horizontal strip.
pub const STRIP_ITEMS: usize = 30;

/// Where a scrollable was last reported to be.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Offset {
    /// Pixels scrolled from the left.
    pub x: f32,
    /// Pixels scrolled from the top.
    pub y: f32,
}

impl From<Viewport> for Offset {
    fn from(viewport: Viewport) -> Self {
        let offset = viewport.absolute_offset();
        Self {
            x: offset.x,
            y: offset.y,
        }
    }
}

/// What the scrolling page reacts to.
#[derive(Debug, Clone, Messages)]
pub enum ScrollingMessage {
    /// A row of the inner list was pressed.
    RowPressed(usize),
    /// The outer scrollable moved.
    OuterScrolled(Viewport),
    /// The inner scrollable moved.
    InnerScrolled(Viewport),
    /// The strip moved.
    StripScrolled(Viewport),
    /// Adds a line to the log.
    AddLogLine,
}

/// The scrolling page's state.
#[derive(Debug, Clone, PartialEq)]
pub struct Scrolling {
    pressed: Option<usize>,
    outer: Option<Offset>,
    inner: Option<Offset>,
    strip: Option<Offset>,
    log: Vec<String>,
}

impl Default for Scrolling {
    fn default() -> Self {
        Self {
            pressed: None,
            outer: None,
            inner: None,
            strip: None,
            log: (1..=20).map(|n| format!("Log line {n}")).collect(),
        }
    }
}

impl Scrolling {
    /// The last inner row pressed, counted from 1.
    #[must_use]
    pub fn pressed(&self) -> Option<usize> {
        self.pressed
    }

    /// The outer scrollable's last reported offset.
    #[must_use]
    pub fn outer(&self) -> Option<Offset> {
        self.outer
    }

    /// The inner scrollable's last reported offset.
    #[must_use]
    pub fn inner(&self) -> Option<Offset> {
        self.inner
    }

    /// The strip's last reported offset.
    #[must_use]
    pub fn strip(&self) -> Option<Offset> {
        self.strip
    }

    /// The log's lines, oldest first.
    #[must_use]
    pub fn log(&self) -> &[String] {
        &self.log
    }

    pub(crate) fn update(&mut self, message: ScrollingMessage) {
        match message {
            ScrollingMessage::RowPressed(row) => self.pressed = Some(row),
            ScrollingMessage::OuterScrolled(viewport) => self.outer = Some(viewport.into()),
            ScrollingMessage::InnerScrolled(viewport) => self.inner = Some(viewport.into()),
            ScrollingMessage::StripScrolled(viewport) => self.strip = Some(viewport.into()),
            ScrollingMessage::AddLogLine => {
                let next = self.log.len() + 1;
                self.log.push(format!("Log line {next}"));
            }
        }
    }

    pub(crate) fn view(&self) -> Element<'_, ScrollingMessage> {
        let rows = (1..=INNER_ROWS).map(|n| {
            button(text(format!("Row {n}")))
                .on_press(ScrollingMessage::RowPressed(n))
                .width(Fill)
                .into()
        });
        let inner = scrollable(column(rows).spacing(4).padding(4))
            .on_scroll(ScrollingMessage::InnerScrolled)
            .height(240);

        let log =
            scrollable(column(self.log.iter().map(|line| text(line.as_str()).into())).spacing(2))
                .anchor_bottom()
                .height(160)
                .width(Fill);

        let strip_items = (1..=STRIP_ITEMS).map(|n| {
            container(text(format!("Item {n}")))
                .padding(8)
                .style(container::bordered_box)
                .into()
        });
        let strip = scrollable(row(strip_items).spacing(8).padding(4))
            .direction(Direction::Horizontal(Scrollbar::default()))
            .on_scroll(ScrollingMessage::StripScrolled)
            .width(Fill);

        let filler = (1..=12).map(|n| text(format!("Filler paragraph {n}")).into());

        let page = column![
            text("Nested list"),
            test_id(Ids::Inner, inner),
            text("Chat log"),
            test_id(Ids::Log, log),
            button("Add log line").on_press(ScrollingMessage::AddLogLine),
            text("Strip"),
            test_id(Ids::Strip, strip),
            column(filler).spacing(24),
        ]
        .spacing(12)
        .padding(4);

        test_id(
            Ids::Outer,
            scrollable(page)
                .on_scroll(ScrollingMessage::OuterScrolled)
                .height(Fill),
        )
        .into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_log_starts_with_twenty_lines() {
        let scrolling = Scrolling::default();
        assert_eq!(scrolling.log().len(), 20);
        assert_eq!(
            scrolling.log().last().map(String::as_str),
            Some("Log line 20")
        );
    }

    #[test]
    fn adding_a_log_line_appends_the_next_number() {
        let mut scrolling = Scrolling::default();
        scrolling.update(ScrollingMessage::AddLogLine);
        assert_eq!(
            scrolling.log().last().map(String::as_str),
            Some("Log line 21")
        );
    }

    #[test]
    fn pressing_a_row_remembers_it() {
        let mut scrolling = Scrolling::default();
        scrolling.update(ScrollingMessage::RowPressed(INNER_ROWS));
        assert_eq!(scrolling.pressed(), Some(INNER_ROWS));
    }

    #[test]
    fn no_offsets_until_something_scrolls() {
        let scrolling = Scrolling::default();
        assert_eq!(scrolling.outer(), None);
        assert_eq!(scrolling.inner(), None);
        assert_eq!(scrolling.strip(), None);
    }
}
