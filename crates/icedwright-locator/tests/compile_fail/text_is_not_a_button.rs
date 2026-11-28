use icedwright_locator::{Locator, get_by_text, role};

fn main() {
    let _: Locator<role::Button> = get_by_text("x");
}
