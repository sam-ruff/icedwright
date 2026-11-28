use icedwright_locator::{Scope, get_by_role, role};

fn main() {
    let _ = get_by_role(role::Link).expanded(true);
    let _ = get_by_role(role::CheckBox).pressed(true);
    let _ = get_by_role(role::Button).selected(true);
    let _ = get_by_role(role::Link).level(2);
}
