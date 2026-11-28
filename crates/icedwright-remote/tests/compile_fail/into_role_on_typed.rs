use icedwright_remote::prelude::*;

fn uses(app: &mut RemoteApp) {
    let _ = app.get_by_role(role::Button).into_role::<role::CheckBox>();
}

fn main() {}
