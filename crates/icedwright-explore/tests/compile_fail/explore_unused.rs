// An exploration built and dropped without `run` is a warning, denied here.
#![deny(unused_must_use)]

use icedwright::prelude::*;
use icedwright_explore::Explore;

#[derive(Debug, Clone)]
enum Message {}

fn view(_: &()) -> iced::Element<'_, Message> {
    iced::widget::text("idle").into()
}

fn launch() -> icedwright::Result<Harness<impl TestProgram<State = (), Message = Message>>> {
    Harness::new(iced::application(|| (), |_: &mut (), _: Message| {}, view))
}

fn main() {
    Explore::new(launch).cases(8);
}
