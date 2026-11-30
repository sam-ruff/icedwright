//! An app built from iced-cube components. Its tests turn on iced-cube's `icedwright` feature,
//! so the components report their own roles and states; the app's `semantic(..)` wrappers add
//! the names and test ids only it knows, and annotate the parts it builds itself.

pub mod library;
pub mod outline;
mod view;

use std::collections::BTreeMap;
use std::fmt;
use std::sync::Arc;

use iced::{Font, Subscription, Task};
use iced_cube::application::command_palette;
use iced_cube::data::virtual_list;
use iced_cube::layout::split_pane;
use iced_cube::navigation::{command, document_tabs, sidebar};
use iced_cube::overlay::{context_menu, dropdown_menu, toast};
use icedwright_probe::{Messages, NamedTask as _, TaskName, TestId};

use library::{Entry, Library, LibraryError, LoadChildren, LoadDocument, LoadRoots, NodeId};
use outline::{Outline, Toggled};

/// Typed test ids for the view and the tests.
#[derive(Debug, Clone, Copy, PartialEq, Eq, TestId)]
pub enum Ids {
    Tree,
    #[test_id("tree-row-{0}")]
    TreeRow(NodeId),
    Documents,
    Sections,
    FileMenu,
    StatusSelect,
    TitleField,
    Page,
    Rows,
    Reading,
    ConfirmArchive,
    PlainDialog,
}

/// The pages the sidebar switches between.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Section {
    Library,
    Controls,
    Rows,
    Reading,
}

impl Section {
    pub const ALL: [Section; 4] = [
        Section::Library,
        Section::Controls,
        Section::Rows,
        Section::Reading,
    ];

    /// The name shown in the sidebar and given to the page.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Section::Library => "Library",
            Section::Controls => "Controls",
            Section::Rows => "Rows",
            Section::Reading => "Reading",
        }
    }
}

/// The three values of the "Status" select.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Draft,
    Review,
    Published,
}

impl Status {
    pub const ALL: [Status; 3] = [Status::Draft, Status::Review, Status::Published];
}

impl fmt::Display for Status {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Status::Draft => "Draft",
            Status::Review => "Review",
            Status::Published => "Published",
        })
    }
}

/// Items of a tree row's context menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowAction {
    Open,
    Archive,
}

/// Items of the "File" dropdown menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileAction {
    NewDocument,
    CloseAll,
}

/// Commands in the palette.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    ShowLibrary,
    ShowControls,
    ShowRows,
    ShowReading,
}

#[derive(Debug, Clone, Messages)]
pub enum Message {
    RootsLoaded(Result<Vec<Entry>, LibraryError>),
    Toggle(NodeId),
    RowPressed(NodeId),
    RowEntered(NodeId),
    RowReleased(NodeId),
    ChildrenLoaded(NodeId, Result<Vec<Entry>, LibraryError>),
    DocumentLoaded(NodeId, Result<String, LibraryError>),
    RowMenu(context_menu::Event<RowAction, NodeId>),
    ArchiveConfirmed,
    ArchiveCancelled,
    Tabs(document_tabs::Event<NodeId>),
    Nav(sidebar::Event<Section>),
    FileMenu(dropdown_menu::Event<FileAction>),
    PopoverToggled,
    PopoverDismissed,
    StatusChosen(Status),
    TitleChanged(String),
    Palette(command_palette::Event<Command>),
    Notify,
    Toast(toast::Event),
    Panes(split_pane::Event),
    Rows(virtual_list::Event<String>),
    TextSelected(String),
    OpenPlainDialog,
    ClosePlainDialog,
}

/// The app's state.
pub struct Cube {
    library: Arc<dyn Library>,
    outline: Outline,
    selected: Option<NodeId>,
    dragging: Option<NodeId>,
    drop_target: Option<NodeId>,
    row_menu: context_menu::State<RowAction, NodeId>,
    confirm_archive: Option<NodeId>,
    tabs: document_tabs::State<NodeId>,
    documents: BTreeMap<NodeId, String>,
    nav: sidebar::State<Section>,
    section: Section,
    file_menu: dropdown_menu::State<FileAction>,
    popover_open: bool,
    status: Status,
    title: String,
    palette: command_palette::State<Command>,
    toasts: toast::State,
    panes: split_pane::State,
    rows: virtual_list::State<String>,
    chosen_row: Option<String>,
    selection: Option<String>,
    plain_dialog: bool,
    error: Option<String>,
}

impl fmt::Debug for Cube {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Cube")
            .field("outline", &self.outline)
            .field("selected", &self.selected)
            .field("section", &self.section)
            .field("status", &self.status)
            .field("title", &self.title)
            .finish_non_exhaustive()
    }
}

/// How many rows the virtual list holds.
pub const ROW_COUNT: usize = 500;

/// The validation error the title field shows while it is empty.
pub const TITLE_REQUIRED: &str = "Title is required";

impl Cube {
    fn new(library: Arc<dyn Library>) -> (Self, Task<Message>) {
        let cube = Self {
            library,
            outline: Outline::default(),
            selected: None,
            dragging: None,
            drop_target: None,
            row_menu: context_menu::State::new([
                dropdown_menu::item(RowAction::Open, "Open"),
                dropdown_menu::item(RowAction::Archive, "Archive").destructive(true),
            ]),
            confirm_archive: None,
            tabs: document_tabs::State::new([]),
            documents: BTreeMap::new(),
            nav: sidebar::State::new([sidebar::group(
                "Workspace",
                Section::ALL.map(|section| sidebar::item(section, section.label())),
            )])
            .with_active(Section::Library),
            section: Section::Library,
            file_menu: dropdown_menu::State::new([
                dropdown_menu::item(FileAction::NewDocument, "New document"),
                dropdown_menu::item(FileAction::CloseAll, "Close all tabs"),
            ]),
            popover_open: false,
            status: Status::Draft,
            title: String::new(),
            palette: command_palette::State::new([command::group(
                "Go to",
                [
                    command::item(Command::ShowLibrary, "Show library"),
                    command::item(Command::ShowControls, "Show controls"),
                    command::item(Command::ShowRows, "Show rows"),
                    command::item(Command::ShowReading, "Show reading"),
                ],
            )]),
            toasts: toast::State::new(),
            panes: split_pane::State::new(0.35),
            rows: virtual_list::State::new((1..=ROW_COUNT).map(|n| format!("Row {n}"))),
            chosen_row: None,
            selection: None,
            plain_dialog: false,
            error: None,
        };
        let task = cube.load_roots();
        (cube, task)
    }

    fn load_roots(&self) -> Task<Message> {
        Task::perform(fetch_roots(Arc::clone(&self.library)), Message::RootsLoaded)
    }

    fn load_children(&self, parent: NodeId) -> Task<Message> {
        Task::perform(
            fetch_children(Arc::clone(&self.library), parent),
            move |result| Message::ChildrenLoaded(parent, result),
        )
    }

    fn open_document(&mut self, id: NodeId) -> Task<Message> {
        let Some(label) = self.outline.label(id) else {
            return Task::none();
        };
        if self.outline.is_folder(id) {
            return Task::none();
        }
        self.tabs.open(document_tabs::document(id, label));
        if self.documents.contains_key(&id) {
            return Task::none();
        }
        Task::perform(
            fetch_document(Arc::clone(&self.library), id),
            move |result| Message::DocumentLoaded(id, result),
        )
    }

    fn show(&mut self, section: Section) {
        self.section = section;
        let _ = self.nav.update(sidebar::Event::Activate(section));
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::RootsLoaded(Ok(roots)) => {
                self.error = None;
                self.outline.set_roots(roots);
            }
            Message::RootsLoaded(Err(error)) => self.error = Some(error.to_string()),
            Message::Toggle(id) => {
                if let Toggled::Load(parent) = self.outline.toggle(id) {
                    return self.load_children(parent);
                }
            }
            Message::ChildrenLoaded(parent, Ok(children)) => {
                self.outline.attach(parent, children);
            }
            Message::ChildrenLoaded(parent, Err(error)) => {
                self.error = Some(error.to_string());
                self.outline.load_failed(parent);
            }
            Message::RowPressed(id) => {
                self.dragging = Some(id);
                self.drop_target = None;
            }
            Message::RowEntered(id) => {
                if self.dragging.is_some() {
                    self.drop_target = Some(id);
                }
            }
            Message::RowReleased(id) => return self.release(id),
            Message::DocumentLoaded(id, Ok(body)) => {
                self.documents.insert(id, body);
            }
            Message::DocumentLoaded(_, Err(error)) => self.error = Some(error.to_string()),
            Message::RowMenu(event) => return self.row_menu_event(event),
            Message::ArchiveConfirmed => {
                let Some(id) = self.confirm_archive.take() else {
                    return Task::none();
                };
                let label = self.outline.label(id).unwrap_or_default().to_owned();
                let _ = self.tabs.close(&[id]);
                self.outline.remove(id);
                if self.selected == Some(id) {
                    self.selected = None;
                }
                let _ = self.toasts.push(toast::toast(format!("Archived {label}")));
            }
            Message::ArchiveCancelled => self.confirm_archive = None,
            Message::Tabs(event) => {
                if let Some(document_tabs::Output::CloseRequested(ids)) = self.tabs.update(event) {
                    let _ = self.tabs.close(&ids);
                }
            }
            Message::Nav(event) => {
                if let Some(sidebar::Output::Activated(section)) = self.nav.update(event) {
                    self.section = section;
                }
            }
            Message::FileMenu(event) => {
                let Some(dropdown_menu::Output::Activated(action)) = self.file_menu.update(event)
                else {
                    return Task::none();
                };
                match action {
                    FileAction::NewDocument => {
                        let _ = self.toasts.push(toast::toast("New document"));
                    }
                    FileAction::CloseAll => {
                        let open: Vec<NodeId> =
                            self.tabs.documents().iter().map(|doc| doc.id).collect();
                        let _ = self.tabs.close(&open);
                    }
                }
            }
            Message::PopoverToggled => self.popover_open = !self.popover_open,
            Message::PopoverDismissed => self.popover_open = false,
            Message::StatusChosen(status) => self.status = status,
            Message::TitleChanged(title) => self.title = title,
            Message::Palette(event) => {
                if let Some(command_palette::Output::Activated(command)) =
                    self.palette.update(event)
                {
                    self.show(match command {
                        Command::ShowLibrary => Section::Library,
                        Command::ShowControls => Section::Controls,
                        Command::ShowRows => Section::Rows,
                        Command::ShowReading => Section::Reading,
                    });
                }
            }
            Message::Notify => {
                let _ = self.toasts.push(toast::toast("Saved"));
            }
            Message::Toast(event) => {
                let _ = self.toasts.update(event);
            }
            Message::Panes(event) => {
                let _ = self.panes.update(event);
            }
            Message::Rows(event) => {
                if let Some(virtual_list::Output::Selected(indices)) = self.rows.update(event) {
                    self.chosen_row = indices
                        .first()
                        .and_then(|index| self.rows.get(*index))
                        .cloned();
                }
            }
            Message::TextSelected(text) => self.selection = Some(text),
            Message::OpenPlainDialog => self.plain_dialog = true,
            Message::ClosePlainDialog => self.plain_dialog = false,
        }
        Task::none()
    }

    /// A release on a row: a drop when another row was pressed, otherwise a click.
    fn release(&mut self, id: NodeId) -> Task<Message> {
        let dragged = self.dragging.take();
        self.drop_target = None;
        match dragged {
            Some(source) if source != id => {
                let _ = self.outline.reorder(source, id);
                Task::none()
            }
            _ => {
                self.selected = Some(id);
                self.open_document(id)
            }
        }
    }

    fn row_menu_event(&mut self, event: context_menu::Event<RowAction, NodeId>) -> Task<Message> {
        let Some(dropdown_menu::Output::Activated(action)) = self.row_menu.update(event) else {
            return Task::none();
        };
        let Some(&target) = self.row_menu.target() else {
            return Task::none();
        };
        match action {
            RowAction::Open => {
                self.selected = Some(target);
                self.open_document(target)
            }
            RowAction::Archive => {
                self.confirm_archive = Some(target);
                Task::none()
            }
        }
    }

    fn title_error(&self) -> Option<&'static str> {
        self.title.trim().is_empty().then_some(TITLE_REQUIRED)
    }

    fn subscription(&self) -> Subscription<Message> {
        toast::timer(&self.toasts).map(Message::Toast)
    }

    #[must_use]
    pub fn outline(&self) -> &Outline {
        &self.outline
    }

    #[must_use]
    pub fn section(&self) -> Section {
        self.section
    }

    #[must_use]
    pub fn status(&self) -> Status {
        self.status
    }

    #[must_use]
    pub fn selected(&self) -> Option<NodeId> {
        self.selected
    }

    #[must_use]
    pub fn open_tabs(&self) -> Vec<NodeId> {
        self.tabs.documents().iter().map(|doc| doc.id).collect()
    }
}

fn fetch_roots(
    library: Arc<dyn Library>,
) -> impl Future<Output = Result<Vec<Entry>, LibraryError>> + Send + 'static {
    LoadRoots::task(async move { library.children(None) })
}

fn fetch_children(
    library: Arc<dyn Library>,
    parent: NodeId,
) -> impl Future<Output = Result<Vec<Entry>, LibraryError>> + Send + 'static {
    LoadChildren::task(async move { library.children(Some(parent)) })
        .detail(move || parent.to_string())
}

fn fetch_document(
    library: Arc<dyn Library>,
    id: NodeId,
) -> impl Future<Output = Result<String, LibraryError>> + Send + 'static {
    LoadDocument::task(async move { library.document(id) }).detail(move || id.to_string())
}

/// The app, with its tree and documents from `library`.
pub fn program(
    library: Box<dyn Library>,
) -> iced::Application<impl iced::Program<State = Cube, Message = Message, Theme = iced::Theme>> {
    // iced-cube's semibold text is its base font at a heavier weight; Inter is bundled with
    // icedwright, so headings never fall back to a machine font.
    let _ = iced_cube::theme::set_font(Font::with_name("Inter"));
    let library: Arc<dyn Library> = Arc::from(library);
    iced::application(
        move || Cube::new(Arc::clone(&library)),
        Cube::update,
        Cube::view,
    )
    .title("Cube")
    .subscription(Cube::subscription)
    .default_font(Font::with_name("Inter"))
}

#[cfg(test)]
mod tests;
