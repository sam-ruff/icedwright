//! Typing through an input method in the editor.

mod common;

use iced::advanced::input_method::{InputMethod, Purpose};
use icedwright::prelude::*;
use notes::Ids;

// milestone: Tasks, fakes and iced-cube
#[test]
fn composing_nihon_commits_japanese_into_the_body() -> icedwright::Result {
    let mut ui = common::harness()?;
    common::open_garden_plan(&mut ui)?;
    ui.get_by_role(role::TextBox).name("Body").focus()?;

    ui.ime().open()?;
    ui.ime().preedit("nihon", None)?;
    let requested = ui.ime().requested()?;
    let body = ui.get_by_test_id(Ids::Body).resolve()?;
    let bounds = body
        .node()
        .ok_or_else(|| icedwright::Error::other(std::io::Error::other("no body")))?
        .bounds;
    let InputMethod::Enabled {
        cursor, purpose, ..
    } = requested
    else {
        return Err(icedwright::Error::other(std::io::Error::other(format!(
            "the editor did not enable the input method: {requested:?}"
        ))));
    };
    assert_eq!(purpose, Purpose::Normal);
    assert!(
        cursor.x >= bounds.x
            && cursor.y >= bounds.y
            && cursor.x <= bounds.x + bounds.width
            && cursor.y <= bounds.y + bounds.height,
        "{cursor:?} is outside {bounds:?}"
    );

    ui.ime().preedit("", None)?;
    ui.ime().commit("日本")?;
    ui.expect_state(|app| {
        app.editing()
            .map(|editing| editing.content.text().starts_with("日本"))
    })
    .to_equal(Some(true))?;
    Ok(())
}
