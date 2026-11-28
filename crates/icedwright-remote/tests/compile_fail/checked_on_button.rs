use icedwright_remote::prelude::*;

fn uses(app: &mut RemoteApp) -> Result {
    expect(app.get_by_role(role::Button).name("Save")).to_be_checked()
}

fn main() {}
