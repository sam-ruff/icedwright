// A mounted component is typed on its own message: `on_message` over another type does not
// compile.

use icedwright::Mount;

#[derive(Debug, Clone)]
enum Bump {
    Up,
}

#[derive(Debug, Clone)]
enum AppMessage {
    Saved,
}

fn view(count: &u32) -> iced::Element<'_, Bump> {
    let _ = Bump::Up;
    iced::widget::text(count.to_string()).into()
}

fn main() -> icedwright::Result {
    let _ = AppMessage::Saved;
    let _mounted = Mount::new(0_u32, view)?.on_message(|count: &mut u32, _: &AppMessage| {
        *count += 1;
    });
    Ok(())
}
