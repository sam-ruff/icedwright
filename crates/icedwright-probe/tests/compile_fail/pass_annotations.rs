use iced_core::widget::Text;
use iced_core::{Element, Theme};
use icedwright_probe::{role, semantic};

type El = Element<'static, (), Theme, ()>;

fn content() -> El {
    Text::new("x").into()
}

fn main() {
    let n = 3;
    let _: El = semantic(content()).text_size(14.0).into();
    let _: El = semantic(content()).role(role::Heading).level(2).into();
    let _: El = semantic(content()).role(role::Tab).selected(true).into();
    let _: El = semantic(content()).test_id("todo-list").into();
    let _: El = semantic(content()).test_id(format!("row-{n}")).into();
}
