//! An app with planted faults, each behind a flag in [`Faults`].
//!
//! With a flag off, the same control is built correctly, so a test can compare the audit of
//! one build with the other.

use std::ops::{BitOr, BitOrAssign};

use iced::keyboard::{self, Key, key};
use iced::widget::{
    button, center, column, container, opaque, row, space, stack, text, text_input,
};
use iced::{Color, Element, Fill, Subscription, Task, Theme};
use icedwright_probe::{Messages, role, semantic};

/// A set of planted faults.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Faults(u16);

impl Faults {
    /// No faults: every control is built correctly.
    pub const NONE: Faults = Faults(0);
    /// A label at `#777777` on white, 4.48:1.
    pub const LOW_CONTRAST: Faults = Faults(1 << 0);
    /// An icon-only button with no accessible name.
    pub const UNNAMED_ICON: Faults = Faults(1 << 1);
    /// A 16 by 16 pixel button.
    pub const SMALL_TARGET: Faults = Faults(1 << 2);
    /// Two buttons both named "Delete" in one row.
    pub const DUPLICATE_NAMES: Faults = Faults(1 << 3);
    /// A plain iced button with no annotation.
    pub const PLAIN_BUTTON: Faults = Faults(1 << 4);
    /// Tab does not move focus.
    pub const TAB_NOT_WIRED: Faults = Faults(1 << 5);
    /// "Add" and then "Undo" twice panics.
    pub const UNDO_PANIC: Faults = Faults(1 << 6);
    /// The theme is light whatever the system asks for.
    pub const LIGHT_THEME: Faults = Faults(1 << 7);
    /// The dialog's scrim, inside a `stack`, has no annotation.
    pub const UNANNOTATED_SCRIM: Faults = Faults(1 << 8);
    /// Every fault.
    pub const ALL: Faults = Faults((1 << 9) - 1);

    /// Whether every fault in `other` is planted.
    #[must_use]
    pub const fn contains(self, other: Faults) -> bool {
        self.0 & other.0 == other.0
    }

    /// The set with `other` added.
    #[must_use]
    pub const fn with(self, other: Faults) -> Faults {
        Faults(self.0 | other.0)
    }

    /// The set without `other`.
    #[must_use]
    pub const fn without(self, other: Faults) -> Faults {
        Faults(self.0 & !other.0)
    }
}

impl BitOr for Faults {
    type Output = Faults;

    fn bitor(self, other: Faults) -> Faults {
        self.with(other)
    }
}

impl BitOrAssign for Faults {
    fn bitor_assign(&mut self, other: Faults) {
        *self = self.with(other);
    }
}

/// The grey of the low-contrast label.
pub const LOW_CONTRAST_GREY: Color = Color::from_rgb8(0x77, 0x77, 0x77);

/// The label's colour with the fault off.
pub const READABLE_GREY: Color = Color::from_rgb8(0x40, 0x40, 0x40);

/// Everything the app reacts to.
#[derive(Debug, Clone, Messages)]
pub enum Message {
    /// The new item's text changed.
    DraftChanged(String),
    /// Adds the draft.
    Add,
    /// Undoes the last change.
    Undo,
    /// Deletes the last item.
    Delete,
    /// Deletes every item.
    DeleteAll,
    /// The icon button.
    Close,
    /// The small button.
    Info,
    /// The plain or annotated button.
    Plain,
    /// Opens the dialog.
    OpenDialog,
    /// Closes the dialog.
    CloseDialog,
    /// The button the dialog's scrim covers.
    Behind,
    /// Tab.
    FocusNext,
}

/// The app's state.
#[derive(Debug)]
pub struct App {
    faults: Faults,
    draft: String,
    items: Vec<String>,
    history: Vec<Vec<String>>,
    edited: bool,
    dialog: bool,
    presses: Presses,
}

/// How often each button was pressed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Presses {
    /// The icon button.
    pub close: u32,
    /// The small button.
    pub info: u32,
    /// The plain or annotated button.
    pub plain: u32,
    /// The button under the scrim.
    pub behind: u32,
}

impl App {
    /// The app with `faults` planted.
    #[must_use]
    pub fn new(faults: Faults) -> Self {
        Self {
            faults,
            draft: String::new(),
            items: Vec::new(),
            history: Vec::new(),
            edited: false,
            dialog: false,
            presses: Presses::default(),
        }
    }

    /// The planted faults.
    #[must_use]
    pub fn faults(&self) -> Faults {
        self.faults
    }

    /// The items.
    #[must_use]
    pub fn items(&self) -> &[String] {
        &self.items
    }

    /// Whether the dialog is open.
    #[must_use]
    pub fn dialog_open(&self) -> bool {
        self.dialog
    }

    /// Button presses so far.
    #[must_use]
    pub fn presses(&self) -> Presses {
        self.presses
    }

    fn remember(&mut self) {
        self.history.push(self.items.clone());
        self.edited = true;
    }

    /// Applies one message.
    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::DraftChanged(draft) => self.draft = draft,
            Message::Add => {
                let title = self.draft.trim().to_owned();
                let title = if title.is_empty() {
                    format!("Item {}", self.items.len() + 1)
                } else {
                    title
                };
                self.remember();
                self.items.push(title);
                self.draft.clear();
            }
            Message::Undo => self.undo(),
            Message::Delete => {
                self.remember();
                self.items.pop();
            }
            Message::DeleteAll => {
                self.remember();
                self.items.clear();
            }
            Message::Close => self.presses.close += 1,
            Message::Info => self.presses.info += 1,
            Message::Plain => self.presses.plain += 1,
            Message::OpenDialog => self.dialog = true,
            Message::CloseDialog => self.dialog = false,
            Message::Behind => self.presses.behind += 1,
            Message::FocusNext => return iced::widget::operation::focus_next(),
        }
        Task::none()
    }

    fn undo(&mut self) {
        if self.faults.contains(Faults::UNDO_PANIC) {
            // Planted: the history is indexed without checking it is non-empty, so a second
            // undo after one change panics, on the subtraction or on the removal.
            let last = self.history.len() - 1;
            self.items = self.history.remove(last);
            return;
        }
        let Some(previous) = self.history.pop() else {
            return;
        };
        self.items = previous;
    }

    /// The hard-coded light theme, or the system's.
    #[must_use]
    pub fn theme(&self) -> Option<Theme> {
        self.faults
            .contains(Faults::LIGHT_THEME)
            .then_some(Theme::Light)
    }

    /// Tab focus, unless that fault is planted.
    pub fn subscription(&self) -> Subscription<Message> {
        if self.faults.contains(Faults::TAB_NOT_WIRED) {
            return Subscription::none();
        }
        keyboard::listen().filter_map(|event| match event {
            keyboard::Event::KeyPressed {
                key: Key::Named(key::Named::Tab),
                ..
            } => Some(Message::FocusNext),
            _ => None,
        })
    }

    /// Draws the app.
    pub fn view(&self) -> Element<'_, Message> {
        let faults = self.faults;
        let label_colour = if faults.contains(Faults::LOW_CONTRAST) {
            LOW_CONTRAST_GREY
        } else {
            READABLE_GREY
        };
        let label = container(text("Last saved a moment ago").color(label_colour))
            .padding(8)
            .style(|_theme| container::Style {
                background: Some(Color::WHITE.into()),
                ..container::Style::default()
            });

        let entry = row![
            semantic(text_input("New item", &self.draft).on_input(Message::DraftChanged))
                .role(role::TextBox)
                .name("New item")
                .value(self.draft.as_str()),
            semantic(button("Add").on_press(Message::Add))
                .role(role::Button)
                .name("Add"),
            semantic(button("Undo").on_press_maybe(self.edited.then_some(Message::Undo)))
                .role(role::Button)
                .name("Undo")
                .disabled(!self.edited),
        ]
        .spacing(8);

        let items = column(self.items.iter().map(|item| text(item.as_str()).into())).spacing(4);

        let delete_all_name = if faults.contains(Faults::DUPLICATE_NAMES) {
            "Delete"
        } else {
            "Delete all"
        };
        let deletes = row![
            semantic(button("Delete").on_press(Message::Delete))
                .role(role::Button)
                .name("Delete"),
            semantic(button(text(delete_all_name)).on_press(Message::DeleteAll))
                .role(role::Button)
                .name(delete_all_name),
        ]
        .spacing(8);

        let icon = button(
            container(space())
                .width(12)
                .height(12)
                .style(container::bordered_box),
        )
        .on_press(Message::Close);
        let icon = if faults.contains(Faults::UNNAMED_ICON) {
            semantic(icon).role(role::Button)
        } else {
            semantic(icon).role(role::Button).name("Close")
        };

        let target_size = if faults.contains(Faults::SMALL_TARGET) {
            16
        } else {
            32
        };
        let small = semantic(
            button(space())
                .padding(0)
                .width(target_size)
                .height(target_size)
                .on_press(Message::Info),
        )
        .role(role::Button)
        .name("Info");

        let plain_button = button("Plain").on_press(Message::Plain);
        let plain: Element<'_, Message> = if faults.contains(Faults::PLAIN_BUTTON) {
            plain_button.into()
        } else {
            semantic(plain_button)
                .role(role::Button)
                .name("Plain")
                .into()
        };

        let behind = semantic(button("Behind").on_press(Message::Behind))
            .role(role::Button)
            .name("Behind");
        let open = semantic(button("Open dialog").on_press(Message::OpenDialog))
            .role(role::Button)
            .name("Open dialog");

        let content = column![
            label,
            entry,
            items,
            deletes,
            row![icon, small, plain].spacing(8),
            row![open, behind].spacing(8),
        ]
        .spacing(12)
        .padding(16)
        .width(Fill)
        .height(Fill);

        if !self.dialog {
            return content.into();
        }
        stack![content, self.dialog()].into()
    }

    fn dialog(&self) -> Element<'_, Message> {
        let panel = semantic(
            container(
                column![
                    text("A dialog"),
                    semantic(button("Close dialog").on_press(Message::CloseDialog))
                        .role(role::Button)
                        .name("Close dialog"),
                ]
                .spacing(12),
            )
            .padding(16)
            .style(container::rounded_box),
        )
        .role(role::Dialog)
        .name("A dialog");
        let scrim = center(panel).style(|_theme| container::Style {
            background: Some(Color::from_rgba8(0, 0, 0, 0.4).into()),
            ..container::Style::default()
        });
        if self.faults.contains(Faults::UNANNOTATED_SCRIM) {
            return opaque(scrim);
        }
        opaque(semantic(scrim).role(role::Scrim))
    }
}

/// The app as a program with `faults` planted.
pub fn program(
    faults: Faults,
) -> iced::Application<impl iced::Program<State = App, Message = Message, Theme = Theme>> {
    iced::application(move || App::new(faults), App::update, App::view)
        .title("Faults")
        .theme(App::theme)
        .subscription(App::subscription)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flags_combine_and_remove() {
        let set = Faults::LOW_CONTRAST | Faults::SMALL_TARGET;
        assert!(set.contains(Faults::LOW_CONTRAST));
        assert!(set.contains(Faults::SMALL_TARGET));
        assert!(!set.contains(Faults::UNDO_PANIC));
        assert!(
            !set.without(Faults::SMALL_TARGET)
                .contains(Faults::SMALL_TARGET)
        );
        let mut grown = Faults::NONE;
        grown |= Faults::LIGHT_THEME;
        assert_eq!(grown, Faults::LIGHT_THEME);
    }

    #[test]
    fn all_contains_every_single_fault() {
        for fault in [
            Faults::LOW_CONTRAST,
            Faults::UNNAMED_ICON,
            Faults::SMALL_TARGET,
            Faults::DUPLICATE_NAMES,
            Faults::PLAIN_BUTTON,
            Faults::TAB_NOT_WIRED,
            Faults::UNDO_PANIC,
            Faults::LIGHT_THEME,
            Faults::UNANNOTATED_SCRIM,
        ] {
            assert!(Faults::ALL.contains(fault), "{fault:?}");
            assert!(!Faults::NONE.contains(fault), "{fault:?}");
        }
    }

    #[test]
    fn undo_without_the_fault_stops_at_the_start() {
        let mut app = App::new(Faults::ALL.without(Faults::UNDO_PANIC));
        let _ = app.update(Message::Add);
        let _ = app.update(Message::Undo);
        let _ = app.update(Message::Undo);
        assert!(app.items().is_empty());
    }

    #[test]
    #[should_panic]
    fn add_then_undo_twice_panics_with_the_fault() {
        let mut app = App::new(Faults::UNDO_PANIC);
        let _ = app.update(Message::Add);
        let _ = app.update(Message::Undo);
        let _ = app.update(Message::Undo);
    }

    #[test]
    fn one_undo_with_the_fault_is_fine() {
        let mut app = App::new(Faults::UNDO_PANIC);
        let _ = app.update(Message::DraftChanged("Milk".to_owned()));
        let _ = app.update(Message::Add);
        assert_eq!(app.items(), ["Milk"]);
        let _ = app.update(Message::Undo);
        assert!(app.items().is_empty());
    }

    #[test]
    fn delete_and_delete_all_are_undoable() {
        let mut app = App::new(Faults::NONE);
        let _ = app.update(Message::Add);
        let _ = app.update(Message::Add);
        let _ = app.update(Message::DeleteAll);
        assert!(app.items().is_empty());
        let _ = app.update(Message::Undo);
        assert_eq!(app.items(), ["Item 1", "Item 2"]);
        let _ = app.update(Message::Delete);
        assert_eq!(app.items(), ["Item 1"]);
    }

    #[test]
    fn the_light_theme_is_forced_only_with_its_fault() {
        assert_eq!(App::new(Faults::LIGHT_THEME).theme(), Some(Theme::Light));
        assert_eq!(App::new(Faults::NONE).theme(), None);
    }

    #[test]
    fn the_dialog_opens_and_closes() {
        let mut app = App::new(Faults::NONE);
        let _ = app.update(Message::OpenDialog);
        assert!(app.dialog_open());
        let _ = app.update(Message::CloseDialog);
        assert!(!app.dialog_open());
    }

    #[test]
    fn presses_are_counted_per_button() {
        let mut app = App::new(Faults::NONE);
        for message in [
            Message::Close,
            Message::Info,
            Message::Plain,
            Message::Behind,
        ] {
            let _ = app.update(message);
        }
        assert_eq!(
            app.presses(),
            Presses {
                close: 1,
                info: 1,
                plain: 1,
                behind: 1
            }
        );
    }
}
