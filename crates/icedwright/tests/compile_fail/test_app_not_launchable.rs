// An `app` function's parameters are fixtures too.

#[derive(Debug, Clone)]
enum Message {}

fn update(_: &mut u32, message: Message) {
    match message {}
}

fn view(_: &u32) -> iced::Element<'_, Message> {
    iced::widget::text("").into()
}

fn launch(
    name: &String,
) -> iced::Application<
    impl iced::Program<State = u32, Message = Message, Theme = iced::Theme> + use<>,
> {
    let _ = name;
    iced::application(u32::default, update, view)
}

#[icedwright::test(app = launch)]
fn boots() {}

fn main() {}
