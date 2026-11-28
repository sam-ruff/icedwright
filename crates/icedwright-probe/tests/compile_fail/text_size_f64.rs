use iced_core::widget::Text;
use iced_core::{Element, Theme};
use icedwright_probe::semantic;

fn main() {
    let content: Element<'static, (), Theme, ()> = Text::new("Title").into();
    let _: Element<'static, (), Theme, ()> = semantic(content).text_size(14.0_f64).into();
}
