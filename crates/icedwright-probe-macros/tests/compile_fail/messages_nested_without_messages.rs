#[derive(Debug, Clone)]
enum Editor {
    Bold,
}

#[derive(Debug, Clone, icedwright_probe::Messages)]
enum Message {
    Save,
    #[messages(nested)]
    Editor(Editor),
}

fn main() {
    let _ = (Message::Save, Message::Editor(Editor::Bold));
}
