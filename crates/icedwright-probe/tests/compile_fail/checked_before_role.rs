use iced_core::widget::Text;
use iced_core::{Element, Theme};
use icedwright_probe::semantic;

fn main() {
    let content: Element<'static, (), Theme, ()> = Text::new("Done").into();
    let _: Element<'static, (), Theme, ()> = semantic(content).checked(true).into();
}
