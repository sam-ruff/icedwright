use icedwright_locator::{Scope, get_by_role, get_by_text, role};

fn main() {
    let _ = get_by_role(role::TextBox).near_within(get_by_text("Server"), 80.0);
}
