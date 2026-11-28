use icedwright_remote::prelude::*;

icedwright_probe::task_name! {
    pub Load: String;
    pub Save: Result<u32, String>;
}

fn uses(app: &mut RemoteApp) -> Result {
    let load = app.tasks().next_task::<Load>()?;
    app.tasks().fail_task(load, "no".to_owned())?;
    let save = app.tasks().next_task::<Save>()?;
    app.tasks().fail_task(save, 404_u16)?;
    Ok(())
}

fn main() {}
