//! The forms page: each control plain, and once more annotated beside it.

use iced::widget::{
    button, checkbox, column, pick_list, radio, row, slider, text, text_input, toggler,
};
use iced::{Element, Fill};
use icedwright_probe::{Messages, role, semantic};

use crate::{Fruit, Ids, Message};

/// The two sizes the radio buttons choose between.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Size {
    /// Small.
    Small,
    /// Large.
    Large,
}

impl Size {
    const fn label(self) -> &'static str {
        match self {
            Size::Small => "Small",
            Size::Large => "Large",
        }
    }
}

/// What one set of controls reacts to.
#[derive(Debug, Clone, Messages)]
pub enum FormMessage {
    /// The enabled button was pressed.
    Pressed,
    /// The editable input changed.
    Input(String),
    /// The checkbox was toggled.
    Check(bool),
    /// The toggler was toggled.
    Toggle(bool),
    /// A radio button was chosen.
    Radio(Size),
    /// The slider moved.
    Slide(f32),
    /// A fruit was picked.
    Pick(Fruit),
}

/// One set of form controls.
#[derive(Debug, Clone, PartialEq)]
pub struct Controls {
    presses: u32,
    input: String,
    checked: bool,
    toggled: bool,
    size: Option<Size>,
    volume: f32,
    fruit: Option<Fruit>,
}

impl Default for Controls {
    fn default() -> Self {
        Self {
            presses: 0,
            input: String::new(),
            checked: false,
            toggled: false,
            size: None,
            volume: 50.0,
            fruit: None,
        }
    }
}

impl Controls {
    /// How many times the enabled button was pressed.
    #[must_use]
    pub fn presses(&self) -> u32 {
        self.presses
    }

    /// The editable input's value.
    #[must_use]
    pub fn input(&self) -> &str {
        &self.input
    }

    /// Whether the checkbox is checked.
    #[must_use]
    pub fn checked(&self) -> bool {
        self.checked
    }

    /// Whether the toggler is on.
    #[must_use]
    pub fn toggled(&self) -> bool {
        self.toggled
    }

    /// The chosen size.
    #[must_use]
    pub fn size(&self) -> Option<Size> {
        self.size
    }

    /// The slider's value.
    #[must_use]
    pub fn volume(&self) -> f32 {
        self.volume
    }

    /// The picked fruit.
    #[must_use]
    pub fn fruit(&self) -> Option<Fruit> {
        self.fruit
    }

    pub(crate) fn update(&mut self, message: FormMessage) {
        match message {
            FormMessage::Pressed => self.presses += 1,
            FormMessage::Input(value) => self.input = value,
            FormMessage::Check(on) => self.checked = on,
            FormMessage::Toggle(on) => self.toggled = on,
            FormMessage::Radio(size) => self.size = Some(size),
            FormMessage::Slide(value) => self.volume = value,
            FormMessage::Pick(fruit) => self.fruit = Some(fruit),
        }
    }

    fn plain(&self) -> Element<'_, FormMessage> {
        column![
            text("Plain"),
            button("Enabled").on_press(FormMessage::Pressed),
            button("Disabled"),
            text_input("Editable", &self.input).on_input(FormMessage::Input),
            text_input("Read only", "Fixed text"),
            checkbox(self.checked)
                .label("Subscribe")
                .on_toggle(FormMessage::Check),
            toggler(self.toggled)
                .label("Notifications")
                .on_toggle(FormMessage::Toggle),
            row(Size::ALL
                .map(|size| { radio(size.label(), size, self.size, FormMessage::Radio).into() }))
            .spacing(12),
            slider(0.0..=100.0, self.volume, FormMessage::Slide),
            pick_list(Fruit::ALL, self.fruit, FormMessage::Pick).placeholder("Fruit"),
        ]
        .spacing(10)
        .width(Fill)
        .into()
    }

    fn annotated(&self) -> Element<'_, FormMessage> {
        let radios = Size::ALL.map(|size| {
            semantic(radio(size.label(), size, self.size, FormMessage::Radio))
                .role(role::RadioButton)
                .name(size.label())
                .checked(self.size == Some(size))
                .into()
        });
        let fruit = self
            .fruit
            .map(|fruit| fruit.to_string())
            .unwrap_or_default();
        column![
            text("Annotated"),
            semantic(button("Enabled").on_press(FormMessage::Pressed))
                .role(role::Button)
                .name("Enabled"),
            semantic(button("Disabled"))
                .role(role::Button)
                .name("Disabled")
                .disabled(true),
            semantic(text_input("Editable", &self.input).on_input(FormMessage::Input))
                .role(role::TextBox)
                .name("Editable")
                .placeholder("Editable")
                .value(self.input.as_str()),
            semantic(text_input("Read only", "Fixed text"))
                .role(role::TextBox)
                .name("Read only")
                .value("Fixed text")
                .readonly(true),
            semantic(
                checkbox(self.checked)
                    .label("Subscribe")
                    .on_toggle(FormMessage::Check)
            )
            .role(role::CheckBox)
            .name("Subscribe")
            .checked(self.checked),
            semantic(
                toggler(self.toggled)
                    .label("Notifications")
                    .on_toggle(FormMessage::Toggle)
            )
            .role(role::ToggleButton)
            .name("Notifications")
            .pressed(self.toggled),
            semantic(row(radios).spacing(12))
                .role(role::RadioGroup)
                .name("Size"),
            semantic(slider(0.0..=100.0, self.volume, FormMessage::Slide))
                .role(role::Slider)
                .name("Volume")
                .range(f64::from(self.volume), 0.0..=100.0),
            semantic(pick_list(Fruit::ALL, self.fruit, FormMessage::Pick).placeholder("Fruit"))
                .role(role::ComboBox)
                .name("Fruit")
                .value(fruit),
        ]
        .spacing(10)
        .width(Fill)
        .into()
    }
}

impl Size {
    /// Both sizes.
    pub const ALL: [Size; 2] = [Size::Small, Size::Large];
}

pub(crate) fn view<'a>(plain: &'a Controls, annotated: &'a Controls) -> Element<'a, Message> {
    row![
        semantic(plain.plain().map(Message::Plain))
            .role(role::Group)
            .name("Plain")
            .test_id(Ids::Plain),
        semantic(annotated.annotated().map(Message::Annotated))
            .role(role::Group)
            .name("Annotated")
            .test_id(Ids::Annotated),
    ]
    .spacing(24)
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_empty_with_the_slider_in_the_middle() {
        let controls = Controls::default();
        assert_eq!(controls.presses(), 0);
        assert_eq!(controls.input(), "");
        assert!(!controls.checked());
        assert!(!controls.toggled());
        assert_eq!(controls.size(), None);
        assert!((controls.volume() - 50.0).abs() < f32::EPSILON);
        assert_eq!(controls.fruit(), None);
    }

    #[test]
    fn each_message_changes_its_own_field() {
        let mut controls = Controls::default();
        controls.update(FormMessage::Pressed);
        controls.update(FormMessage::Input("hello".to_owned()));
        controls.update(FormMessage::Check(true));
        controls.update(FormMessage::Toggle(true));
        controls.update(FormMessage::Radio(Size::Large));
        controls.update(FormMessage::Slide(42.0));
        controls.update(FormMessage::Pick(Fruit::Cherry));
        assert_eq!(controls.presses(), 1);
        assert_eq!(controls.input(), "hello");
        assert!(controls.checked());
        assert!(controls.toggled());
        assert_eq!(controls.size(), Some(Size::Large));
        assert!((controls.volume() - 42.0).abs() < f32::EPSILON);
        assert_eq!(controls.fruit(), Some(Fruit::Cherry));
    }

    #[test]
    fn unchecking_clears_the_checkbox() {
        let mut controls = Controls::default();
        controls.update(FormMessage::Check(true));
        controls.update(FormMessage::Check(false));
        assert!(!controls.checked());
    }
}
