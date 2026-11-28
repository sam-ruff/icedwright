//! A todo list in plain iced widgets, built plain or annotated.
//!
//! [`Annotations::Off`] draws the widgets as iced gives them, so a test sees only what
//! inference finds. [`Annotations::On`] wraps the same widgets with roles, names, states and
//! test ids.

pub mod store;
mod view;

use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use iced::keyboard::{self, Key, key};
use iced::{Subscription, Task};
use icedwright_probe::{Messages, TaskName, TestId};

pub use view::WIDE_FROM;

use store::{Item, ItemId, LoadTodos, SaveTodos, Store, StoreError};

/// How long the "Saved" toast stays up.
pub const TOAST_FOR: Duration = Duration::from_secs(3);

/// Whether the view carries annotations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Annotations {
    /// Plain iced widgets only.
    Off,
    /// The same widgets with roles, names, states and test ids.
    On,
}

// --8<-- [start:ids]
/// Test ids, used by the annotated build.
#[derive(Debug, Clone, Copy, PartialEq, Eq, TestId)]
pub enum Ids {
    /// The new item's text input.
    NewItem,
    /// The Add button.
    Add,
    /// The list of items.
    TodoList,
    /// One row's Delete button.
    #[test_id("delete-{0}")]
    Delete(ItemId),
}
// --8<-- [end:ids]

/// Which items the list shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Filter {
    /// Every item.
    All,
    /// Items not done.
    Active,
    /// Items done.
    Completed,
}

impl Filter {
    /// Every filter, in button order.
    pub const ALL: [Filter; 3] = [Filter::All, Filter::Active, Filter::Completed];

    /// The filter's button label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Filter::All => "All",
            Filter::Active => "Active",
            Filter::Completed => "Completed",
        }
    }

    fn admits(self, item: &Item) -> bool {
        match self {
            Filter::All => true,
            Filter::Active => !item.done,
            Filter::Completed => item.done,
        }
    }
}

/// The order the list is shown in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SortOrder {
    /// The order items were added.
    Added,
    /// Alphabetical by title.
    Title,
    /// Open items first.
    OpenFirst,
}

impl SortOrder {
    /// Every order, as the Sort menu lists them.
    pub const ALL: [SortOrder; 3] = [SortOrder::Added, SortOrder::Title, SortOrder::OpenFirst];
}

impl fmt::Display for SortOrder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            SortOrder::Added => "Date added",
            SortOrder::Title => "Title",
            SortOrder::OpenFirst => "Open first",
        })
    }
}

/// Everything the list reacts to.
#[derive(Debug, Clone, Messages)]
pub enum Message {
    /// The new item's text changed.
    DraftChanged(String),
    /// Adds the draft as an item.
    Add,
    /// An item was ticked or unticked.
    Toggle(ItemId, bool),
    /// Asks before deleting an item.
    AskDelete(ItemId),
    /// Deletes the item being asked about.
    ConfirmDelete,
    /// Closes the confirmation without deleting.
    CancelDelete,
    /// Changes the filter.
    Filter(Filter),
    /// Shows or hides done items.
    ShowCompleted(bool),
    /// Changes the order.
    Sort(SortOrder),
    /// Loads the list from the store again.
    Reload,
    /// The store answered a load.
    Loaded(Result<Vec<Item>, StoreError>),
    /// The store answered a save.
    Saved(Result<(), StoreError>),
    /// The toast with this number has been up long enough.
    HideToast(u64),
    /// Tab: focus the next widget.
    FocusNext,
    /// Shift and Tab: focus the previous widget.
    FocusPrevious,
}

/// The list's state.
pub struct Todo {
    store: Arc<dyn Store>,
    annotations: Annotations,
    items: Vec<Item>,
    draft: String,
    filter: Filter,
    show_completed: bool,
    sort: Option<SortOrder>,
    confirming: Option<ItemId>,
    loading: bool,
    toast: Option<u64>,
    toasts_shown: u64,
    error: Option<StoreError>,
}

impl fmt::Debug for Todo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Todo")
            .field("annotations", &self.annotations)
            .field("items", &self.items)
            .field("draft", &self.draft)
            .field("filter", &self.filter)
            .field("show_completed", &self.show_completed)
            .field("sort", &self.sort)
            .field("confirming", &self.confirming)
            .field("loading", &self.loading)
            .field("toast", &self.toast)
            .field("error", &self.error)
            .finish_non_exhaustive()
    }
}

impl Todo {
    /// An empty list over `store`. Boot with [`Todo::boot`] to load it.
    #[must_use]
    pub fn new(store: Arc<dyn Store>, annotations: Annotations) -> Self {
        Self {
            store,
            annotations,
            items: Vec::new(),
            draft: String::new(),
            filter: Filter::All,
            show_completed: true,
            sort: None,
            confirming: None,
            loading: false,
            toast: None,
            toasts_shown: 0,
            error: None,
        }
    }

    /// A list over `store` with its first load started.
    pub fn boot(store: Arc<dyn Store>, annotations: Annotations) -> (Self, Task<Message>) {
        let mut todo = Self::new(store, annotations);
        let load = todo.load();
        (todo, load)
    }

    /// Every item, in the order added.
    #[must_use]
    pub fn items(&self) -> &[Item] {
        &self.items
    }

    /// The new item's text.
    #[must_use]
    pub fn draft(&self) -> &str {
        &self.draft
    }

    /// The filter in use.
    #[must_use]
    pub fn filter(&self) -> Filter {
        self.filter
    }

    /// Whether done items are shown.
    #[must_use]
    pub fn show_completed(&self) -> bool {
        self.show_completed
    }

    /// The order chosen, if any.
    #[must_use]
    pub fn sort(&self) -> Option<SortOrder> {
        self.sort
    }

    /// The item awaiting delete confirmation.
    #[must_use]
    pub fn confirming(&self) -> Option<ItemId> {
        self.confirming
    }

    /// Whether a load is in flight.
    #[must_use]
    pub fn loading(&self) -> bool {
        self.loading
    }

    /// Whether the "Saved" toast is up.
    #[must_use]
    pub fn toast_shown(&self) -> bool {
        self.toast.is_some()
    }

    /// The last store error, until the next success.
    #[must_use]
    pub fn error(&self) -> Option<&StoreError> {
        self.error.as_ref()
    }

    /// Whether the build is annotated.
    #[must_use]
    pub fn annotations(&self) -> Annotations {
        self.annotations
    }

    /// The items the list shows, in the order it shows them.
    #[must_use]
    pub fn visible(&self) -> Vec<&Item> {
        let mut shown: Vec<&Item> = self
            .items
            .iter()
            .filter(|item| self.filter.admits(item))
            .filter(|item| self.show_completed || !item.done)
            .collect();
        match self.sort {
            None | Some(SortOrder::Added) => {}
            Some(SortOrder::Title) => shown.sort_by(|a, b| a.title.cmp(&b.title)),
            Some(SortOrder::OpenFirst) => shown.sort_by_key(|item| item.done),
        }
        shown
    }

    fn item(&self, id: ItemId) -> Option<&Item> {
        self.items.iter().find(|item| item.id == id)
    }

    fn next_id(&self) -> ItemId {
        let highest = self.items.iter().map(|item| item.id.0).max().unwrap_or(0);
        ItemId(highest.saturating_add(1))
    }

    fn load(&mut self) -> Task<Message> {
        self.loading = true;
        let store = Arc::clone(&self.store);
        Task::perform(
            LoadTodos::task(async move { store.load() }),
            Message::Loaded,
        )
    }

    fn save(&self) -> Task<Message> {
        let store = Arc::clone(&self.store);
        let items = self.items.clone();
        Task::perform(
            SaveTodos::task(async move { store.save(&items) }),
            Message::Saved,
        )
    }

    /// Applies one message.
    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::DraftChanged(draft) => {
                self.draft = draft;
                Task::none()
            }
            Message::Add => self.add(),
            Message::Toggle(id, done) => {
                let Some(item) = self.items.iter_mut().find(|item| item.id == id) else {
                    return Task::none();
                };
                item.done = done;
                self.save()
            }
            Message::AskDelete(id) => {
                if self.item(id).is_some() {
                    self.confirming = Some(id);
                }
                Task::none()
            }
            Message::ConfirmDelete => {
                let Some(id) = self.confirming.take() else {
                    return Task::none();
                };
                self.items.retain(|item| item.id != id);
                self.save()
            }
            Message::CancelDelete => {
                self.confirming = None;
                Task::none()
            }
            Message::Filter(filter) => {
                self.filter = filter;
                Task::none()
            }
            Message::ShowCompleted(on) => {
                self.show_completed = on;
                Task::none()
            }
            Message::Sort(order) => {
                self.sort = Some(order);
                Task::none()
            }
            Message::Reload => self.load(),
            Message::Loaded(result) => {
                self.loading = false;
                match result {
                    Ok(items) => {
                        self.items = items;
                        self.error = None;
                    }
                    Err(error) => self.error = Some(error),
                }
                Task::none()
            }
            Message::Saved(result) => {
                match result {
                    Ok(()) => {
                        self.error = None;
                        self.toasts_shown += 1;
                        self.toast = Some(self.toasts_shown);
                    }
                    Err(error) => self.error = Some(error),
                }
                Task::none()
            }
            Message::HideToast(number) => {
                if self.toast == Some(number) {
                    self.toast = None;
                }
                Task::none()
            }
            Message::FocusNext => iced::widget::operation::focus_next(),
            Message::FocusPrevious => iced::widget::operation::focus_previous(),
        }
    }

    fn add(&mut self) -> Task<Message> {
        let title = self.draft.trim();
        if title.is_empty() {
            return Task::none();
        }
        let item = Item::new(self.next_id().0, title);
        self.items.push(item);
        self.draft.clear();
        self.save()
    }

    /// Tab focus, and the toast's timer while it is up.
    pub fn subscription(&self) -> Subscription<Message> {
        let tab = keyboard::listen().filter_map(|event| match event {
            keyboard::Event::KeyPressed {
                key: Key::Named(key::Named::Tab),
                modifiers,
                ..
            } => Some(if modifiers.shift() {
                Message::FocusPrevious
            } else {
                Message::FocusNext
            }),
            _ => None,
        });
        let Some(number) = self.toast else {
            return tab;
        };
        let toast = iced::time::every(TOAST_FOR)
            .with(number)
            .map(|(number, _)| Message::HideToast(number));
        Subscription::batch([tab, toast])
    }

    /// The window title.
    #[must_use]
    pub fn title(&self) -> String {
        "Todo".to_owned()
    }
}

/// The todo list as a program over `store`, plain or annotated.
// --8<-- [start:program]
pub fn program(
    store: Box<dyn Store>,
    annotations: Annotations,
) -> iced::Application<impl iced::Program<State = Todo, Message = Message, Theme = iced::Theme>> {
    let store: Arc<dyn Store> = Arc::from(store);
    iced::application(
        move || Todo::boot(Arc::clone(&store), annotations),
        Todo::update,
        Todo::view,
    )
    .title(Todo::title)
    .subscription(Todo::subscription)
}
// --8<-- [end:program]

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::MockStore;

    fn quiet_store() -> Arc<dyn Store> {
        let mut store = MockStore::new();
        store.expect_load().never();
        store.expect_save().never();
        Arc::new(store)
    }

    fn with_items(titles: &[&str]) -> Todo {
        let mut todo = Todo::new(quiet_store(), Annotations::On);
        let items = titles
            .iter()
            .zip(1..)
            .map(|(title, id)| Item::new(id, *title))
            .collect();
        let _ = todo.update(Message::Loaded(Ok(items)));
        todo
    }

    fn titles(todo: &Todo) -> Vec<&str> {
        todo.visible()
            .iter()
            .map(|item| item.title.as_str())
            .collect()
    }

    #[test]
    fn booting_starts_a_load_without_touching_the_store_yet() {
        let (todo, _load) = Todo::boot(quiet_store(), Annotations::Off);
        assert!(todo.loading());
        assert!(todo.items().is_empty());
    }

    #[test]
    fn a_load_replaces_the_items_and_clears_loading() {
        let todo = with_items(&["Buy milk", "Water the beans"]);
        assert!(!todo.loading());
        assert_eq!(titles(&todo), ["Buy milk", "Water the beans"]);
    }

    #[test]
    fn a_failed_load_keeps_the_items_and_records_the_error() {
        let mut todo = with_items(&["Buy milk"]);
        let _ = todo.update(Message::Loaded(Err(StoreError::Io("gone".to_owned()))));
        assert_eq!(titles(&todo), ["Buy milk"]);
        assert_eq!(todo.error(), Some(&StoreError::Io("gone".to_owned())));
    }

    #[test]
    fn adding_appends_with_the_next_id_and_clears_the_draft() {
        let mut todo = with_items(&["Buy milk"]);
        let _ = todo.update(Message::DraftChanged("  Sow the leeks ".to_owned()));
        let _ = todo.update(Message::Add);
        assert_eq!(todo.draft(), "");
        assert_eq!(todo.items().last().map(|item| item.id), Some(ItemId(2)));
        assert_eq!(titles(&todo), ["Buy milk", "Sow the leeks"]);
    }

    #[test]
    fn adding_a_blank_draft_does_nothing() {
        let mut todo = with_items(&[]);
        let _ = todo.update(Message::DraftChanged("   ".to_owned()));
        let _ = todo.update(Message::Add);
        assert!(todo.items().is_empty());
    }

    #[test]
    fn deleting_asks_first_and_cancel_keeps_the_item() {
        let mut todo = with_items(&["Buy milk"]);
        let _ = todo.update(Message::AskDelete(ItemId(1)));
        assert_eq!(todo.confirming(), Some(ItemId(1)));
        let _ = todo.update(Message::CancelDelete);
        assert_eq!(todo.confirming(), None);
        assert_eq!(titles(&todo), ["Buy milk"]);
    }

    #[test]
    fn confirming_deletes_the_item() {
        let mut todo = with_items(&["Buy milk", "Water the beans"]);
        let _ = todo.update(Message::AskDelete(ItemId(1)));
        let _ = todo.update(Message::ConfirmDelete);
        assert_eq!(todo.confirming(), None);
        assert_eq!(titles(&todo), ["Water the beans"]);
    }

    #[test]
    fn asking_to_delete_an_unknown_item_opens_nothing() {
        let mut todo = with_items(&["Buy milk"]);
        let _ = todo.update(Message::AskDelete(ItemId(9)));
        assert_eq!(todo.confirming(), None);
    }

    #[test]
    fn filters_and_show_completed_narrow_the_list() {
        let mut todo = with_items(&["Buy milk", "Water the beans"]);
        let _ = todo.update(Message::Toggle(ItemId(1), true));
        let _ = todo.update(Message::Filter(Filter::Active));
        assert_eq!(titles(&todo), ["Water the beans"]);
        let _ = todo.update(Message::Filter(Filter::Completed));
        assert_eq!(titles(&todo), ["Buy milk"]);
        let _ = todo.update(Message::ShowCompleted(false));
        assert!(titles(&todo).is_empty());
    }

    #[test]
    fn sorting_reorders_only_the_view() {
        let mut todo = with_items(&["Water the beans", "Buy milk"]);
        let _ = todo.update(Message::Toggle(ItemId(1), true));
        let _ = todo.update(Message::Sort(SortOrder::Title));
        assert_eq!(titles(&todo), ["Buy milk", "Water the beans"]);
        let _ = todo.update(Message::Sort(SortOrder::OpenFirst));
        assert_eq!(titles(&todo), ["Buy milk", "Water the beans"]);
        let _ = todo.update(Message::Sort(SortOrder::Added));
        assert_eq!(titles(&todo), ["Water the beans", "Buy milk"]);
        assert_eq!(todo.items()[0].title, "Water the beans");
    }

    #[test]
    fn a_save_shows_the_toast_until_its_own_timer_fires() {
        let mut todo = with_items(&[]);
        let _ = todo.update(Message::Saved(Ok(())));
        assert!(todo.toast_shown());
        let _ = todo.update(Message::Saved(Ok(())));
        let _ = todo.update(Message::HideToast(1));
        assert!(
            todo.toast_shown(),
            "an older toast's timer leaves a newer toast up"
        );
        let _ = todo.update(Message::HideToast(2));
        assert!(!todo.toast_shown());
    }

    #[test]
    fn a_failed_save_shows_no_toast() {
        let mut todo = with_items(&[]);
        let _ = todo.update(Message::Saved(Err(StoreError::Io("full".to_owned()))));
        assert!(!todo.toast_shown());
        assert!(todo.error().is_some());
    }

    #[test]
    fn toggling_an_unknown_item_changes_nothing() {
        let mut todo = with_items(&["Buy milk"]);
        let _ = todo.update(Message::Toggle(ItemId(5), true));
        assert!(!todo.items()[0].done);
    }

    #[test]
    fn ids_render_as_kebab_case_and_format_delete() {
        assert_eq!(Ids::NewItem.test_id(), "new-item");
        assert_eq!(Ids::TodoList.test_id(), "todo-list");
        assert_eq!(Ids::Delete(ItemId(3)).test_id(), "delete-3");
    }
}
