//! A small app with one page per kind of widget the action and expectation tests drive.

#![allow(dead_code, reason = "each test file uses a different part of the zoo")]

use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};

use iced::widget::{
    Space, button, checkbox, column, container, mouse_area, pick_list, row, scrollable, slider,
    stack, text, text_input, toggler, tooltip,
};
use iced::{Element, Length, Subscription, Task, Theme};
use icedwright::prelude::*;
use icedwright_probe::{ClickClock, semantic};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Page {
    #[default]
    Forms,
    Scrolling,
    Overlay,
    Tooltips,
    Clicks,
    External,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Message {
    Pressed(&'static str),
    Title(String),
    Name(String),
    Done(bool),
    Ignored(bool),
    Power(bool),
    More,
    Fruit(&'static str),
    Colour(String),
    Volume(f64),
    Scrolled(&'static str, f32),
    Grab,
    DropOn(&'static str),
    Dropped(PathBuf),
    HideScrim,
    Fed(u32),
    Later,
}

#[derive(Debug, Default)]
pub struct Zoo {
    pub page: Page,
    pub presses: Vec<&'static str>,
    pub title: String,
    pub name: String,
    pub done: bool,
    pub power: bool,
    pub more: bool,
    pub fruit: Option<&'static str>,
    pub colour: Option<String>,
    pub volume: f64,
    pub scrolls: Vec<(&'static str, f32)>,
    pub grabbed: bool,
    pub dropped_on: Option<&'static str>,
    pub files: Vec<PathBuf>,
    pub scrim: bool,
    pub fed: Vec<u32>,
    pub later: bool,
    pub feed: Option<u64>,
}

pub const FRUITS: [&str; 3] = ["Apple", "Banana", "Cherry"];
pub const COLOURS: [&str; 2] = ["Red", "Green"];

impl Zoo {
    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Pressed(name) => self.presses.push(name),
            Message::Title(title) => self.title = title,
            Message::Name(name) => self.name = name,
            Message::Done(done) => self.done = done,
            Message::Ignored(_) | Message::Later => self.later = true,
            Message::Power(on) => self.power = on,
            Message::More => self.more = !self.more,
            Message::Fruit(fruit) => self.fruit = Some(fruit),
            Message::Colour(colour) => self.colour = Some(colour),
            Message::Volume(volume) => self.volume = volume,
            Message::Scrolled(which, y) => self.scrolls.push((which, y)),
            Message::Grab => self.grabbed = true,
            Message::DropOn(target) => {
                if self.grabbed {
                    self.dropped_on = Some(target);
                }
            }
            Message::Dropped(path) => self.files.push(path),
            Message::HideScrim => self.scrim = false,
            Message::Fed(value) => self.fed.push(value),
        }
        Task::none()
    }

    fn view(&self) -> Element<'_, Message> {
        match self.page {
            Page::Forms => self.forms(),
            Page::Scrolling => self.scrolling(),
            Page::Overlay => self.overlay(),
            Page::Tooltips => self.tooltips(),
            Page::Clicks => self.clicks(),
            Page::External => text(format!("fed {:?}", self.fed)).into(),
        }
    }

    fn forms(&self) -> Element<'_, Message> {
        let fruits = column(FRUITS.iter().map(|fruit| {
            semantic(button(text(*fruit)).on_press(Message::Fruit(fruit)))
                .role(role::ListOption)
                .name(*fruit)
                .selected(self.fruit == Some(*fruit))
                .into()
        }));
        column![
            semantic(button(text("Save")).on_press(Message::Pressed("save")))
                .role(role::Button)
                .name("Save")
                .disabled(false),
            semantic(button(text("Off")))
                .role(role::Button)
                .name("Off")
                .disabled(true),
            semantic(button(text("Plain")))
                .role(role::Button)
                .name("Plain"),
            semantic(text_input("Title", &self.title).on_input(Message::Title))
                .role(role::TextBox)
                .name("Title")
                .value(self.title.as_str()),
            semantic(text_input("Locked", "fixed"))
                .role(role::TextBox)
                .name("Locked"),
            semantic(checkbox(self.done).label("Done").on_toggle(Message::Done))
                .role(role::CheckBox)
                .name("Done")
                .checked(self.done),
            semantic(checkbox(false).label("Stuck").on_toggle(Message::Ignored))
                .role(role::CheckBox)
                .name("Stuck")
                .checked(false),
            semantic(checkbox(false).label("Unknown").on_toggle(Message::Ignored))
                .role(role::CheckBox)
                .name("Unknown"),
            semantic(toggler(self.power).on_toggle(Message::Power))
                .role(role::ToggleButton)
                .name("Power")
                .pressed(self.power),
            semantic(button(text("More")).on_press(Message::More))
                .role(role::Button)
                .name("More")
                .expanded(self.more),
            semantic(fruits).role(role::ListBox).name("Fruit"),
            semantic(pick_list(
                COLOURS.map(str::to_owned),
                self.colour.clone(),
                Message::Colour
            ))
            .role(role::ComboBox)
            .name("Colour"),
            semantic(slider(0.0..=100.0, self.volume, Message::Volume).step(1.0))
                .role(role::Slider)
                .name("Volume")
                .range(self.volume, 0.0..=100.0),
            row![
                mouse_area(
                    semantic(container(text("Card")).width(80).height(40))
                        .role(role::ListItem)
                        .name("Card")
                )
                .on_press(Message::Grab),
                Space::new().width(100),
                mouse_area(
                    semantic(container(text("Bin")).width(80).height(40))
                        .role(role::Region)
                        .name("Bin")
                )
                .on_release(Message::DropOn("Bin")),
            ],
            text(format!("Typed {}", self.title)),
        ]
        .spacing(4)
        .into()
    }

    fn scrolling(&self) -> Element<'_, Message> {
        let inner = column((0..20).map(|i| {
            let name: &'static str = INNER[i];
            semantic(
                button(text(name))
                    .on_press(Message::Pressed(name))
                    .height(30),
            )
            .role(role::Button)
            .name(name)
            .into()
        }));
        let mut outer = column((0..30).map(|i| {
            container(text(format!("Spacer {i}")))
                .height(40)
                .width(Length::Fill)
                .into()
        }));
        outer = outer.push(
            scrollable(inner)
                .height(120)
                .on_scroll(|viewport| Message::Scrolled("inner", viewport.absolute_offset().y)),
        );
        scrollable(outer)
            .height(Length::Fill)
            .on_scroll(|viewport| Message::Scrolled("outer", viewport.absolute_offset().y))
            .into()
    }

    fn overlay(&self) -> Element<'_, Message> {
        let base = column![
            semantic(button(text("Under")).on_press(Message::Pressed("under")))
                .role(role::Button)
                .name("Under"),
            semantic(pick_list(
                COLOURS.map(str::to_owned),
                self.colour.clone(),
                Message::Colour
            ))
            .role(role::ComboBox)
            .name("Colour"),
            semantic(button(text("Below")).on_press(Message::Pressed("below")))
                .role(role::Button)
                .name("Below"),
        ]
        .spacing(2);
        if !self.scrim {
            return container(base).padding(200).into();
        }
        stack![
            container(base).padding(200),
            semantic(
                container(Space::new())
                    .width(Length::Fill)
                    .height(Length::Fill)
            )
            .role(role::Scrim)
            .name("Scrim"),
        ]
        .into()
    }

    fn tooltips(&self) -> Element<'_, Message> {
        column![
            semantic(button(text("Delayed")).on_press(Message::Pressed("delayed")))
                .role(role::Button)
                .name("Delayed")
                .tooltip("Saves later"),
            tooltip(
                semantic(button(text("Quick")).on_press(Message::Pressed("quick")))
                    .role(role::Button)
                    .name("Quick")
                    .tooltip("Quick tip"),
                container(text("Quick tip")),
                tooltip::Position::Bottom,
            ),
        ]
        .spacing(40)
        .padding(20)
        .into()
    }

    fn clicks(&self) -> Element<'_, Message> {
        column![
            semantic(
                button(text("Count"))
                    .on_press(Message::Pressed("count"))
                    .width(80)
                    .height(40)
            )
            .role(role::Button)
            .name("Count"),
            semantic(button(text("Plain double")).on_press(Message::Pressed("plain double")))
                .role(role::Button)
                .name("Plain double"),
            semantic(button(text("Probe double")).on_press(Message::Pressed("probe double")))
                .role(role::Button)
                .name("Probe double")
                .click_clock(ClickClock::Probe),
            text_input("Name", &self.name).on_input(Message::Name),
            text(format!("Name is {}", self.name)),
            semantic(
                button(text("+"))
                    .on_press(Message::Pressed("add"))
                    .width(24)
                    .height(24)
            )
            .role(role::Button)
            .name("Add"),
        ]
        .spacing(8)
        .into()
    }

    fn subscription(&self) -> Subscription<Message> {
        let drops = iced::event::listen_with(|event, _, _| match event {
            iced::Event::Window(iced::window::Event::FileDropped(path)) => {
                Some(Message::Dropped(path))
            }
            _ => None,
        });
        match self.feed {
            Some(key) => Subscription::batch([drops, Subscription::run_with(key, feed)]),
            None => drops,
        }
    }
}

const INNER: [&str; 20] = [
    "Inner 0", "Inner 1", "Inner 2", "Inner 3", "Inner 4", "Inner 5", "Inner 6", "Inner 7",
    "Inner 8", "Inner 9", "Inner 10", "Inner 11", "Inner 12", "Inner 13", "Inner 14", "Inner 15",
    "Inner 16", "Inner 17", "Inner 18", "Inner 19",
];

type Feed = iced::futures::channel::mpsc::UnboundedReceiver<u32>;

static FEEDS: Mutex<Vec<(u64, Feed)>> = Mutex::new(Vec::new());

fn feed(key: &u64) -> impl iced::futures::Stream<Item = Message> + use<> {
    use iced::futures::StreamExt;
    let receiver = {
        let mut feeds = FEEDS.lock().unwrap_or_else(PoisonError::into_inner);
        let index = feeds.iter().position(|(k, _)| k == key);
        index.map(|index| feeds.remove(index).1)
    };
    iced::futures::stream::iter(receiver)
        .flatten()
        .map(Message::Fed)
}

/// A channel the external page's subscription reads, fed from a thread of the test's own.
pub fn fed(key: u64) -> iced::futures::channel::mpsc::UnboundedSender<u32> {
    let (sender, receiver) = iced::futures::channel::mpsc::unbounded();
    FEEDS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .push((key, receiver));
    sender
}

pub fn program(page: Page, feed: Option<u64>) -> impl TestProgram<State = Zoo, Message = Message> {
    iced::application(
        move || Zoo {
            page,
            feed,
            scrim: true,
            ..Zoo::default()
        },
        Zoo::update,
        Zoo::view,
    )
    .subscription(Zoo::subscription)
    .theme(Theme::Light)
}

pub fn harness(
    page: Page,
) -> icedwright::Result<Harness<impl TestProgram<State = Zoo, Message = Message>>> {
    Harness::new(program(page, None))
}
