use icedwright_types::Messages;

enum Message {
    Save,
}

fn cover_messages<M: Messages>() {}

fn main() {
    let _ = Message::Save;
    cover_messages::<Message>();
}
