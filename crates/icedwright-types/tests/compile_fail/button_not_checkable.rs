use icedwright_types::role::{self, Checkable};

fn check<R: Checkable>(_: R) {}

fn main() {
    check(role::Button);
}
