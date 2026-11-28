//! A daemon with a main window and a Preferences window.
//!
//! The main window's theme follows the system until the dark-mode switch in Preferences is
//! turned on; Preferences itself always asks for the light theme. The main window has a
//! layout that reflows with its width and a modal confirmation over its content.

use std::collections::BTreeMap;

use iced::widget::{
    button, center, column, container, opaque, responsive, row, stack, text, text_input, toggler,
};
use iced::window;
use iced::{Center, Color, Element, Fill, Size, Subscription, Task, Theme};
use icedwright_probe::{Messages, TestId, role, semantic};

/// The width from which the main window lays its panels side by side.
pub const WIDE_FROM: f32 = 600.0;

/// The main window's title.
pub const MAIN_TITLE: &str = "Windows";

/// The Preferences window's title.
pub const PREFERENCES_TITLE: &str = "Preferences";

/// Which window an id belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    /// The main window.
    Main,
    /// The Preferences window.
    Preferences,
}

/// Test ids.
#[derive(Debug, Clone, Copy, PartialEq, Eq, TestId)]
pub enum Ids {
    /// The main window's name input.
    Name,
    /// The Preferences window's display name input.
    DisplayName,
    /// The dark-mode switch.
    DarkMode,
}

/// Everything the daemon reacts to.
#[derive(Debug, Clone, Messages)]
pub enum Message {
    /// A window finished opening.
    WindowOpened(window::Id),
    /// A window closed.
    WindowClosed(window::Id),
    /// Opens Preferences, or focuses it when it is open.
    OpenPreferences,
    /// Closes Preferences from inside it.
    ClosePreferences,
    /// The dark-mode switch was flipped.
    DarkMode(bool),
    /// Asks before resetting.
    AskReset,
    /// Resets the preferences.
    ConfirmReset,
    /// Closes the confirmation.
    CancelReset,
    /// The main window's name changed.
    NameChanged(String),
    /// The Preferences window's display name changed.
    DisplayNameChanged(String),
}

/// The daemon's state.
#[derive(Debug)]
pub struct Windows {
    windows: BTreeMap<window::Id, Kind>,
    dark: bool,
    confirming: bool,
    resets: u32,
    name: String,
    display_name: String,
}

impl Windows {
    /// The state with the main window being opened.
    pub fn boot() -> (Self, Task<Message>) {
        let (id, open) = window::open(main_settings());
        let state = Self {
            windows: BTreeMap::from([(id, Kind::Main)]),
            dark: false,
            confirming: false,
            resets: 0,
            name: String::new(),
            display_name: String::new(),
        };
        (state, open.map(Message::WindowOpened))
    }

    /// Which window `id` is, if it is open.
    #[must_use]
    pub fn kind(&self, id: window::Id) -> Option<Kind> {
        self.windows.get(&id).copied()
    }

    /// The id of the open window of `kind`.
    #[must_use]
    pub fn window(&self, kind: Kind) -> Option<window::Id> {
        self.windows
            .iter()
            .find_map(|(id, open)| (*open == kind).then_some(*id))
    }

    /// How many windows are open.
    #[must_use]
    pub fn window_count(&self) -> usize {
        self.windows.len()
    }

    /// Whether the dark-mode switch is on.
    #[must_use]
    pub fn dark(&self) -> bool {
        self.dark
    }

    /// Whether the reset confirmation is showing.
    #[must_use]
    pub fn confirming(&self) -> bool {
        self.confirming
    }

    /// How many times preferences were reset.
    #[must_use]
    pub fn resets(&self) -> u32 {
        self.resets
    }

    /// Applies one message.
    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::WindowOpened(_) => Task::none(),
            Message::WindowClosed(id) => {
                self.windows.remove(&id);
                if self.windows.is_empty() {
                    return iced::exit();
                }
                Task::none()
            }
            Message::OpenPreferences => {
                if let Some(id) = self.window(Kind::Preferences) {
                    return window::gain_focus(id);
                }
                let (id, open) = window::open(preferences_settings());
                self.windows.insert(id, Kind::Preferences);
                open.map(Message::WindowOpened)
            }
            Message::ClosePreferences => {
                let Some(id) = self.window(Kind::Preferences) else {
                    return Task::none();
                };
                window::close(id)
            }
            Message::DarkMode(on) => {
                self.dark = on;
                Task::none()
            }
            Message::AskReset => {
                self.confirming = true;
                Task::none()
            }
            Message::ConfirmReset => {
                if !self.confirming {
                    return Task::none();
                }
                self.confirming = false;
                self.resets += 1;
                self.dark = false;
                self.display_name.clear();
                Task::none()
            }
            Message::CancelReset => {
                self.confirming = false;
                Task::none()
            }
            Message::NameChanged(name) => {
                self.name = name;
                Task::none()
            }
            Message::DisplayNameChanged(name) => {
                self.display_name = name;
                Task::none()
            }
        }
    }

    /// Each window's title.
    #[must_use]
    pub fn title(&self, id: window::Id) -> String {
        match self.kind(id) {
            Some(Kind::Preferences) => PREFERENCES_TITLE.to_owned(),
            Some(Kind::Main) | None => MAIN_TITLE.to_owned(),
        }
    }

    /// The main window follows the system unless dark mode is on; Preferences is always light.
    #[must_use]
    pub fn theme(&self, id: window::Id) -> Option<Theme> {
        match self.kind(id) {
            Some(Kind::Preferences) => Some(Theme::Light),
            Some(Kind::Main) | None => self.dark.then_some(Theme::Dark),
        }
    }

    /// Closed windows.
    pub fn subscription(&self) -> Subscription<Message> {
        window::close_events().map(Message::WindowClosed)
    }

    /// Draws window `id`.
    pub fn view(&self, id: window::Id) -> Element<'_, Message> {
        match self.kind(id) {
            Some(Kind::Main) => self.main(),
            Some(Kind::Preferences) => self.preferences(),
            None => center(text("Closing")).into(),
        }
    }

    fn main(&self) -> Element<'_, Message> {
        let content = responsive(move |size| {
            let profile = column![
                text("Profile"),
                semantic(text_input("Your name", &self.name).on_input(Message::NameChanged))
                    .role(role::TextBox)
                    .name("Name")
                    .value(self.name.as_str())
                    .test_id(Ids::Name),
            ]
            .spacing(8)
            .width(Fill);
            let actions = column![
                semantic(button("Preferences").on_press(Message::OpenPreferences))
                    .role(role::Button)
                    .name("Preferences"),
                semantic(button("Reset").on_press(Message::AskReset))
                    .role(role::Button)
                    .name("Reset"),
                text(format!("Resets: {}", self.resets)),
            ]
            .spacing(8)
            .width(Fill);
            if size.width >= WIDE_FROM {
                row![profile, actions].spacing(16).into()
            } else {
                column![profile, actions].spacing(16).into()
            }
        });
        let content = container(content).padding(16).width(Fill).height(Fill);
        if !self.confirming {
            return content.into();
        }
        stack![content, self.confirmation()].into()
    }

    fn confirmation(&self) -> Element<'_, Message> {
        let panel = container(
            column![
                text("Reset preferences?"),
                row![
                    semantic(button("Reset").on_press(Message::ConfirmReset))
                        .role(role::Button)
                        .name("Reset"),
                    semantic(
                        button("Cancel")
                            .on_press(Message::CancelReset)
                            .style(button::secondary)
                    )
                    .role(role::Button)
                    .name("Cancel"),
                ]
                .spacing(8),
            ]
            .spacing(12),
        )
        .padding(16)
        .style(container::rounded_box);
        let dialog = semantic(panel)
            .role(role::Dialog)
            .name("Reset preferences?")
            .modal(true);
        let scrim = center(dialog).style(|_theme| container::Style {
            background: Some(Color::from_rgba8(0, 0, 0, 0.4).into()),
            ..container::Style::default()
        });
        opaque(semantic(scrim).role(role::Scrim))
    }

    fn preferences(&self) -> Element<'_, Message> {
        column![
            semantic(
                toggler(self.dark)
                    .label("Dark mode")
                    .on_toggle(Message::DarkMode)
            )
            .role(role::Switch)
            .name("Dark mode")
            .checked(self.dark)
            .test_id(Ids::DarkMode),
            semantic(
                text_input("Display name", &self.display_name)
                    .on_input(Message::DisplayNameChanged)
            )
            .role(role::TextBox)
            .name("Display name")
            .value(self.display_name.as_str())
            .test_id(Ids::DisplayName),
            semantic(button("Close").on_press(Message::ClosePreferences))
                .role(role::Button)
                .name("Close"),
        ]
        .spacing(12)
        .padding(16)
        .align_x(Center)
        .into()
    }
}

fn main_settings() -> window::Settings {
    window::Settings {
        size: Size::new(720.0, 480.0),
        ..window::Settings::default()
    }
}

fn preferences_settings() -> window::Settings {
    window::Settings {
        size: Size::new(360.0, 280.0),
        ..window::Settings::default()
    }
}

/// The daemon as a program.
pub fn program()
-> iced::Daemon<impl iced::Program<State = Windows, Message = Message, Theme = Theme>> {
    iced::daemon(Windows::boot, Windows::update, Windows::view)
        .title(Windows::title)
        .theme(Windows::theme)
        .subscription(Windows::subscription)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn booted() -> (Windows, window::Id) {
        let (state, _open) = Windows::boot();
        let main = state.window(Kind::Main).unwrap();
        (state, main)
    }

    #[test]
    fn boot_opens_only_the_main_window() {
        let (state, main) = booted();
        assert_eq!(state.window_count(), 1);
        assert_eq!(state.title(main), MAIN_TITLE);
    }

    #[test]
    fn opening_preferences_adds_a_second_window_once() {
        let (mut state, _) = booted();
        let _ = state.update(Message::OpenPreferences);
        let _ = state.update(Message::OpenPreferences);
        assert_eq!(state.window_count(), 2);
        let preferences = state.window(Kind::Preferences).unwrap();
        assert_eq!(state.title(preferences), PREFERENCES_TITLE);
    }

    #[test]
    fn the_main_window_follows_the_system_until_dark_mode_is_on() {
        let (mut state, main) = booted();
        let _ = state.update(Message::OpenPreferences);
        let preferences = state.window(Kind::Preferences).unwrap();
        assert_eq!(state.theme(main), None);
        assert_eq!(state.theme(preferences), Some(Theme::Light));
        let _ = state.update(Message::DarkMode(true));
        assert_eq!(state.theme(main), Some(Theme::Dark));
        assert_eq!(state.theme(preferences), Some(Theme::Light));
    }

    #[test]
    fn a_closed_window_is_forgotten() {
        let (mut state, main) = booted();
        let _ = state.update(Message::OpenPreferences);
        let preferences = state.window(Kind::Preferences).unwrap();
        let _ = state.update(Message::WindowClosed(preferences));
        assert_eq!(state.window(Kind::Preferences), None);
        assert_eq!(state.kind(main), Some(Kind::Main));
    }

    #[test]
    fn closing_the_last_window_leaves_none() {
        let (mut state, main) = booted();
        let _ = state.update(Message::WindowClosed(main));
        assert_eq!(state.window_count(), 0);
    }

    #[test]
    fn reset_asks_first_and_cancel_keeps_everything() {
        let (mut state, _) = booted();
        let _ = state.update(Message::DarkMode(true));
        let _ = state.update(Message::AskReset);
        assert!(state.confirming());
        let _ = state.update(Message::CancelReset);
        assert!(!state.confirming());
        assert!(state.dark());
        assert_eq!(state.resets(), 0);
    }

    #[test]
    fn confirming_resets_dark_mode() {
        let (mut state, _) = booted();
        let _ = state.update(Message::DarkMode(true));
        let _ = state.update(Message::AskReset);
        let _ = state.update(Message::ConfirmReset);
        assert!(!state.dark());
        assert_eq!(state.resets(), 1);
    }

    #[test]
    fn confirm_without_asking_does_nothing() {
        let (mut state, _) = booted();
        let _ = state.update(Message::ConfirmReset);
        assert_eq!(state.resets(), 0);
    }
}
