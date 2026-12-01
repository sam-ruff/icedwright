//! The app the remote driver's display tests launch: two windows, a labelled input, a list,
//! an iced-cube dropdown, an iced-cube timeline whose steps sit unevenly by time, a shortcut
//! through iced-cube's `keys::subscription()`, and a `load` task gated on a Unix socket.

pub mod gate;

use std::collections::BTreeMap;
use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use iced::keyboard::{Key, Modifiers};
use iced::widget::{button, column, row, text, text_input};
use iced::{Center, Element, Fill, Font, Size, Subscription, Task, Theme, window};
use iced_cube::keys;
use iced_cube::overlay::dropdown_menu;
use iced_cube::theme::Tone;
use iced_cube::timeline;
use icedwright_probe::{Messages, TaskName, TestId, role, semantic};

pub use gate::{Gate, Load};

/// The main window's title.
pub const MAIN_TITLE: &str = "Remote demo";

/// The second window's title.
pub const DETAILS_TITLE: &str = "Remote demo details";

/// The item the shortcut adds.
pub const SHORTCUT_ITEM: &str = "Shortcut";

/// When each step on the "Moments" timeline happened, in milliseconds. The timeline places
/// its steps by these, so they sit unevenly along the track.
pub const MOMENT_TIMES_MS: [u64; 6] = [0, 40, 100, 550, 600, 1000];

/// Test ids.
#[derive(Debug, Clone, Copy, PartialEq, Eq, TestId)]
pub enum Ids {
    /// The new item's input.
    NewItem,
    /// The Add button.
    Add,
    /// The Clear button.
    Clear,
    /// The list of items.
    Items,
    /// The Sort dropdown's trigger.
    Sort,
    /// The Load button.
    Load,
}

/// The order the list is shown in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SortOrder {
    /// The order items were added.
    Oldest,
    /// The newest first.
    Newest,
}

impl fmt::Display for SortOrder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            SortOrder::Oldest => "Oldest first",
            SortOrder::Newest => "Newest first",
        })
    }
}

/// Which window an id belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    /// The main window.
    Main,
    /// The details window.
    Details,
}

/// Everything the app reacts to.
#[derive(Debug, Clone, Messages)]
pub enum Message {
    /// A window finished opening.
    WindowOpened(window::Id),
    /// A window closed.
    WindowClosed(window::Id),
    /// The new item's text changed.
    DraftChanged(String),
    /// Adds the draft.
    Add,
    /// Empties the list.
    Clear,
    /// The Sort dropdown changed.
    Sort(dropdown_menu::Event<SortOrder>),
    /// Starts the `load` task.
    Load,
    /// The `load` task finished with this item.
    Loaded(String),
    /// A key press no widget captured.
    Key(keys::Event),
    /// A step was picked on the "Moments" timeline.
    Moment(usize),
}

/// The app's state.
pub struct Demo {
    gate: Arc<dyn Gate>,
    windows: BTreeMap<window::Id, Kind>,
    draft: String,
    items: Vec<String>,
    sort: SortOrder,
    sort_menu: dropdown_menu::State<SortOrder>,
    loading: bool,
    moment: usize,
}

impl fmt::Debug for Demo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Demo")
            .field("windows", &self.windows)
            .field("draft", &self.draft)
            .field("items", &self.items)
            .field("sort", &self.sort)
            .field("loading", &self.loading)
            .field("moment", &self.moment)
            .finish_non_exhaustive()
    }
}

impl Demo {
    /// The app over `gate` with both windows being opened.
    pub fn boot(gate: Arc<dyn Gate>) -> (Self, Task<Message>) {
        let (main, open_main) = window::open(window::Settings {
            size: Size::new(640.0, 480.0),
            ..window::Settings::default()
        });
        let (details, open_details) = window::open(window::Settings {
            size: Size::new(320.0, 200.0),
            ..window::Settings::default()
        });
        let demo = Self {
            gate,
            windows: BTreeMap::from([(main, Kind::Main), (details, Kind::Details)]),
            draft: String::new(),
            items: Vec::new(),
            sort: SortOrder::Oldest,
            sort_menu: dropdown_menu::State::new([
                dropdown_menu::item(SortOrder::Oldest, SortOrder::Oldest.to_string()),
                dropdown_menu::item(SortOrder::Newest, SortOrder::Newest.to_string()),
            ]),
            loading: false,
            moment: 0,
        };
        let open = Task::batch([open_main, open_details]).map(Message::WindowOpened);
        (demo, open)
    }

    /// The items in the order added.
    #[must_use]
    pub fn items(&self) -> &[String] {
        &self.items
    }

    /// The order chosen.
    #[must_use]
    pub fn sort(&self) -> SortOrder {
        self.sort
    }

    /// Whether `load` is running.
    #[must_use]
    pub fn loading(&self) -> bool {
        self.loading
    }

    /// The step picked on the "Moments" timeline.
    #[must_use]
    pub fn moment(&self) -> usize {
        self.moment
    }

    /// Which window `id` is.
    #[must_use]
    pub fn kind(&self, id: window::Id) -> Option<Kind> {
        self.windows.get(&id).copied()
    }

    fn shown(&self) -> Vec<&str> {
        let items = self.items.iter().map(String::as_str);
        match self.sort {
            SortOrder::Oldest => items.collect(),
            SortOrder::Newest => items.rev().collect(),
        }
    }

    /// Applies one message.
    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::WindowOpened(_) => {}
            Message::WindowClosed(id) => {
                self.windows.remove(&id);
                if self.windows.is_empty() {
                    return iced::exit();
                }
            }
            Message::DraftChanged(draft) => self.draft = draft,
            Message::Add => {
                let item = self.draft.trim().to_owned();
                if !item.is_empty() {
                    self.items.push(item);
                }
                self.draft.clear();
            }
            Message::Clear => self.items.clear(),
            Message::Sort(event) => {
                if let Some(dropdown_menu::Output::Activated(order)) = self.sort_menu.update(event)
                {
                    self.sort = order;
                }
            }
            Message::Load => {
                if self.loading {
                    return Task::none();
                }
                self.loading = true;
                return Task::perform(Load::task(gate::load(self.gate.as_ref())), Message::Loaded);
            }
            Message::Loaded(item) => {
                self.loading = false;
                self.items.push(item);
            }
            Message::Key(event) => {
                if is_shortcut(&event) {
                    self.items.push(SHORTCUT_ITEM.to_owned());
                }
            }
            Message::Moment(step) => self.moment = step,
        }
        Task::none()
    }

    /// Each window's title.
    #[must_use]
    pub fn title(&self, id: window::Id) -> String {
        match self.kind(id) {
            Some(Kind::Details) => DETAILS_TITLE.to_owned(),
            Some(Kind::Main) | None => MAIN_TITLE.to_owned(),
        }
    }

    /// Closed windows and the shortcut.
    pub fn subscription(&self) -> Subscription<Message> {
        Subscription::batch([
            window::close_events().map(Message::WindowClosed),
            keys::subscription().map(Message::Key),
        ])
    }

    /// Draws window `id`.
    pub fn view(&self, id: window::Id) -> Element<'_, Message> {
        match self.kind(id) {
            Some(Kind::Details) => self.details(),
            Some(Kind::Main) | None => self.main(),
        }
    }

    fn main(&self) -> Element<'_, Message> {
        let entry = row![
            text("New item"),
            semantic(
                text_input("Milk", &self.draft)
                    .on_input(Message::DraftChanged)
                    .on_submit(Message::Add)
                    .width(Fill)
            )
            .role(role::TextBox)
            .name("New item")
            .value(self.draft.as_str())
            .test_id(Ids::NewItem),
            semantic(button("Add").on_press(Message::Add))
                .role(role::Button)
                .name("Add")
                .test_id(Ids::Add),
            semantic(button("Clear").on_press(Message::Clear))
                .role(role::Button)
                .name("Clear")
                .test_id(Ids::Clear),
        ]
        .spacing(8)
        .align_y(Center);

        let items = self.shown();
        let count = u32::try_from(items.len()).unwrap_or(u32::MAX);
        let rows = items.into_iter().zip(1..).map(|(item, index)| {
            semantic(text(item))
                .role(role::ListItem)
                .name(item)
                .position(index, count)
                .into()
        });
        let list = semantic(column(rows).spacing(4))
            .role(role::List)
            .name("Items")
            .test_id(Ids::Items);

        let sort_trigger = semantic(
            button(text(self.sort.to_string()))
                .on_press(Message::Sort(dropdown_menu::Event::Toggle)),
        )
        .role(role::ComboBox)
        .name("Sort")
        .value(self.sort.to_string())
        .expanded(self.sort_menu.is_open())
        .test_id(Ids::Sort);
        let sort = dropdown_menu(&self.sort_menu, sort_trigger).on_event(Message::Sort);

        let load =
            semantic(button("Load").on_press_maybe((!self.loading).then_some(Message::Load)))
                .role(role::Button)
                .name("Load")
                .disabled(self.loading)
                .test_id(Ids::Load);
        let mut controls = row![sort, load].spacing(8).align_y(Center);
        if self.loading {
            controls = controls.push(
                semantic(text("Loading"))
                    .role(role::ProgressIndicator)
                    .name("Loading")
                    .busy(true),
            );
        }

        // Reports itself as the slider "Moments" whose value is the picked step's index.
        let moments = timeline(MOMENT_TIMES_MS.iter().map(|_| Tone::Neutral), self.moment)
            .times(MOMENT_TIMES_MS.map(Duration::from_millis))
            .label("Moments")
            .on_select(Message::Moment);

        column![entry, list, controls, text("Moments"), moments]
            .spacing(12)
            .padding(16)
            .into()
    }

    fn details(&self) -> Element<'_, Message> {
        column![
            semantic(text(DETAILS_TITLE)).role(role::Heading).level(1),
            text(format!("Items: {}", self.items.len())),
        ]
        .spacing(8)
        .padding(16)
        .into()
    }
}

/// Ctrl+K adds [`SHORTCUT_ITEM`].
#[must_use]
pub fn is_shortcut(event: &keys::Event) -> bool {
    event.modifiers == Modifiers::CTRL
        && matches!(&event.key, Key::Character(c) if c.as_str().eq_ignore_ascii_case("k"))
}

/// The app as a program, with its gate taken from `REMOTE_DEMO_GATE`.
pub fn program() -> iced::Daemon<impl iced::Program<State = Demo, Message = Message, Theme = Theme>>
{
    // iced-cube draws heavier text as its base font at another weight; Inter is bundled with
    // icedwright, so that text never falls back to a machine font.
    let _ = iced_cube::theme::set_font(Font::with_name("Inter"));
    let gate: Arc<dyn Gate> = Arc::from(gate::from_env());
    iced::daemon(
        move || Demo::boot(Arc::clone(&gate)),
        Demo::update,
        Demo::view,
    )
    .title(Demo::title)
    .subscription(Demo::subscription)
    .default_font(Font::with_name("Inter"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gate::{MockGate, NoGate};

    fn demo() -> Demo {
        Demo::boot(Arc::new(NoGate)).0
    }

    fn key(c: &str, modifiers: Modifiers) -> keys::Event {
        keys::Event {
            key: Key::Character(c.into()),
            modifiers,
        }
    }

    #[test]
    fn boot_opens_two_windows() {
        let demo = demo();
        let kinds: Vec<_> = demo.windows.values().copied().collect();
        assert_eq!(kinds.len(), 2);
        assert!(kinds.contains(&Kind::Main));
        assert!(kinds.contains(&Kind::Details));
    }

    #[test]
    fn adding_trims_and_skips_blank_drafts() {
        let mut demo = demo();
        let _ = demo.update(Message::DraftChanged(" Milk ".to_owned()));
        let _ = demo.update(Message::Add);
        let _ = demo.update(Message::DraftChanged("  ".to_owned()));
        let _ = demo.update(Message::Add);
        assert_eq!(demo.items(), ["Milk"]);
    }

    #[test]
    fn clear_empties_the_list() {
        let mut demo = demo();
        let _ = demo.update(Message::Loaded("Loaded".to_owned()));
        let _ = demo.update(Message::Clear);
        assert!(demo.items().is_empty());
    }

    #[test]
    fn load_starts_once_and_finishes_with_its_item() {
        let mut gate = MockGate::new();
        gate.expect_read_line()
            .times(1)
            .returning(|| Box::pin(async { Ok("Loaded\n".to_owned()) }));
        let mut demo = Demo::boot(Arc::new(gate)).0;
        let _ = demo.update(Message::Load);
        let _ = demo.update(Message::Load);
        assert!(demo.loading());
        let _ = demo.update(Message::Loaded("Loaded".to_owned()));
        assert!(!demo.loading());
        assert_eq!(demo.items(), ["Loaded"]);
    }

    #[test]
    fn choosing_newest_first_reverses_the_view_only() {
        let mut demo = demo();
        for item in ["a", "b"] {
            let _ = demo.update(Message::DraftChanged(item.to_owned()));
            let _ = demo.update(Message::Add);
        }
        let _ = demo.update(Message::Sort(dropdown_menu::Event::Open));
        let _ = demo.update(Message::Sort(dropdown_menu::Event::Activate(
            SortOrder::Newest,
        )));
        assert_eq!(demo.sort(), SortOrder::Newest);
        assert_eq!(demo.shown(), ["b", "a"]);
        assert_eq!(demo.items(), ["a", "b"]);
    }

    #[test]
    fn ctrl_k_is_the_shortcut_and_nothing_else_is() {
        assert!(is_shortcut(&key("k", Modifiers::CTRL)));
        assert!(is_shortcut(&key("K", Modifiers::CTRL)));
        assert!(!is_shortcut(&key("k", Modifiers::empty())));
        assert!(!is_shortcut(&key("k", Modifiers::CTRL | Modifiers::SHIFT)));
        assert!(!is_shortcut(&key("j", Modifiers::CTRL)));
        let mut demo = demo();
        let _ = demo.update(Message::Key(key("k", Modifiers::CTRL)));
        assert_eq!(demo.items(), [SHORTCUT_ITEM]);
    }

    #[test]
    fn a_picked_moment_is_kept() {
        let mut demo = demo();
        assert_eq!(demo.moment(), 0);
        let _ = demo.update(Message::Moment(3));
        assert_eq!(demo.moment(), 3);
    }

    #[test]
    fn the_moments_are_not_evenly_spaced() {
        let last = MOMENT_TIMES_MS[MOMENT_TIMES_MS.len() - 1];
        let even = last / (MOMENT_TIMES_MS.len() as u64 - 1);
        assert!(
            MOMENT_TIMES_MS
                .windows(2)
                .any(|pair| (pair[1] - pair[0]).abs_diff(even) > even / 2)
        );
    }

    #[test]
    fn titles_differ_per_window() {
        let demo = demo();
        let titles: Vec<_> = demo.windows.keys().map(|id| demo.title(*id)).collect();
        assert!(titles.contains(&MAIN_TITLE.to_owned()));
        assert!(titles.contains(&DETAILS_TITLE.to_owned()));
    }

    #[test]
    fn closing_both_windows_forgets_them() {
        let mut demo = demo();
        let ids: Vec<_> = demo.windows.keys().copied().collect();
        for id in ids {
            let _ = demo.update(Message::WindowClosed(id));
        }
        assert!(demo.windows.is_empty());
    }
}
