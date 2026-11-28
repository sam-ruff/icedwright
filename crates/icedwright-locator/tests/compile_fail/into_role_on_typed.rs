use icedwright_locator::{Scope, get_by_role, role};

fn main() {
    let _ = get_by_role(role::Button).into_role::<role::CheckBox>();
}
