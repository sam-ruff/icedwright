use std::process::Command;
use std::time::Duration;

use icedwright_protocol::{Snapshot, SnapshotReply};
use icedwright_remote::prelude::*;
use icedwright_remote::{Connection, ConnectionExt, RemoteHandle};

icedwright_probe::task_name! {
    pub Load: String;
    pub Save: Result<u32, String>;
}

fn untyped(app: &mut RemoteApp) -> RemoteHandle<'_> {
    app.get_by_text("Saved")
}

fn uses(app: &mut RemoteApp) -> Result {
    let _ = app.get_by_role(role::TextBox).name("New item").fill("Milk")?;
    let _ = app.keyboard().press(chord!(Enter))?;
    let _ = app.get_by_role(role::CheckBox).check()?;
    let _ = app.get_by_role(role::ComboBox).select_option("Newest")?;
    let _ = app.get_by_role(role::Slider).set_value(4.0)?;
    let _ = app.get_by_text("Remember").into_role::<role::CheckBox>().uncheck()?;
    let _ = app.locate(sel!("role=button[name=\"Add\"]")).click()?;
    expect(untyped(app)).to_be_visible()?;
    expect(app.get_by_role(role::CheckBox)).to_be_checked()?;
    expect(app.get_by_role(role::ListItem).name("Milk"))
        .not()
        .timeout(Duration::from_secs(5))
        .to_be_hidden()?;

    let rule = app.tasks().hold::<Load>()?;
    let load = app.tasks().next_task::<Load>()?;
    app.tasks().resolve_task(load, "Loaded".to_owned())?;
    let save = app.tasks().next_task::<Save>()?;
    app.tasks().fail_task(save, "disk full".to_owned())?;
    app.tasks().remove(rule)?;
    app.wait_for_idle()?;
    Ok(())
}

async fn typed(connection: &dyn Connection) -> Result {
    let _: SnapshotReply = connection.call(Snapshot::default()).await?;
    Ok(())
}

fn main() {
    let _ = RemoteApp::launch(Command::new("true"), RemoteConfig::default());
    let _ = uses;
    let _ = typed;
}
