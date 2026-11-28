use iced_core::widget::Text;
use iced_core::{Element, Theme};
use icedwright_probe::{role, semantic};

fn main() {
    let content: Element<'static, (), Theme, ()> = Text::new("Save").into();
    let _: Element<'static, (), Theme, ()> = semantic(content)
        .role(role::Button)
        .role(role::Link)
        .into();
}
