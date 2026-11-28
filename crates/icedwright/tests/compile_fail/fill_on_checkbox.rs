// `fill` exists only on roles that are `Editable`; a checkbox takes no typed text.

use icedwright::prelude::*;

fn fill(ui: &mut Harness<impl TestProgram>) -> icedwright::Result {
    ui.get_by_role(role::CheckBox).name("Done").fill("yes")?;
    Ok(())
}

fn main() {}
