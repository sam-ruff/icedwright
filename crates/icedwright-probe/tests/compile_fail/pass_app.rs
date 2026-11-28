//! What an app writes in production code, which must compile in every feature set.

use iced_core::widget::Text;
use iced_core::{Element, Theme};
use icedwright_probe::{
    Messages, NamedTask, SemanticExt, TaskName, TestId, role, semantic, test_id, time,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, TestId)]
pub enum Ids {
    TodoList,
    #[test_id("delete-{0}")]
    Delete(u32),
}

#[derive(Debug, Clone)]
pub struct Note;
#[derive(Debug, Clone)]
pub enum ApiError {
    Offline,
}

icedwright_probe::task_name! {
    pub SaveNote: Result<Note, ApiError>;
    pub PickFile: Option<std::path::PathBuf>;
}

mod editor {
    #[derive(Debug, Clone, icedwright_probe::Messages)]
    pub enum Message {
        Bold,
    }
}

#[derive(Debug, Clone, Messages)]
pub enum Message {
    Saved(Result<Note, ApiError>),
    #[messages(nested)]
    Editor(editor::Message),
}

type El<'a> = Element<'a, Message, Theme, ()>;

fn row<'a>(title: &'a str, id: u32) -> El<'a> {
    let delete: El<'a> = Text::new("Delete").into();
    semantic(delete)
        .role(role::Button)
        .name(title)
        .test_id(Ids::Delete(id))
        .into()
}

fn view(draft: &str) -> El<'_> {
    let field: El<'_> = Text::new(draft)
        .semantic()
        .role(role::TextBox)
        .name("New item")
        .placeholder("What needs doing?")
        .value(draft)
        .into();
    let list: El<'_> = test_id(Ids::TodoList, row("Buy milk", 3)).into();
    let _ = list;
    field
}

async fn save() -> Result<Note, ApiError> {
    Ok(Note)
}

fn main() {
    let _ = view("draft");
    let _ = (Message::Saved(Err(ApiError::Offline)), Message::Editor(editor::Message::Bold));
    let _save = SaveNote::task(save()).detail(|| "n1".to_owned());
    let _pick = PickFile::task(async { None }).external();
    let _started = time::now();
    let _wall = time::system_now();
    time::real_timer("ticker");
}
