//! End-to-end tests against `examples/remote-demo`, a real binary built with the probe's
//! `remote` feature. They open real windows, so they are ignored by default and run under
//! `scripts/with-display.sh` with `--run-ignored only`. Every wait is the default 30 second,
//! condition-based one.
//!
//! The binary is found at `$ICEDWRIGHT_REMOTE_DEMO`, or in the workspace target directory.

#![cfg(unix)]

use std::io::Write as _;
use std::path::PathBuf;
use std::process::Command;

use icedwright_probe::TaskName;
use icedwright_remote::prelude::*;
use icedwright_remote::{RemoteError, WindowOrdinal};

/// `remote-demo`'s `task_name!(pub Load: String)`, named by its path so this crate need not
/// link the example.
struct Load;

impl TaskName for Load {
    type Output = String;
    const NAME: &'static str = "remote_demo::gate::Load";
}

fn demo() -> PathBuf {
    if let Some(path) = std::env::var_os("ICEDWRIGHT_REMOTE_DEMO") {
        return PathBuf::from(path);
    }
    let target = std::env::var_os("CARGO_TARGET_DIR").map_or_else(
        || PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target"),
        PathBuf::from,
    );
    target.join("debug").join("remote-demo")
}

fn launch(data: &std::path::Path) -> Result<RemoteApp> {
    let mut command = Command::new(demo());
    command.env("XDG_DATA_HOME", data);
    RemoteApp::launch(command, RemoteConfig::default())
}

fn tempdir() -> std::io::Result<PathBuf> {
    let base = std::env::var_os("XDG_RUNTIME_DIR").map_or_else(std::env::temp_dir, PathBuf::from);
    let dir = base.join(format!("icedwright-remote-e2e-{}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

#[test]
#[ignore = "display: starts examples/remote-demo under a display server"]
fn adding_an_item_in_the_real_app() -> Result {
    let data = tempdir()?;
    let mut app = launch(&data)?;
    let _ = app
        .get_by_role(role::TextBox)
        .name("New item")
        .fill("Milk")?;
    let _ = app.keyboard().press(chord!(Enter))?;
    expect(app.get_by_role(role::ListItem).name("Milk")).to_be_visible()?;
    let status = app.close()?;
    assert!(status.is_some_and(|s| s.success()), "{status:?}");
    Ok(())
}

#[test]
#[ignore = "display: starts examples/remote-demo under a display server"]
fn a_click_inside_the_open_dropdown_reaches_the_overlay() -> Result {
    let data = tempdir()?;
    let mut app = launch(&data)?;
    let _ = app.get_by_role(role::ComboBox).name("Sort").click()?;
    // The demo's `remote` feature turns on iced-cube's, so the open item reports its role.
    let _ = app
        .get_by_role(role::MenuItem)
        .name("Newest first")
        .click()?;
    expect(app.get_by_role(role::ComboBox).name("Sort")).to_have_value("Newest first")?;
    let _ = app.close()?;
    Ok(())
}

#[test]
#[ignore = "display: starts examples/remote-demo under a display server"]
fn the_iced_cube_shortcut_takes_effect() -> Result {
    let data = tempdir()?;
    let mut command = Command::new(demo());
    command.env("XDG_DATA_HOME", &data);
    // `keys::subscription()` only hears events the shell broadcasts, so the shortcut goes
    // through the OS keyboard, which only X11 offers a client.
    let launched = RemoteApp::launch(command, RemoteConfig::default().os_keyboard(true));
    if std::env::var_os("WAYLAND_DISPLAY").is_some() {
        let refused = launched.err().map(|e| e.to_string()).unwrap_or_default();
        assert!(refused.contains("RemoteDesktop portal"), "{refused}");
        return Ok(());
    }
    let mut app = launched?;
    let _ = app.keyboard().press(chord!(Ctrl + K))?;
    expect(app.get_by_role(role::ListItem).name("Shortcut")).to_be_visible()?;
    let _ = app.close()?;
    Ok(())
}

#[test]
#[ignore = "display: starts examples/remote-demo under a display server"]
fn the_shortcut_hears_keys_sent_through_the_window_on_either_display_server() -> Result {
    let data = tempdir()?;
    let mut command = Command::new(demo());
    command.env("XDG_DATA_HOME", &data);
    // iced-cube's `icedwright-remote` feature passes keys sent through the window on to
    // `keys::subscription()`, so no OS keyboard is needed.
    let mut app = RemoteApp::launch(command, RemoteConfig::default())?;
    let _ = app.keyboard().press(chord!(Ctrl + K))?;
    expect(app.get_by_role(role::ListItem).name("Shortcut")).to_be_visible()?;
    let _ = app.close()?;
    Ok(())
}

#[test]
#[ignore = "display: starts examples/remote-demo under a display server"]
fn set_value_lands_on_a_step_the_timeline_places_unevenly() -> Result {
    let data = tempdir()?;
    let mut app = launch(&data)?;
    // 3 maps evenly to 0.6 of the track, where step 4 sits, so the click alone would miss.
    for value in [3.0, 1.0, 5.0, 2.0] {
        let report = app
            .get_by_role(role::Slider)
            .name("Moments")
            .set_value(value)?;
        assert!(report.warnings.is_empty(), "{:?}", report.warnings);
        expect(app.get_by_role(role::Slider).name("Moments")).to_have_value(value)?;
    }
    let _ = app.close()?;
    Ok(())
}

#[test]
#[ignore = "display: starts examples/remote-demo under a display server"]
fn set_value_waits_for_keys_sent_through_the_os_keyboard() -> Result {
    let data = tempdir()?;
    let mut command = Command::new(demo());
    command.env("XDG_DATA_HOME", &data);
    let launched = RemoteApp::launch(command, RemoteConfig::default().os_keyboard(true));
    if std::env::var_os("WAYLAND_DISPLAY").is_some() {
        let refused = launched.err().map(|e| e.to_string()).unwrap_or_default();
        assert!(refused.contains("RemoteDesktop portal"), "{refused}");
        return Ok(());
    }
    let mut app = launched?;
    // The OS delivers the keys after each reply, so every press is waited on.
    for value in [3.0, 1.0] {
        let report = app
            .get_by_role(role::Slider)
            .name("Moments")
            .set_value(value)?;
        assert!(report.warnings.is_empty(), "{:?}", report.warnings);
        expect(app.get_by_role(role::Slider).name("Moments")).to_have_value(value)?;
    }
    let _ = app.close()?;
    Ok(())
}

#[test]
#[ignore = "display: starts examples/remote-demo under a display server"]
fn loading_through_the_real_window() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let dir = tempdir()?;
    let gate_path = dir.join("gate");
    let _ = std::fs::remove_file(&gate_path);
    let gate = std::os::unix::net::UnixListener::bind(&gate_path)?;
    let mut command = Command::new(demo());
    command
        .env("XDG_DATA_HOME", &dir)
        .env("REMOTE_DEMO_GATE", &gate_path);
    let mut app = RemoteApp::launch(command, RemoteConfig::default())?;

    let _ = app.get_by_role(role::Button).name("Load").click()?;
    expect(app.get_by_role(role::ProgressIndicator).name("Loading")).to_be_visible()?;
    // Blocks until the app connects, which it does only after the click.
    let (mut server, _) = gate.accept()?;
    server.write_all(b"Loaded\n")?;
    expect(app.get_by_role(role::ListItem).name("Loaded")).to_be_visible()?;
    app.wait_for_idle()?;
    let _ = app.close()?;
    Ok(())
}

#[test]
#[ignore = "display: starts examples/remote-demo under a display server"]
fn holding_and_resolving_the_load_task() -> Result {
    let data = tempdir()?;
    let mut app = launch(&data)?;
    let rule = app.tasks().hold::<Load>()?;
    let _ = app.get_by_role(role::Button).name("Load").click()?;
    let task = app.tasks().next_task::<Load>()?;
    expect(app.get_by_role(role::ProgressIndicator).name("Loading")).to_be_visible()?;
    app.tasks().resolve_task(task, "Loaded".to_owned())?;
    app.tasks().remove(rule)?;
    expect(app.get_by_role(role::ListItem).name("Loaded")).to_be_visible()?;
    let _ = app.close()?;
    Ok(())
}

#[test]
#[ignore = "display: starts examples/remote-demo under a display server"]
fn the_second_window_can_be_screenshotted() -> Result {
    let data = tempdir()?;
    let mut app = launch(&data)?;
    let windows = app.windows()?;
    assert!(windows.len() >= 2, "{windows:?}");
    let frame = app.render(WindowOrdinal(1))?;
    let size = frame.size().get();
    assert!(size.width > 0 && size.height > 0);
    let _ = app.close()?;
    Ok(())
}

#[test]
#[ignore = "display: starts examples/remote-demo under a display server"]
fn a_second_client_reads_but_cannot_drive() -> Result {
    let data = tempdir()?;
    let mut first = launch(&data)?;
    let _ = first
        .get_by_role(role::TextBox)
        .name("New item")
        .fill("Eggs")?;
    let socket = std::fs::read_dir(
        std::path::Path::new(&std::env::var_os("XDG_RUNTIME_DIR").unwrap_or_default())
            .join("icedwright"),
    )?
    .filter_map(|entry| entry.ok().map(|e| e.path()))
    .find(|path| {
        path.file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.starts_with(&format!("client-{}-", std::process::id())))
    });
    let Some(socket) = socket else {
        return Err(RemoteError::Refused(
            "the launched socket was not found".into(),
        ));
    };
    let mut second = RemoteApp::connect(&socket, RemoteConfig::default())?;
    assert!(second.tree()?.len() > 1);
    let busy = second.get_by_role(role::Button).name("Add").click();
    assert!(matches!(busy, Err(RemoteError::Busy { .. })), "{busy:?}");
    let _ = second.close()?;
    let _ = first.close()?;
    Ok(())
}

#[test]
#[ignore = "display: builds and starts the release remote-demo under a display server"]
fn a_release_build_refuses_to_open_the_endpoint() -> Result {
    let release = demo()
        .parent()
        .and_then(|debug| debug.parent())
        .map(|target| target.join("release").join("remote-demo"));
    let Some(release) = release.filter(|path| path.exists()) else {
        return Err(RemoteError::Refused(
            "build remote-demo with `cargo build --release --features remote -p examples-remote-demo` first"
                .into(),
        ));
    };
    let config = RemoteConfig::default();
    let refused = RemoteApp::launch(Command::new(release), config);
    let Err(RemoteError::NotListening { stderr_tail, .. }) = refused else {
        return Err(RemoteError::Refused(format!(
            "expected a refusal, got {refused:?}"
        )));
    };
    assert!(stderr_tail.contains("release build"), "{stderr_tail}");
    Ok(())
}
