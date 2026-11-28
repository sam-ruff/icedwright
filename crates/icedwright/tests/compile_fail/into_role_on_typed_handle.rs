// `into_role` narrows an untyped handle; a handle that already has a role cannot be narrowed
// again.

use icedwright::prelude::*;

fn narrow(ui: &mut Harness<impl TestProgram>) -> icedwright::Result {
    ui.get_by_role(role::Button)
        .into_role::<role::CheckBox>()
        .check()?;
    Ok(())
}

fn main() {}
