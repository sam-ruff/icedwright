use icedwright_remote::prelude::*;

icedwright_probe::task_name! {
    pub Load: String;
    pub Save: Result<u32, String>;
}

fn uses(app: &mut RemoteApp) -> Result {
    let save = app.tasks().next_task::<Save>()?;
    app.tasks().release_task::<Load>(save)?;
    let load = app.tasks().next_task::<Load>()?;
    app.tasks().resolve_task(load, 17_u32)?;
    Ok(())
}

fn main() {}
