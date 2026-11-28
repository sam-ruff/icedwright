use icedwright_remote::prelude::*;

fn uses(app: &mut RemoteApp) -> Result {
    let _ = app.get_by_role(role::Button).name("Save").fill("x")?;
    Ok(())
}

fn main() {}
