// An invariant reads the program's own state type, not another.

use icedwright::prelude::*;
use icedwright_explore::Explore;

#[derive(Debug, Clone)]
enum Message {}

#[derive(Debug, Default)]
struct Notes {
    open: usize,
}

fn view(notes: &Notes) -> iced::Element<'_, Message> {
    iced::widget::text(notes.open).into()
}

fn launch() -> icedwright::Result<Harness<impl TestProgram<State = Notes, Message = Message>>> {
    Harness::new(iced::application(Notes::default, |_: &mut Notes, _: Message| {}, view))
}

fn main() {
    let _ = Explore::new(launch)
        .invariant("one editor", |count: &u32, _| match *count {
            0 | 1 => Ok(()),
            _ => Err("two editors".to_owned()),
        })
        .run();
}
