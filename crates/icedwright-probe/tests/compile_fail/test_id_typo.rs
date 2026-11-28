use iced_core::widget::Text;
use iced_core::{Element, Theme};
use icedwright_probe::{TestId, semantic};

#[derive(Debug, Clone, Copy, TestId)]
enum Ids {
    Save,
}

fn main() {
    let content: Element<'static, (), Theme, ()> = Text::new("Save").into();
    let _: Element<'static, (), Theme, ()> = semantic(content).test_id(Ids::Sve).into();
    let _ = Ids::Save;
}
