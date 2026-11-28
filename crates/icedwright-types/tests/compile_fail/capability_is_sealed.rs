use icedwright_types::Role;
use icedwright_types::role::{Checkable, RoleKind, RoleType};

#[derive(Clone, Copy, Debug, Default)]
struct MyRole;

impl RoleKind for MyRole {
    const ROLE: Option<Role> = Some(Role::Button);
}

impl RoleType for MyRole {
    const ROLE_VALUE: Role = Role::Button;
}

impl Checkable for MyRole {}

fn main() {}
