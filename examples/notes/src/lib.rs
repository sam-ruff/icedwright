//! Notes: a small networked notes app that icedwright's end-to-end tests drive.
//!
//! [`program`] builds the app from its services, so tests hand in fakes from [`fake`] and the
//! binary hands in the real server and desktop through [`run`].

pub mod api;
mod app;
pub mod debounce;
pub mod desktop;
pub mod draft;
pub mod fake;
pub mod locale;
pub mod markdown;
pub mod undo;
mod view;

use std::path::PathBuf;
use std::sync::Arc;

pub use api::NotesApi;
pub use app::{
    Deps, Editing, Format, Ids, Message, Notes, OpenReason, SaveStatus, Snapshot, start_open,
    start_save,
};
pub use desktop::Desktop;
pub use locale::Locale;
pub use view::NARROW;

/// The name the beyond.md samples use for [`Notes`].
pub type App = Notes;

// --8<-- [start:program]
/// The app, ready to run or to hand to a harness. It is a daemon so the About window can
/// have a view of its own; the main window opens at boot and closing it ends the app.
pub fn program(
    api: Box<dyn NotesApi>,
    desktop: Box<dyn Desktop>,
    data_dir: PathBuf,
    locale: Locale,
) -> iced::Daemon<impl iced::Program<State = Notes, Message = Message, Theme = iced::Theme>> {
    let deps = Deps {
        api: Arc::from(api),
        desktop: Arc::from(desktop),
        data_dir,
        locale,
    };
    iced::daemon(move || Notes::new(deps.clone()), Notes::update, Notes::view)
        .title(Notes::title)
        .theme(Notes::theme)
        .subscription(Notes::subscription)
}

/// Runs the app against the server in `NOTES_SERVER`, keeping drafts under
/// `$XDG_DATA_HOME/notes`.
pub fn run() -> iced::Result {
    let server =
        std::env::var("NOTES_SERVER").unwrap_or_else(|_| "http://localhost:8080".to_owned());
    let api = api::HttpNotesApi::new(reqwest::Client::new(), server);
    program(
        Box::new(api),
        Box::new(desktop::XdgDesktop),
        data_dir(),
        Locale::system(),
    )
    .run()
}
// --8<-- [end:program]

fn data_dir() -> PathBuf {
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share")))
        .unwrap_or_else(std::env::temp_dir);
    base.join("notes")
}
