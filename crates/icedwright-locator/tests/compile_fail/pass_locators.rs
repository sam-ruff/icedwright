use icedwright_locator::{
    AnyRole, Locator, Logical, Scope, StateName, StateValue, get_by_role, get_by_text, has, role,
};

fn main() {
    let _ = get_by_role(role::Tab).selected(true);
    let _ = get_by_role(role::Heading).level(2);
    let _ = get_by_role(role::Button).has_state(StateName::Selected, StateValue::Bool(true));
    let _: Locator<role::CheckBox> = get_by_role(role::Button).any_role().into_role::<role::CheckBox>();
    let _: Locator<AnyRole> = get_by_role(role::Button).any_role();
    let _ = get_by_text("x").filter(has(get_by_role(role::Button)));
    let _ = get_by_role(role::TextBox).near_within(get_by_text("Server"), Logical(80.0));
    let _: Locator<role::CheckBox> = get_by_text("Show completed").into_role::<role::CheckBox>().checked(true);
}
