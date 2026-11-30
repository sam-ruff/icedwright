//! Built-in iced 0.14 widgets, mostly unannotated, behind a page picker.
//!
//! The widgets page shows every built-in widget as iced draws it. The forms page puts each
//! common control twice, plain and annotated, so a test can compare what inference gives with
//! what an annotation adds. The scrolling page nests scrollables, the clicks page holds a
//! text input and a counter button, and the steps page has focusable sliders whose steps sit
//! unevenly.

mod clicks;
mod forms;
mod scrolling;
mod showcase;
mod steps;

use std::fmt;

use iced::widget::{button, column, container, row};
use iced::{Element, Fill};
use icedwright_probe::{Messages, TestId, role, semantic};

pub use clicks::{Clicks, ClicksMessage};
pub use forms::{Controls, FormMessage, Size};
pub use scrolling::{INNER_ROWS, Offset, STRIP_ITEMS, Scrolling, ScrollingMessage};
pub use showcase::{Showcase, ShowcaseMessage};
pub use steps::{PLACES, Steps, StepsMessage};

/// The pages of the zoo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Page {
    /// Every built-in widget, unannotated.
    Widgets,
    /// Common controls, plain and annotated side by side.
    Forms,
    /// Nested, anchored and horizontal scrollables.
    Scrolling,
    /// A text input and a counter button.
    Clicks,
    /// Focusable sliders with unevenly placed steps.
    Steps,
}

impl Page {
    /// Every page, in picker order.
    pub const ALL: [Page; 5] = [
        Page::Widgets,
        Page::Forms,
        Page::Scrolling,
        Page::Clicks,
        Page::Steps,
    ];

    /// The page's name in the picker.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Page::Widgets => "Widgets",
            Page::Forms => "Forms",
            Page::Scrolling => "Scrolling",
            Page::Clicks => "Clicks",
            Page::Steps => "Steps",
        }
    }
}

impl fmt::Display for Page {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

/// Fruit for the pick lists and the combo box.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Fruit {
    /// An apple.
    Apple,
    /// A banana.
    Banana,
    /// A cherry.
    Cherry,
}

impl Fruit {
    /// Every fruit.
    pub const ALL: [Fruit; 3] = [Fruit::Apple, Fruit::Banana, Fruit::Cherry];
}

impl fmt::Display for Fruit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Fruit::Apple => "Apple",
            Fruit::Banana => "Banana",
            Fruit::Cherry => "Cherry",
        })
    }
}

/// Test ids for the zoo's landmarks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, TestId)]
pub enum Ids {
    /// The page picker.
    Pages,
    /// The column of plain controls on the forms page.
    Plain,
    /// The column of annotated controls on the forms page.
    Annotated,
    /// The outer scrollable on the scrolling page.
    Outer,
    /// The inner scrollable on the scrolling page.
    Inner,
    /// The log anchored to its end.
    Log,
    /// The horizontal strip.
    Strip,
}

/// Everything the zoo reacts to.
#[derive(Debug, Clone, Messages)]
pub enum Message {
    /// Switches page.
    Show(Page),
    /// Something on the widgets page.
    #[messages(nested)]
    Showcase(ShowcaseMessage),
    /// A plain control on the forms page.
    #[messages(nested)]
    Plain(FormMessage),
    /// An annotated control on the forms page.
    #[messages(nested)]
    Annotated(FormMessage),
    /// Something on the scrolling page.
    #[messages(nested)]
    Scrolling(ScrollingMessage),
    /// Something on the clicks page.
    #[messages(nested)]
    Clicks(ClicksMessage),
    /// Something on the steps page.
    #[messages(nested)]
    Steps(StepsMessage),
}

/// The zoo's state.
#[derive(Debug)]
pub struct Zoo {
    page: Page,
    showcase: Showcase,
    plain: Controls,
    annotated: Controls,
    scrolling: Scrolling,
    clicks: Clicks,
    steps: Steps,
}

impl Zoo {
    /// The zoo opened at `page`.
    #[must_use]
    pub fn new(page: Page) -> Self {
        Self {
            page,
            showcase: Showcase::new(),
            plain: Controls::default(),
            annotated: Controls::default(),
            scrolling: Scrolling::default(),
            clicks: Clicks::default(),
            steps: Steps::default(),
        }
    }

    /// The page on show.
    #[must_use]
    pub fn page(&self) -> Page {
        self.page
    }

    /// The widgets page's state.
    #[must_use]
    pub fn showcase(&self) -> &Showcase {
        &self.showcase
    }

    /// The plain controls on the forms page.
    #[must_use]
    pub fn plain(&self) -> &Controls {
        &self.plain
    }

    /// The annotated controls on the forms page.
    #[must_use]
    pub fn annotated(&self) -> &Controls {
        &self.annotated
    }

    /// The scrolling page's state.
    #[must_use]
    pub fn scrolling(&self) -> &Scrolling {
        &self.scrolling
    }

    /// The clicks page's state.
    #[must_use]
    pub fn clicks(&self) -> &Clicks {
        &self.clicks
    }

    /// The steps page's state.
    #[must_use]
    pub fn steps(&self) -> &Steps {
        &self.steps
    }

    /// Applies one message.
    pub fn update(&mut self, message: Message) {
        match message {
            Message::Show(page) => self.page = page,
            Message::Showcase(message) => self.showcase.update(message),
            Message::Plain(message) => self.plain.update(message),
            Message::Annotated(message) => self.annotated.update(message),
            Message::Scrolling(message) => self.scrolling.update(message),
            Message::Clicks(message) => self.clicks.update(message),
            Message::Steps(message) => self.steps.update(message),
        }
    }

    /// Draws the picker and the page on show.
    pub fn view(&self) -> Element<'_, Message> {
        let page = match self.page {
            Page::Widgets => self.showcase.view().map(Message::Showcase),
            Page::Forms => forms::view(&self.plain, &self.annotated),
            Page::Scrolling => self.scrolling.view().map(Message::Scrolling),
            Page::Clicks => self.clicks.view().map(Message::Clicks),
            Page::Steps => self.steps.view().map(Message::Steps),
        };
        column![self.picker(), container(page).width(Fill).height(Fill)]
            .spacing(12)
            .padding(12)
            .into()
    }

    fn picker(&self) -> Element<'_, Message> {
        let count = u32::try_from(Page::ALL.len()).unwrap_or(u32::MAX);
        let tabs = Page::ALL.into_iter().zip(1..).map(|(page, index)| {
            semantic(button(page.label()).on_press(Message::Show(page)))
                .role(role::Tab)
                .name(page.label())
                .selected(page == self.page)
                .position(index, count)
                .into()
        });
        semantic(row(tabs).spacing(6))
            .role(role::TabList)
            .name("Pages")
            .test_id(Ids::Pages)
            .into()
    }
}

/// The zoo as a program, opened at `page`.
pub fn program(
    page: Page,
) -> iced::Application<impl iced::Program<State = Zoo, Message = Message, Theme = iced::Theme>> {
    iced::application(move || Zoo::new(page), Zoo::update, Zoo::view).title("Widget zoo")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opens_at_the_page_it_was_given() {
        assert_eq!(Zoo::new(Page::Scrolling).page(), Page::Scrolling);
    }

    #[test]
    fn show_switches_page() {
        let mut zoo = Zoo::new(Page::Widgets);
        zoo.update(Message::Show(Page::Clicks));
        assert_eq!(zoo.page(), Page::Clicks);
    }

    #[test]
    fn plain_and_annotated_controls_keep_separate_state() {
        let mut zoo = Zoo::new(Page::Forms);
        zoo.update(Message::Plain(FormMessage::Check(true)));
        assert!(zoo.plain().checked());
        assert!(!zoo.annotated().checked());
    }

    #[test]
    fn page_labels_are_unique() {
        let mut labels: Vec<_> = Page::ALL.iter().map(|page| page.label()).collect();
        labels.dedup();
        assert_eq!(labels.len(), Page::ALL.len());
    }
}
