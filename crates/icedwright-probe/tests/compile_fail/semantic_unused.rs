#![deny(unused_must_use)]

use iced_core::widget::Text;
use iced_core::{Element, Theme};
use icedwright_probe::{role, semantic};

fn main() {
    let content: Element<'static, (), Theme, ()> = Text::new("Save").into();
    semantic(content).role(role::Button).name("Save");
}
