// `check` exists only on roles that are `Checkable`; a button is not.

use icedwright::prelude::*;

fn check(ui: &mut Harness<impl TestProgram>) -> icedwright::Result {
    ui.get_by_role(role::Button).name("Save").check()?;
    Ok(())
}

fn main() {}
