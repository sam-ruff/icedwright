use icedwright_types::role::{AnyRole, Checkable, RoleType};

fn into_role<R: RoleType>() {}
fn check<R: Checkable>() {}

fn main() {
    into_role::<AnyRole>();
    check::<AnyRole>();
}
