#![deny(unused_must_use)]

use std::time::Duration;

use icedwright_remote::prelude::*;

fn uses(app: &mut RemoteApp) {
    app.get_by_role(role::Button).name("Save");
    RemoteConfig::default().timeout(Duration::from_secs(5));
    expect(app.get_by_text("Saved"));
}

fn main() {}
