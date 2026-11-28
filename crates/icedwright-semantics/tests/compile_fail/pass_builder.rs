use icedwright_semantics::TreeBuilder;
use icedwright_types::{Checked, role};

fn main() {
    let tree = TreeBuilder::window("Todo")
        .child(role::Heading, "Title", |h| h.level(2))
        .child(role::Tab, "Notes", |t| t.selected(true))
        .child(role::CheckBox, "Done", |c| c.checked(Checked::Mixed))
        .child(role::TextBox, "Body", |t| t.placeholder("x").multiline(true).value("y"))
        .child(role::Slider, "Volume", |s| s.range(0.5, 0.0..=1.0))
        .child(role::ToggleButton, "Bold", |b| b.pressed(true))
        .child(role::Button, "Menu", |b| b.expanded(false).disabled(true))
        .build();
    assert_eq!(tree.roots().len(), 1);
}
