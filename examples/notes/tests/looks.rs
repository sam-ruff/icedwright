//! Visual snapshots of the reader across themes and scale factors, with the last-saved time
//! masked, and the editor's caret hidden so a focused editor draws the same frame every run.

mod common;

use icedwright::matrix::{Size, Theme};
use icedwright::prelude::*;
use icedwright::units::ScaleFactor;
use notes::Ids;

fn launch(dir: &TempDir) -> impl TestProgram<State = notes::App, Message = notes::Message> + use<> {
    notes::program(
        Box::new(notes::fake::Handle::new()),
        Box::new(notes::fake::NoDesktop),
        dir.path().to_owned(),
        notes::Locale::EN_GB,
    )
}

// --8<-- [start:matrix]
// milestone: Visual snapshots and the matrix
#[icedwright::test(app = launch, matrix(
    themes(Theme::Light, Theme::Dark),
    scales(ScaleFactor::ONE, ScaleFactor::TWO),
))]
fn the_reader_looks_right(
    ui: &mut Harness<impl TestProgram<State = notes::App, Message = notes::Message>>,
) -> icedwright::Result {
    common::open_garden_plan(ui)?;
    ui.to_match_image(
        "reader",
        &Screenshot::new().mask(get_by_test_id(Ids::UpdatedAt)),
    )?;
    ui.get_by_test_id(Ids::Toolbar)
        .to_match_image("toolbar", &Screenshot::new())?;
    assert_semantic_snapshot!("reader", ui.get_by_test_id(Ids::Reader));
    Ok(())
}
// --8<-- [end:matrix]

// --8<-- [start:named-matrix]
icedwright::matrix! { phone_and_desktop = sizes(Size::Phone, Size::Desktop) }

// milestone: Visual snapshots and the matrix
#[icedwright::test(app = launch, matrix = phone_and_desktop)]
fn the_note_list_folds_away_on_a_phone(
    ui: &mut Harness<impl TestProgram<State = notes::App, Message = notes::Message>>,
    env: &Environment,
) -> icedwright::Result {
    let toggles = ui.get_by_role(role::Button).name("Show notes").count()?
        + ui.get_by_role(role::Button).name("Hide notes").count()?;
    assert_eq!(toggles, usize::from(env.size == Some(Size::Phone)));
    Ok(())
}
// --8<-- [end:named-matrix]

// --8<-- [start:caret]
// milestone: Visual snapshots and the matrix
#[test]
fn a_focused_editor_draws_the_same_frame_with_the_caret_hidden() -> icedwright::Result {
    let shot = Screenshot::new()
        .caret(Caret::Hide)
        .mask(get_by_test_id(Ids::UpdatedAt));
    let mut frames = Vec::new();
    for _ in 0..10 {
        let mut ui = common::harness()?;
        common::open_garden_plan(&mut ui)?;
        ui.get_by_role(role::TextBox).name("Body").focus()?;
        frames.push(ui.capture(&shot)?);
    }
    assert!(frames.windows(2).all(|pair| pair[0] == pair[1]));
    Ok(())
}
// --8<-- [end:caret]
