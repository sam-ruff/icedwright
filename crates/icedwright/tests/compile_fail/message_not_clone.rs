// A harness logs messages by value, so a program whose message is not `Clone` is refused.

#[derive(Debug)]
enum Message {
    Tick,
}

fn update(_: &mut u32, _: Message) {}

fn view(_: &u32) -> iced::Element<'_, Message> {
    iced::widget::text("").into()
}

fn main() {
    let program = iced::application(u32::default, update, view);
    let _ = icedwright::Harness::new(program);
    let _ = Message::Tick;
}
