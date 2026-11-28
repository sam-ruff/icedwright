use icedwright_locator::{Scope, get_by_role, role};

fn main() {
    let _ = get_by_role(role::Button).or(get_by_role(role::Link));
}
