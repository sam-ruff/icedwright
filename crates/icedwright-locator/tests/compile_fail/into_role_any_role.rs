use icedwright_locator::{AnyRole, Scope, get_by_text};

fn main() {
    let _ = get_by_text("x").into_role::<AnyRole>();
}
