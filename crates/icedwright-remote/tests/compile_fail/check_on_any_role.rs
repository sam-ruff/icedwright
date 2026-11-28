use icedwright_remote::prelude::*;

fn uses(app: &mut RemoteApp) -> Result {
    let _ = app.get_by_text("Remember me").check()?;
    Ok(())
}

fn main() {}
