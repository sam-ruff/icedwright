use icedwright_remote::prelude::*;

#[derive(Debug)]
pub struct Opaque;

icedwright_probe::task_name!(pub Open: Opaque);

fn uses(app: &mut RemoteApp) -> Result {
    let open = app.tasks().next_task::<Open>()?;
    app.tasks().resolve_task(open, Opaque)?;
    Ok(())
}

fn main() {}
