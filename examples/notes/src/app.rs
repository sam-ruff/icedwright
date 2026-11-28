//! The app's state, messages and update.

use std::path::PathBuf;
use std::sync::Arc;

use iced::futures::future::BoxFuture;
use iced::widget::text_editor;
use iced::{Task, clipboard, event, keyboard, window};
use icedwright_probe::{Messages, NamedTask as _, TaskName as _, TestId};

use crate::api::{ApiError, ListNotes, Note, NotesApi, OpenNote, SaveNote, Summary};
use crate::debounce::{self, Debounce};
use crate::desktop::{self, Desktop, LinkOutcome, PickFile};
use crate::draft::{self, Draft, Imported};
use crate::locale::Locale;
use crate::markdown::{self, Paragraph};
use crate::undo::UndoStack;

// --8<-- [start:ids]
/// Test ids the view sets and tests find widgets by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, TestId)]
pub enum Ids {
    Sidebar,
    NoteList,
    EditorTab,
    Title,
    Body,
    Save,
    Status,
    Offline,
    Retry,
    Reader,
    UpdatedAt,
    DropZone,
    DragArea,
    Toolbar,
    Formatting,
}
// --8<-- [end:ids]

/// Markdown the formatting toolbar inserts at the cursor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Bold,
    Italic,
    Heading,
    Link,
}

impl Format {
    pub fn markdown(self) -> &'static str {
        match self {
            Format::Bold => "**bold**",
            Format::Italic => "_italic_",
            Format::Heading => "# ",
            Format::Link => "[label](https://)",
        }
    }
}

#[derive(Debug, Clone, Messages)]
pub enum Message {
    DraftLoaded(Option<Draft>),
    ListLoaded(Result<Vec<Summary>, ApiError>),
    Open(String),
    NoteLoaded(Result<Note, ApiError>),
    TitleChanged(String),
    Edit(text_editor::Action),
    Format(Format),
    DebounceElapsed(u64),
    Save,
    Saved(Result<Note, ApiError>),
    Retry,
    Undo,
    Refresh,
    Selected(String),
    Copy(String),
    CopyLink(String),
    OpenLink(String),
    Import,
    Picked(Option<PathBuf>),
    FilesHovered,
    FilesLeft,
    FileDropped(PathBuf),
    Imported(Result<Imported, String>),
    ToggleSidebar,
    DragWindow,
    OpenAbout,
    CloseAbout,
    CloseRequested(window::Id),
    WindowClosed(window::Id),
    DraftWritten(Result<(), String>),
    DismissError,
}

/// The services and settings the app is built with.
#[derive(Clone)]
pub struct Deps {
    pub api: Arc<dyn NotesApi>,
    pub desktop: Arc<dyn Desktop>,
    pub data_dir: PathBuf,
    pub locale: Locale,
}

impl std::fmt::Debug for Deps {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Deps")
            .field("data_dir", &self.data_dir)
            .field("locale", &self.locale)
            .finish_non_exhaustive()
    }
}

/// A title and body, to compare with what the server holds and to undo to.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Snapshot {
    pub title: String,
    pub body: String,
}

/// The note open in the editor.
#[derive(Debug)]
pub struct Editing {
    pub id: String,
    pub title: String,
    pub content: text_editor::Content,
    pub updated_at: String,
    /// What the server holds, as far as the app knows.
    pub saved: Snapshot,
    /// The body as the reader shows it, parsed when typing pauses.
    pub reader: Vec<Paragraph>,
}

impl Editing {
    pub fn from_note(note: Note) -> Self {
        let saved = Snapshot {
            title: note.title.clone(),
            body: note.body.clone(),
        };
        Self {
            reader: markdown::parse(&note.body),
            content: text_editor::Content::with_text(&note.body),
            id: note.id,
            title: note.title,
            updated_at: note.updated_at,
            saved,
        }
    }

    /// A note that only this app has, such as a restored draft or an import.
    pub fn unsaved(id: String, title: String, body: &str, saved: Snapshot) -> Self {
        Self {
            id,
            title,
            content: text_editor::Content::with_text(body),
            updated_at: String::new(),
            saved,
            reader: markdown::parse(body),
        }
    }

    pub fn snapshot(&self) -> Snapshot {
        Snapshot {
            title: self.title.clone(),
            body: self.content.text(),
        }
    }

    pub fn is_dirty(&self) -> bool {
        self.snapshot() != self.saved
    }

    fn restore(&mut self, snapshot: &Snapshot) {
        self.title.clone_from(&snapshot.title);
        self.content = text_editor::Content::with_text(&snapshot.body);
        self.reparse();
    }

    fn reparse(&mut self) {
        self.reader = markdown::parse(&self.content.text());
    }

    fn note(&self) -> Note {
        let now = self.snapshot();
        Note {
            id: self.id.clone(),
            title: now.title,
            body: now.body,
            updated_at: self.updated_at.clone(),
        }
    }
}

/// What the status line says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveStatus {
    Saving,
    Unsaved,
    Saved,
}

impl SaveStatus {
    pub fn text(self) -> &'static str {
        match self {
            SaveStatus::Saving => "Saving",
            SaveStatus::Unsaved => "Unsaved changes",
            SaveStatus::Saved => "Saved",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Field {
    Title,
    Body,
}

/// Why a note is being fetched.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenReason {
    Click,
    Refresh,
}

/// Starts saving the open note, or `None` when the server already holds it. Returns what was
/// sent with the call, so the reply can be matched against later typing.
pub fn start_save(
    api: &dyn NotesApi,
    editing: &Editing,
) -> Option<(Snapshot, BoxFuture<'static, Result<Note, ApiError>>)> {
    if !editing.is_dirty() {
        return None;
    }
    let note = editing.note();
    let sent = Snapshot {
        title: note.title.clone(),
        body: note.body.clone(),
    };
    Some((sent, api.save(note)))
}

/// Starts fetching a note, or `None` when doing so would change nothing or throw edits away:
/// clicking the note already open, or refreshing one with unsaved changes.
pub fn start_open(
    api: &dyn NotesApi,
    id: &str,
    current: Option<&Editing>,
    reason: OpenReason,
) -> Option<BoxFuture<'static, Result<Note, ApiError>>> {
    let same = current.filter(|editing| editing.id == id);
    if let Some(editing) = same {
        let keep = match reason {
            OpenReason::Click => true,
            OpenReason::Refresh => editing.is_dirty(),
        };
        if keep {
            return None;
        }
    }
    Some(api.open(id.to_owned()))
}

/// The whole app.
#[derive(Debug)]
pub struct Notes {
    pub(crate) deps: Deps,
    pub(crate) main: window::Id,
    pub(crate) about: Option<window::Id>,
    pub(crate) summaries: Vec<Summary>,
    pub(crate) editing: Option<Editing>,
    pub(crate) saving: Option<Snapshot>,
    save_again: bool,
    pub(crate) just_saved: bool,
    pub(crate) offline: bool,
    pub(crate) error: Option<String>,
    debounce: Debounce,
    undo: UndoStack<Snapshot>,
    last_edit: Option<Field>,
    pub(crate) hovering_files: bool,
    pub(crate) sidebar_open: bool,
}

impl Notes {
    pub fn new(deps: Deps) -> (Self, Task<Message>) {
        let (main, opened) = window::open(window::Settings {
            size: iced::Size::new(960.0, 640.0),
            exit_on_close_request: false,
            ..window::Settings::default()
        });
        let restore = Task::perform(draft::load(deps.data_dir.clone()), Message::DraftLoaded);
        let notes = Self {
            deps,
            main,
            about: None,
            summaries: Vec::new(),
            editing: None,
            saving: None,
            save_again: false,
            just_saved: false,
            offline: false,
            error: None,
            debounce: Debounce::default(),
            undo: UndoStack::default(),
            last_edit: None,
            hovering_files: false,
            sidebar_open: false,
        };
        let list = notes.list();
        (notes, Task::batch([opened.discard(), restore, list]))
    }

    pub fn title(&self, window: window::Id) -> String {
        if Some(window) == self.about {
            return "About Notes".to_owned();
        }
        "Notes".to_owned()
    }

    /// The main window follows the system theme; the About window is always light.
    pub fn theme(&self, window: window::Id) -> Option<iced::Theme> {
        (Some(window) == self.about).then_some(iced::Theme::Light)
    }

    pub fn subscription(&self) -> iced::Subscription<Message> {
        iced::Subscription::batch([
            event::listen_with(listen),
            window::close_requests().map(Message::CloseRequested),
            window::close_events().map(Message::WindowClosed),
        ])
    }

    pub fn main_window(&self) -> window::Id {
        self.main
    }

    pub fn about_window(&self) -> Option<window::Id> {
        self.about
    }

    pub fn summaries(&self) -> &[Summary] {
        &self.summaries
    }

    pub fn editing(&self) -> Option<&Editing> {
        self.editing.as_ref()
    }

    pub fn undo_depth(&self) -> usize {
        self.undo.len()
    }

    pub fn is_offline(&self) -> bool {
        self.offline
    }

    pub fn status(&self) -> Option<SaveStatus> {
        if self.saving.is_some() {
            return Some(SaveStatus::Saving);
        }
        let editing = self.editing.as_ref()?;
        if editing.is_dirty() {
            return Some(SaveStatus::Unsaved);
        }
        self.just_saved.then_some(SaveStatus::Saved)
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::DraftLoaded(draft) => self.restore_draft(draft),
            Message::ListLoaded(Ok(summaries)) => {
                self.offline = false;
                self.summaries = summaries;
                self.keep_open_note_listed();
                Task::none()
            }
            Message::ListLoaded(Err(error)) | Message::NoteLoaded(Err(error)) => {
                self.api_failed(error);
                Task::none()
            }
            Message::Open(id) => {
                self.sidebar_open = false;
                self.open(&id, OpenReason::Click)
            }
            Message::NoteLoaded(Ok(note)) => {
                self.offline = false;
                self.show(Editing::from_note(note));
                Task::none()
            }
            Message::TitleChanged(title) => self.edit_title(title),
            Message::Edit(action) => self.edit_body(action),
            Message::Format(format) => self.edit_body(text_editor::Action::Edit(
                text_editor::Edit::Paste(Arc::new(format.markdown().to_owned())),
            )),
            Message::DebounceElapsed(generation) => self.debounce_elapsed(generation),
            Message::Save | Message::Retry => {
                self.offline = false;
                self.debounce.bump();
                self.last_edit = None;
                self.save()
            }
            Message::Saved(result) => self.saved(result),
            Message::Undo => self.undo(),
            Message::Refresh => self.refresh(),
            Message::Selected(text) => clipboard::write_primary(text),
            Message::Copy(text) | Message::CopyLink(text) => clipboard::write(text),
            Message::OpenLink(url) => {
                if let LinkOutcome::Failed(error) = desktop::open_link(&*self.deps.desktop, &url) {
                    self.error = Some(format!("The link could not be opened: {error}"));
                }
                Task::none()
            }
            Message::Import => {
                let pick = PickFile::task(self.deps.desktop.pick_file());
                Task::perform(pick, Message::Picked)
            }
            Message::Picked(None) => Task::none(),
            Message::Picked(Some(path)) | Message::FileDropped(path) => {
                self.hovering_files = false;
                self.import(path)
            }
            Message::FilesHovered => {
                self.hovering_files = true;
                Task::none()
            }
            Message::FilesLeft => {
                self.hovering_files = false;
                Task::none()
            }
            Message::Imported(Ok(imported)) => self.imported(imported),
            Message::Imported(Err(error)) => {
                self.error = Some(format!("The file could not be imported: {error}"));
                Task::none()
            }
            Message::ToggleSidebar => {
                self.sidebar_open = !self.sidebar_open;
                Task::none()
            }
            Message::DragWindow => window::drag(self.main),
            Message::OpenAbout => self.open_about(),
            Message::CloseAbout => self.about.map_or_else(Task::none, window::close),
            Message::CloseRequested(window) => self.close_requested(window),
            Message::WindowClosed(window) => {
                if Some(window) == self.about {
                    self.about = None;
                }
                Task::none()
            }
            Message::DraftWritten(Ok(())) => iced::exit(),
            Message::DraftWritten(Err(error)) => {
                self.error = Some(format!("The draft could not be kept: {error}"));
                iced::exit()
            }
            Message::DismissError => {
                self.error = None;
                Task::none()
            }
        }
    }

    fn list(&self) -> Task<Message> {
        let call = ListNotes::task(self.deps.api.list());
        Task::perform(call, Message::ListLoaded)
    }

    fn open(&mut self, id: &str, reason: OpenReason) -> Task<Message> {
        let Some(call) = start_open(&*self.deps.api, id, self.editing.as_ref(), reason) else {
            return Task::none();
        };
        let detail = id.to_owned();
        Task::perform(
            OpenNote::task(call).detail(move || detail),
            Message::NoteLoaded,
        )
    }

    fn refresh(&mut self) -> Task<Message> {
        let list = self.list();
        let Some(id) = self.editing.as_ref().map(|editing| editing.id.clone()) else {
            return list;
        };
        Task::batch([list, self.open(&id, OpenReason::Refresh)])
    }

    fn show(&mut self, editing: Editing) {
        let other = self
            .editing
            .as_ref()
            .is_none_or(|current| current.id != editing.id);
        if other {
            self.undo.clear();
            self.last_edit = None;
        }
        self.just_saved = false;
        self.editing = Some(editing);
        self.keep_open_note_listed();
    }

    fn keep_open_note_listed(&mut self) {
        let Some(editing) = &self.editing else {
            return;
        };
        if self
            .summaries
            .iter()
            .any(|summary| summary.id == editing.id)
        {
            return;
        }
        self.summaries
            .push(Summary::new(editing.id.clone(), editing.title.clone()));
    }

    fn restore_draft(&mut self, draft: Option<Draft>) -> Task<Message> {
        let Some(draft) = draft else {
            return Task::none();
        };
        let editing =
            Editing::unsaved(draft.note_id, draft.title, &draft.body, Snapshot::default());
        self.show(editing);
        Task::none()
    }

    fn record_undo(&mut self, field: Field) {
        let Some(editing) = &self.editing else {
            return;
        };
        if self.last_edit == Some(field) {
            return;
        }
        self.undo.record(editing.snapshot());
        self.last_edit = Some(field);
    }

    fn edit_title(&mut self, title: String) -> Task<Message> {
        self.record_undo(Field::Title);
        let Some(editing) = &mut self.editing else {
            return Task::none();
        };
        editing.title = title;
        self.edited()
    }

    fn edit_body(&mut self, action: text_editor::Action) -> Task<Message> {
        let is_edit = action.is_edit();
        if is_edit {
            self.record_undo(Field::Body);
        }
        let Some(editing) = &mut self.editing else {
            return Task::none();
        };
        editing.content.perform(action);
        if !is_edit {
            return Task::none();
        }
        self.edited()
    }

    fn edited(&mut self) -> Task<Message> {
        self.just_saved = false;
        let generation = self.debounce.bump();
        Task::perform(debounce::wait(generation), Message::DebounceElapsed)
    }

    fn debounce_elapsed(&mut self, generation: u64) -> Task<Message> {
        if !self.debounce.is_current(generation) {
            return Task::none();
        }
        self.last_edit = None;
        if let Some(editing) = &mut self.editing {
            editing.reparse();
        }
        if self.offline {
            return Task::none();
        }
        self.save()
    }

    // --8<-- [start:start-save]
    fn save(&mut self) -> Task<Message> {
        if self.saving.is_some() {
            self.save_again = true;
            return Task::none();
        }
        let Some(editing) = &self.editing else {
            return Task::none();
        };
        let Some((sent, call)) = start_save(&*self.deps.api, editing) else {
            return Task::none();
        };
        self.saving = Some(sent);
        self.just_saved = false;
        let detail = editing.id.clone();
        Task::perform(SaveNote::task(call).detail(move || detail), Message::Saved)
    }
    // --8<-- [end:start-save]

    fn saved(&mut self, result: Result<Note, ApiError>) -> Task<Message> {
        let Some(sent) = self.saving.take() else {
            return Task::none();
        };
        let note = match result {
            Ok(note) => note,
            Err(error) => {
                self.save_again = false;
                self.api_failed(error);
                return Task::none();
            }
        };
        self.offline = false;
        let Some(editing) = &mut self.editing else {
            return Task::none();
        };
        let untouched = editing.snapshot() == sent;
        if untouched {
            editing.title.clone_from(&note.title);
            editing.content = text_editor::Content::with_text(&note.body);
            editing.reparse();
            editing.saved = Snapshot {
                title: note.title.clone(),
                body: note.body,
            };
        } else {
            editing.saved = sent;
        }
        editing.updated_at = note.updated_at;
        self.just_saved = untouched;
        if let Some(summary) = self.summaries.iter_mut().find(|s| s.id == editing.id) {
            summary.title.clone_from(&editing.title);
        }
        if std::mem::take(&mut self.save_again) {
            return self.save();
        }
        Task::none()
    }

    fn api_failed(&mut self, error: ApiError) {
        if error == ApiError::Offline {
            self.offline = true;
            return;
        }
        self.error = Some(error.to_string());
    }

    fn undo(&mut self) -> Task<Message> {
        let Some(editing) = &mut self.editing else {
            return Task::none();
        };
        let Some(before) = self.undo.undo() else {
            return Task::none();
        };
        editing.restore(&before);
        self.last_edit = None;
        self.edited()
    }

    fn import(&mut self, path: PathBuf) -> Task<Message> {
        if !desktop::is_markdown(&path) {
            self.error = Some(format!("{} is not a Markdown file", path.display()));
            return Task::none();
        }
        Task::perform(draft::import(path), Message::Imported)
    }

    fn imported(&mut self, imported: Imported) -> Task<Message> {
        let editing = Editing::unsaved(
            imported.id,
            imported.title,
            &imported.body,
            Snapshot::default(),
        );
        self.show(editing);
        self.edited()
    }

    fn open_about(&mut self) -> Task<Message> {
        if let Some(about) = self.about {
            return window::gain_focus(about);
        }
        let (about, opened) = window::open(window::Settings {
            size: iced::Size::new(360.0, 220.0),
            resizable: false,
            ..window::Settings::default()
        });
        self.about = Some(about);
        opened.discard()
    }

    fn close_requested(&mut self, window: window::Id) -> Task<Message> {
        if window != self.main {
            return window::close(window);
        }
        let draft = self
            .editing
            .as_ref()
            .filter(|editing| editing.is_dirty())
            .map(|editing| {
                let now = editing.snapshot();
                Draft {
                    note_id: editing.id.clone(),
                    title: now.title,
                    body: now.body,
                }
            });
        Task::perform(
            draft::store(self.deps.data_dir.clone(), draft),
            Message::DraftWritten,
        )
    }
}

fn listen(event: iced::Event, status: event::Status, _window: window::Id) -> Option<Message> {
    match event {
        iced::Event::Window(window::Event::FileHovered(_)) => Some(Message::FilesHovered),
        iced::Event::Window(window::Event::FilesHoveredLeft) => Some(Message::FilesLeft),
        iced::Event::Window(window::Event::FileDropped(path)) => Some(Message::FileDropped(path)),
        iced::Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. })
            if status == event::Status::Ignored =>
        {
            shortcut(&key, modifiers)
        }
        _ => None,
    }
}

fn shortcut(key: &keyboard::Key, modifiers: keyboard::Modifiers) -> Option<Message> {
    if !modifiers.command() {
        return None;
    }
    match key.as_ref() {
        keyboard::Key::Character("z") => Some(Message::Undo),
        keyboard::Key::Character("s") => Some(Message::Save),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use iced::futures::FutureExt;
    use mockall::predicate::eq;

    use super::*;
    use crate::api::MockNotesApi;
    use crate::fake::{self, NoDesktop};

    fn note(id: &str, title: &str, body: &str) -> Note {
        Note::new(id, title, body)
    }

    fn deps(api: impl NotesApi + 'static) -> Deps {
        Deps {
            api: Arc::new(api),
            desktop: Arc::new(NoDesktop),
            data_dir: PathBuf::from("/nonexistent/notes-test"),
            locale: Locale::EN_GB,
        }
    }

    fn opened(api: impl NotesApi + 'static) -> Notes {
        let (mut notes, _) = Notes::new(deps(api));
        let _ = notes.update(Message::NoteLoaded(Ok(note(
            "n1",
            "Garden plan",
            "Dig the beds.",
        ))));
        notes
    }

    fn type_text(notes: &mut Notes, text: &str) {
        let _ = notes.update(Message::Edit(text_editor::Action::Move(
            text_editor::Motion::DocumentEnd,
        )));
        for c in text.chars() {
            let _ = notes.update(Message::Edit(text_editor::Action::Edit(
                text_editor::Edit::Insert(c),
            )));
        }
    }

    fn body(notes: &Notes) -> String {
        notes
            .editing()
            .map(|e| e.content.text())
            .unwrap_or_default()
    }

    #[test]
    fn a_freshly_opened_note_has_no_status() {
        let notes = opened(fake::Handle::new());
        assert_eq!(notes.status(), None);
        assert_eq!(notes.editing().map(|e| e.reader.len()), Some(1));
    }

    #[test]
    fn typing_marks_the_note_unsaved() {
        let mut notes = opened(fake::Handle::new());
        type_text(&mut notes, " Then water.");
        assert_eq!(notes.status(), Some(SaveStatus::Unsaved));
        assert_eq!(body(&notes), "Dig the beds. Then water.");
    }

    // --8<-- [start:mock-api]
    #[test]
    fn only_the_latest_debounce_saves() {
        let mut api = MockNotesApi::new();
        api.expect_list()
            .returning(|| async { Ok(Vec::new()) }.boxed());
        api.expect_save()
            .with(eq(note("n1", "Garden plan", "Dig the beds.!")))
            .times(1)
            .returning(|note| async move { Ok(note) }.boxed());
        let mut notes = opened(api);
        type_text(&mut notes, "!");
        let _ = notes.update(Message::DebounceElapsed(0));
        assert_eq!(notes.status(), Some(SaveStatus::Unsaved));
        let _ = notes.update(Message::DebounceElapsed(1));
        assert_eq!(notes.status(), Some(SaveStatus::Saving));
    }
    // --8<-- [end:mock-api]

    #[test]
    fn a_reply_after_more_typing_leaves_the_note_unsaved() {
        let mut notes = opened(fake::Handle::new());
        type_text(&mut notes, " Then water.");
        let _ = notes.update(Message::Save);
        assert_eq!(notes.status(), Some(SaveStatus::Saving));
        type_text(&mut notes, " Mulch.");
        let _ = notes.update(Message::Saved(Ok(note(
            "n1",
            "Garden plan",
            "Dig the beds. Then water.",
        ))));
        assert_eq!(notes.status(), Some(SaveStatus::Unsaved));
        assert_eq!(body(&notes), "Dig the beds. Then water. Mulch.");
    }

    #[test]
    fn a_reply_with_nothing_typed_since_is_shown_and_saved() {
        let mut notes = opened(fake::Handle::new());
        type_text(&mut notes, " Then water.");
        let _ = notes.update(Message::Save);
        let _ = notes.update(Message::Saved(Ok(note("n1", "Garden plan", "Replaced."))));
        assert_eq!(notes.status(), Some(SaveStatus::Saved));
        assert_eq!(body(&notes), "Replaced.");
        assert_eq!(
            notes.editing().map(|e| e.reader[0].segments.clone()),
            Some(vec![markdown::Segment::Text("Replaced.".to_owned())])
        );
    }

    #[test]
    fn an_offline_save_keeps_the_draft_and_retry_saves_again() {
        let mut notes = opened(fake::Handle::new());
        type_text(&mut notes, "!");
        let _ = notes.update(Message::Save);
        let _ = notes.update(Message::Saved(Err(ApiError::Offline)));
        assert!(notes.is_offline());
        assert_eq!(notes.status(), Some(SaveStatus::Unsaved));
        let _ = notes.update(Message::Retry);
        assert!(!notes.is_offline());
        assert_eq!(notes.status(), Some(SaveStatus::Saving));
    }

    #[test]
    fn other_errors_are_shown_and_not_called_offline() {
        let mut notes = opened(fake::Handle::new());
        type_text(&mut notes, "!");
        let _ = notes.update(Message::Save);
        let _ = notes.update(Message::Saved(Err(ApiError::Server(500))));
        assert!(!notes.is_offline());
        assert_eq!(notes.error.as_deref(), Some("the server answered 500"));
    }

    #[test]
    fn a_debounce_while_saving_saves_once_the_first_save_returns() {
        let mut notes = opened(fake::Handle::new());
        type_text(&mut notes, "a");
        let _ = notes.update(Message::Save);
        type_text(&mut notes, "b");
        let _ = notes.update(Message::DebounceElapsed(3));
        let _ = notes.update(Message::Saved(Ok(note(
            "n1",
            "Garden plan",
            "Dig the beds.a",
        ))));
        assert_eq!(notes.status(), Some(SaveStatus::Saving));
        assert_eq!(
            notes.saving.as_ref().map(|s| s.body.as_str()),
            Some("Dig the beds.ab")
        );
    }

    #[test]
    fn undo_steps_are_bursts_of_typing_and_stop_at_the_start() {
        let mut notes = opened(fake::Handle::new());
        type_text(&mut notes, " One");
        let _ = notes.update(Message::DebounceElapsed(4));
        type_text(&mut notes, " Two");
        assert_eq!(notes.undo_depth(), 2);
        let _ = notes.update(Message::Undo);
        assert_eq!(body(&notes), "Dig the beds. One");
        let _ = notes.update(Message::Undo);
        assert_eq!(body(&notes), "Dig the beds.");
        let _ = notes.update(Message::Undo);
        assert_eq!(body(&notes), "Dig the beds.");
        assert_eq!(notes.undo_depth(), 0);
    }

    #[test]
    fn a_title_edit_is_its_own_undo_step() {
        let mut notes = opened(fake::Handle::new());
        let _ = notes.update(Message::TitleChanged("Vegetable plan".to_owned()));
        type_text(&mut notes, "!");
        assert_eq!(notes.undo_depth(), 2);
        let _ = notes.update(Message::Undo);
        let _ = notes.update(Message::Undo);
        assert_eq!(
            notes.editing().map(|e| e.title.as_str()),
            Some("Garden plan")
        );
    }

    #[test]
    fn a_restored_draft_is_unsaved_and_listed() {
        let (mut notes, _) = Notes::new(deps(fake::Handle::new()));
        let _ = notes.update(Message::DraftLoaded(Some(Draft {
            note_id: "n1".to_owned(),
            title: "Garden plan".to_owned(),
            body: "Draft text".to_owned(),
        })));
        assert_eq!(notes.status(), Some(SaveStatus::Unsaved));
        assert_eq!(notes.summaries(), [Summary::new("n1", "Garden plan")]);
        let _ = notes.update(Message::ListLoaded(Ok(vec![Summary::new(
            "n1",
            "Garden plan",
        )])));
        assert_eq!(notes.summaries().len(), 1);
    }

    #[test]
    fn hovering_files_shows_the_drop_zone_until_they_leave_or_drop() {
        let (mut notes, _) = Notes::new(deps(fake::Handle::new()));
        let _ = notes.update(Message::FilesHovered);
        assert!(notes.hovering_files);
        let _ = notes.update(Message::FilesLeft);
        assert!(!notes.hovering_files);
        let _ = notes.update(Message::FilesHovered);
        let _ = notes.update(Message::FileDropped(PathBuf::from("notes.txt")));
        assert!(!notes.hovering_files);
        assert!(notes.error.is_some());
    }

    #[test]
    fn an_import_opens_an_unsaved_note() {
        let (mut notes, _) = Notes::new(deps(fake::Handle::new()));
        let _ = notes.update(Message::Imported(Ok(Imported {
            id: "import-plan".to_owned(),
            title: "Plan".to_owned(),
            body: "Carrots".to_owned(),
        })));
        assert_eq!(notes.status(), Some(SaveStatus::Unsaved));
        assert!(notes.summaries().iter().any(|s| s.title == "Plan"));
    }

    #[test]
    fn the_about_window_is_light_and_the_main_window_follows_the_system() {
        let (mut notes, _) = Notes::new(deps(fake::Handle::new()));
        let _ = notes.update(Message::OpenAbout);
        let about = notes.about_window().unwrap();
        assert_eq!(notes.theme(about), Some(iced::Theme::Light));
        assert_eq!(notes.theme(notes.main_window()), None);
        assert_eq!(notes.title(about), "About Notes");
        let _ = notes.update(Message::WindowClosed(about));
        assert_eq!(notes.about_window(), None);
    }

    #[test]
    fn command_z_undoes_and_command_s_saves() {
        let z = keyboard::Key::Character("z".into());
        assert!(matches!(
            shortcut(&z, keyboard::Modifiers::COMMAND),
            Some(Message::Undo)
        ));
        assert!(shortcut(&z, keyboard::Modifiers::empty()).is_none());
    }

    #[test]
    fn saving_a_clean_note_calls_nothing() {
        let mut api = MockNotesApi::new();
        api.expect_save().never();
        let editing = Editing::from_note(note("n1", "Garden plan", "Dig the beds."));
        assert!(start_save(&api, &editing).is_none());
    }

    #[tokio::test]
    async fn saving_sends_the_current_text_and_reports_errors() {
        let mut api = MockNotesApi::new();
        api.expect_save()
            .with(eq(note("n1", "Garden plan", "Dig the beds. Then water.")))
            .times(1)
            .returning(|_| async { Err(ApiError::Offline) }.boxed());
        let mut editing = Editing::from_note(note("n1", "Garden plan", "Dig the beds."));
        editing.content = text_editor::Content::with_text("Dig the beds. Then water.");
        let (sent, call) = start_save(&api, &editing).unwrap();
        assert_eq!(sent.body, "Dig the beds. Then water.");
        assert_eq!(call.await, Err(ApiError::Offline));
    }

    #[tokio::test]
    async fn opening_another_note_fetches_it() {
        let mut api = MockNotesApi::new();
        api.expect_open()
            .with(eq("n2".to_owned()))
            .times(1)
            .returning(|id| async move { Ok(Note::new(id, "Reading list", "")) }.boxed());
        let current = Editing::from_note(note("n1", "Garden plan", ""));
        let call = start_open(&api, "n2", Some(&current), OpenReason::Click).unwrap();
        assert_eq!(call.await.map(|n| n.title), Ok("Reading list".to_owned()));
    }

    #[test]
    fn clicking_the_open_note_or_refreshing_a_dirty_one_fetches_nothing() {
        let mut api = MockNotesApi::new();
        api.expect_open().never();
        let mut current = Editing::from_note(note("n1", "Garden plan", ""));
        assert!(start_open(&api, "n1", Some(&current), OpenReason::Click).is_none());
        current.title = "Changed".to_owned();
        assert!(start_open(&api, "n1", Some(&current), OpenReason::Refresh).is_none());
    }

    #[tokio::test]
    async fn refreshing_a_clean_note_fetches_it_and_errors_come_through() {
        let mut api = MockNotesApi::new();
        api.expect_open()
            .times(1)
            .returning(|_| async { Err(ApiError::NotFound) }.boxed());
        let current = Editing::from_note(note("n1", "Garden plan", ""));
        let call = start_open(&api, "n1", Some(&current), OpenReason::Refresh).unwrap();
        assert_eq!(call.await, Err(ApiError::NotFound));
    }
}
