use std::time::Duration;

use icedwright_types::role::{
    self, AnyRole, Checkable, Editable, Expandable, HasValue, Leveled, Pressable, RangeValue,
    RoleKind, RoleType, Selectable, SelectableItem, Untyped,
};
use icedwright_types::{
    Chord, Logical, Physical, Point, Role, ScaleFactor, Size, Vector, VirtualDuration,
};

fn check<R: Checkable>(_: R) {}
fn fill<R: Editable>(_: R) {}
fn select_option<R: Selectable>(_: R) {}
fn expand<R: Expandable>(_: R) {}
fn set_value<R: RangeValue>(_: R) {}
fn to_be_pressed<R: Pressable>(_: R) {}
fn to_have_value<R: HasValue>(_: R) {}
fn select<R: SelectableItem>(_: R) {}
fn to_have_level<R: Leveled>(_: R) {}
fn into_role<From: Untyped, To: RoleType>(_: From) -> Role {
    To::ROLE_VALUE
}
fn bound<R: RoleKind>(_: R) {}
fn resize(_: Logical<Size>) {}
fn advance(_: impl Into<VirtualDuration>) {}

const CUSTOM: ScaleFactor = match ScaleFactor::new(1.75) {
    Ok(factor) => factor,
    Err(_) => panic!("unreachable in a valid build"),
};

fn main() {
    check(role::CheckBox);
    check(role::TreeItem);
    fill(role::TextBox);
    select_option(role::ComboBox);
    expand(role::Button);
    set_value(role::Slider);
    to_be_pressed(role::ToggleButton);
    to_have_value(role::ProgressIndicator);
    select(role::Tab);
    to_have_level(role::Heading);
    let _ = into_role::<AnyRole, role::Button>(AnyRole);
    bound(AnyRole);
    bound(role::Canvas);
    let _: Role = role::ListOption.into();

    resize((1280.0, 820.0).into());
    let _: Physical<Size> = Logical(Size::new(10.0, 10.0)) * ScaleFactor::TWO;
    let _ = Logical(Point::new(1.0, 2.0)) + Logical(Vector::new(1.0, 1.0));
    let _ = CUSTOM;
    advance(Duration::from_secs(4));

    let _: Result<Chord, _> = "Control+Shift+K".parse();
}
