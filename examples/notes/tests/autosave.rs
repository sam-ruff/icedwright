//! The 500 ms autosave: a note is saved once typing has stopped for half a second, measured on
//! the virtual clock, so no test here waits in real time.

mod common;

use icedwright::matrix::{Size, Theme};
use icedwright::prelude::*;
use notes::api::{Note, SaveNote};

fn ms(ms: u64) -> VirtualDuration {
    VirtualDuration::from_millis(ms)
}

/// The fake server, a channel to it that is cheap to clone.
#[derive(Debug, Clone)]
struct FakeApi(notes::fake::Handle);

impl Fixture for FakeApi {
    type Deps = ();

    fn setup(_: (), _: &Environment) -> Result<Self, FixtureError> {
        Ok(Self(notes::fake::Handle::new()))
    }
}

fn launch(
    api: &FakeApi,
    dir: &TempDir,
) -> impl TestProgram<State = notes::App, Message = notes::Message> + use<> {
    notes::program(
        Box::new(api.0.clone()),
        Box::new(notes::fake::NoDesktop),
        dir.path().to_owned(),
        notes::Locale::EN_GB,
    )
}

fn hold_saves<P: TestProgram>(config: HarnessConfig<P>) -> HarnessConfig<P> {
    config.tasks(|t| {
        t.hold::<SaveNote>();
        t.deny_unrouted("notes::api::SaveNote");
    })
}

/// Opens "Garden plan", through "Show notes" when the window is too narrow for the list.
fn open<P: TestProgram>(ui: &mut Harness<P>) -> icedwright::Result {
    if ui.get_by_role(role::Button).name("Show notes").count()? > 0 {
        ui.get_by_role(role::Button).name("Show notes").click()?;
    }
    common::open_garden_plan(ui)
}

// milestone: Tasks, fakes and iced-cube
#[icedwright::test(app = launch, config = hold_saves)]
fn a_saved_note_says_so(
    ui: &mut Harness<impl TestProgram<State = notes::App, Message = notes::Message>>,
) -> icedwright::Result {
    open(ui)?;
    ui.get_by_role(role::TextBox)
        .name("Title")
        .fill("Shopping")?;
    ui.advance(VirtualDuration::from_millis(500))?;
    expect(ui.get_by_text("Saving")).to_be_visible()?;
    ui.tasks()
        .resolve::<SaveNote>(Ok(Note::saved("Shopping")))?;
    expect(ui.get_by_text("Saved")).to_be_visible()
}

// milestone: Visual snapshots and the matrix
#[icedwright::test(app = launch, config = hold_saves, matrix(
    sizes(Size::Phone, Size::Desktop),
    themes(Theme::Light, Theme::Dark),
    scales(ScaleFactor::ONE, ScaleFactor::X1_25, ScaleFactor::TWO),
))]
fn a_saved_note_says_so_everywhere(
    ui: &mut Harness<impl TestProgram<State = notes::App, Message = notes::Message>>,
) -> icedwright::Result {
    open(ui)?;
    ui.get_by_role(role::TextBox)
        .name("Title")
        .fill("Shopping")?;
    ui.advance(VirtualDuration::from_millis(500))?;
    expect(ui.get_by_text("Saving")).to_be_visible()?;
    ui.tasks()
        .resolve::<SaveNote>(Ok(Note::saved("Shopping")))?;
    expect(ui.get_by_text("Saved")).to_be_visible()
}

// --8<-- [start:landing]
// milestone: Core
#[test]
fn the_save_button_saves_the_note() -> icedwright::Result {
    let mut h = common::harness()?;
    h.get_by_role(role::ListItem).name("Garden plan").click()?;
    h.get_by_role(role::TextBox)
        .name("Title")
        .fill("Vegetable plan")?;

    h.get_by_role(role::Button).name("Save").click()?;
    expect(h.get_by_test_id(notes::Ids::Status)).to_have_text("Saved")?;
    expect(h.get_by_role(role::Button).name("Save")).to_be_disabled()?;
    Ok(())
}
// --8<-- [end:landing]

// milestone: Core
#[test]
fn typing_saves_after_half_a_second_and_not_before() -> icedwright::Result {
    let mut ui = common::harness()?;
    ui.tasks().rules().hold::<SaveNote>();
    common::open_garden_plan(&mut ui)?;
    ui.get_by_role(role::TextBox)
        .name("Title")
        .fill("Vegetable plan")?;

    ui.advance(ms(499))?;
    assert_eq!(ui.tasks().held().filter(|t| t.is::<SaveNote>()).count(), 0);
    ui.advance(ms(1))?;
    assert_eq!(ui.tasks().held().filter(|t| t.is::<SaveNote>()).count(), 1);
    Ok(())
}

// milestone: Core
#[test]
fn the_debounce_is_seen_through_expect_tasks() -> icedwright::Result {
    let mut ui = common::harness()?;
    ui.tasks().rules().hold::<SaveNote>();
    common::open_garden_plan(&mut ui)?;
    ui.get_by_role(role::TextBox)
        .name("Title")
        .fill("Vegetable plan")?;

    let started = ui.now();
    ui.expect_tasks()
        .not()
        .during(ms(499))
        .to_have_pending::<SaveNote>()?;
    assert_eq!(ui.now(), started + ms(499));
    ui.expect_tasks().to_have_pending::<SaveNote>()?;
    assert_eq!(ui.now(), started + ms(500));
    Ok(())
}

// milestone: Core
#[test]
fn typing_again_restarts_the_wait_and_saves_once() -> icedwright::Result {
    let mut ui = common::harness()?;
    common::open_garden_plan(&mut ui)?;
    let mut title = ui.get_by_role(role::TextBox).name("Title");
    title.fill("Vegetable")?;
    title.harness().advance(ms(300))?;
    title.fill("Vegetable plan")?;
    ui.advance(ms(499))?;
    assert!(
        ui.server()
            .calls()
            .iter()
            .all(|call| !matches!(call, notes::fake::Call::Save(_)))
    );
    ui.advance(ms(1))?;
    let saves: Vec<String> = ui
        .server()
        .calls()
        .into_iter()
        .filter_map(|call| match call {
            notes::fake::Call::Save(note) => Some(note.title),
            _ => None,
        })
        .collect();
    assert_eq!(saves, ["Vegetable plan"]);
    Ok(())
}
