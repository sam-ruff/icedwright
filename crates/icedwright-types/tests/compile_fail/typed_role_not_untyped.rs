use icedwright_types::role::{self, Untyped};

fn into_role<R: Untyped>(_: R) {}

fn main() {
    into_role(role::Button);
}
