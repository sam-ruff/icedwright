use icedwright_remote::prelude::*;

fn uses(app: &mut RemoteApp) -> Result {
    let _ = app.get_by_role(role::CheckBox).expand()?;
    Ok(())
}

fn main() {}
