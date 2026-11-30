use iced_core::widget::Text;
use iced_core::{Element, Theme};
use icedwright_probe::{role, semantic};

type El = Element<'static, (), Theme, ()>;

fn content() -> El {
    Text::new("x").into()
}

fn main() {
    let _: El = semantic(content()).role(role::Button).placeholder("x").into();
    let _: El = semantic(content()).role(role::Button).multiline(true).into();
    let _: El = semantic(content()).role(role::TextBox).range(1.0, 0.0..=2.0).into();
    let _: El = semantic(content()).role(role::CheckBox).pressed(true).into();
    let _: El = semantic(content()).role(role::Link).expanded(true).into();
    let _: El = semantic(content()).role(role::Heading).value("x").into();
    let _: El = semantic(content()).role(role::Button).selected(true).into();
    let _: El = semantic(content()).role(role::Link).level(2).into();
    let _: El = semantic(content()).role(role::TextBox).step(1.0).into();
}
