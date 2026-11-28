// `to_be_checked` exists only on roles that are `Checkable`; a text box has no checked state.

use icedwright::prelude::*;

fn checked(ui: &mut Harness<impl TestProgram>) -> icedwright::Result {
    expect(ui.get_by_role(role::TextBox).name("Title")).to_be_checked()
}

fn main() {}
