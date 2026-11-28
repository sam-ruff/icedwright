// `select_option` exists only on roles that are `Selectable`; a button owns no options.

use icedwright::prelude::*;

fn pick(ui: &mut Harness<impl TestProgram>) -> icedwright::Result {
    ui.get_by_role(role::Button).name("Save").select_option("Red")?;
    Ok(())
}

fn main() {}
