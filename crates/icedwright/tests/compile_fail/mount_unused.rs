// A `Mount` built and dropped unused is a warning, denied here.
#![deny(unused_must_use)]

use icedwright::Mount;

#[derive(Debug, Clone)]
enum Bump {}

fn view(count: &u32) -> iced::Element<'_, Bump> {
    iced::widget::text(count.to_string()).into()
}

fn main() -> icedwright::Result {
    let mounted = Mount::new(0_u32, view)?;
    mounted.on_message(|_: &mut u32, _: &Bump| {});
    Ok(())
}
