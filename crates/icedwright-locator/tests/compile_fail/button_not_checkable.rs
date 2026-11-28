use icedwright_locator::{Scope, get_by_role, get_by_text, role};

fn main() {
    let _ = get_by_role(role::Button).checked(true);
    let _ = get_by_text("x").checked(true);
}
