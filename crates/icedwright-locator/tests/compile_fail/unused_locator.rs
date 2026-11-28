#![deny(unused_must_use)]

use icedwright_locator::{get_by_role, role};

fn main() {
    get_by_role(role::Button);
}
