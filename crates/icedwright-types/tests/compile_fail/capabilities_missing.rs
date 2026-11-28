use icedwright_types::role::{
    self, Expandable, HasValue, Leveled, Pressable, RangeValue, Selectable, SelectableItem,
};

fn select_option<R: Selectable>(_: R) {}
fn expand<R: Expandable>(_: R) {}
fn set_value<R: RangeValue>(_: R) {}
fn to_be_pressed<R: Pressable>(_: R) {}
fn to_have_value<R: HasValue>(_: R) {}
fn select<R: SelectableItem>(_: R) {}
fn to_have_level<R: Leveled>(_: R) {}

fn main() {
    select_option(role::TextBox);
    expand(role::Link);
    set_value(role::CheckBox);
    to_be_pressed(role::CheckBox);
    to_have_value(role::Button);
    select(role::Button);
    to_have_level(role::Tab);
}
