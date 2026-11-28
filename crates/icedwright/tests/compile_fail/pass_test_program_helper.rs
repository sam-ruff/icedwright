// A helper returning `Harness<impl TestProgram<..>>` keeps every harness method, and an app's
// `program()` needs no renderer named.

use icedwright::{Harness, TestProgram};

#[derive(Debug, Clone)]
enum Message {
    Tick,
}

fn update(count: &mut u32, Message::Tick: Message) {
    *count += 1;
}

fn view(_: &u32) -> iced::Element<'_, Message> {
    iced::widget::text("").into()
}

fn program() -> iced::Application<
    impl iced::Program<State = u32, Message = Message, Theme = iced::Theme>,
> {
    iced::application(u32::default, update, view)
}

fn harness() -> icedwright::Result<Harness<impl TestProgram<State = u32, Message = Message>>> {
    Harness::new(program())
}

#[allow(dead_code)]
fn tick() -> icedwright::Result<u32> {
    let mut h = harness()?;
    h.dispatch(Message::Tick)?;
    h.settle()?;
    Ok(*h.state())
}

fn main() {}
