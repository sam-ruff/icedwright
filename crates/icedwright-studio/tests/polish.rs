//! What the second design review asked of studio, driven through icedwright: overflowing
//! detail tabs behind a menu, a paused test's next step kept in the list while earlier steps
//! are reviewed, the tests tree folding by binary, the narrow headed layout, and recent
//! traces that say how they went and when.

mod common;
mod scenes;

use icedwright::prelude::*;
use icedwright::units::Size;
use icedwright_studio::viewer::ViewerMessage;
use icedwright_studio::{Appearance, Message, Studio};

use scenes::Scene;

fn find(list: Vec<Scene>, name: &str) -> icedwright::Result<Scene> {
    list.into_iter()
        .find(|scene| scene.name == name)
        .ok_or_else(|| icedwright::Error::other(std::io::Error::other(format!("no scene {name}"))))
}

fn opened(
    scene: &Scene,
    size: Size,
) -> icedwright::Result<Harness<impl TestProgram<State = Studio, Message = Message>>> {
    scenes::open(scene, Appearance::Light, size)
}

// milestone: Traces and studio
#[test]
fn detail_tabs_that_do_not_fit_wait_in_a_menu() -> icedwright::Result {
    let scene = find(scenes::trace(), "trace-failing-step-call")?;
    let mut ui = opened(&scene, common::NARROW)?;
    ui.dispatch(Message::Trace(ViewerMessage::Narrow(
        icedwright_studio::viewer::NarrowPane::Details,
    )))?;
    expect(ui.get_by_role(role::Tab).name("Attachments")).to_have_count(0)?;
    let more = get_by_role(role::Button).name("More tabs");
    expect(ui.locate(more.clone())).not().to_be_expanded()?;
    ui.locate(more.clone()).click()?;
    expect(ui.locate(more)).to_be_expanded()?;
    ui.get_by_role(role::MenuItem).name("Attachments").click()?;
    expect(ui.get_by_role(role::Tab).name("Attachments")).to_be_selected()?;
    expect(ui.get_by_role(role::TabPanel).name("Attachments")).to_be_visible()?;
    Ok(())
}

// milestone: Traces and studio
#[test]
fn a_paused_tests_next_step_stays_listed_while_an_earlier_one_is_reviewed() -> icedwright::Result {
    let scene = find(scenes::headed(), "headed-paused")?;
    let mut ui = opened(&scene, common::DESKTOP)?;
    let next = get_by_role(role::List)
        .name("Steps")
        .get_by_role(role::ListItem)
        .filter_has_text(TextMatch::contains("next"));
    expect(ui.locate(next.clone())).to_be_selected()?;
    expect(ui.get_by_text("2 of 2")).to_be_visible()?;
    ui.dispatch(Message::HeadedViewer(ViewerMessage::Select(0)))?;
    assert!(!ui.state().headed().follow);
    expect(ui.locate(next.clone())).to_be_visible()?;
    expect(ui.locate(next.clone())).not().to_be_selected()?;
    ui.locate(next.clone()).click()?;
    assert!(
        ui.state().headed().follow,
        "the next row goes back to the live test"
    );
    expect(ui.locate(next)).to_be_selected()?;
    Ok(())
}

// milestone: Traces and studio
#[test]
fn the_tests_tree_folds_by_binary_and_offers_the_failures_again() -> icedwright::Result {
    let scene = find(scenes::headed(), "headed-test-list-ran")?;
    let mut ui = opened(&scene, common::DESKTOP)?;
    let rows = get_by_role(role::List)
        .name("Tests")
        .get_by_role(role::ListItem);
    expect(ui.locate(rows.clone())).to_have_count(3)?;
    expect(ui.get_by_role(role::Button).name("Stop the run")).to_be_enabled()?;
    expect(ui.get_by_role(role::Button).name("Rerun failed tests")).to_be_disabled()?;
    ui.dispatch(Message::Ran(
        icedwright_studio::runner::RunEvent::Finished { success: false },
    ))?;
    expect(ui.get_by_role(role::Button).name("Rerun failed tests")).to_be_enabled()?;
    ui.get_by_role(role::TreeItem)
        .name("examples-todo::first_test")
        .click()?;
    expect(ui.locate(rows)).to_have_count(0)?;
    expect(
        ui.get_by_role(role::TreeItem)
            .name("examples-todo::first_test"),
    )
    .not()
    .to_be_expanded()?;
    Ok(())
}

// milestone: Traces and studio
#[test]
fn a_narrow_headed_view_gives_the_tests_list_its_own_tab() -> icedwright::Result {
    let scene = find(scenes::headed(), "headed-test-list")?;
    let mut ui = opened(&scene, common::NARROW)?;
    expect(ui.get_by_role(role::SearchBox).name("Filter tests")).to_be_visible()?;
    ui.get_by_role(role::Tab).name("Run").click()?;
    expect(ui.get_by_role(role::SearchBox).name("Filter tests")).to_have_count(0)?;
    expect(
        ui.get_by_role(role::Heading)
            .name("Waiting for headed tests"),
    )
    .to_be_visible()?;
    ui.get_by_role(role::Tab).name("Tests").click()?;
    expect(ui.get_by_role(role::SearchBox).name("Filter tests")).to_be_visible()?;
    Ok(())
}

/// Types an item and clicks Add, types another and presses Enter, then presses Enter on the
/// empty field, which changes nothing.
fn typed_clicked_and_pressed(dir: &std::path::Path) -> icedwright::Result<()> {
    let program = todo::program(
        Box::new(todo::store::MemoryStore::new(Vec::new())),
        todo::Annotations::On,
    );
    let mut ui = Harness::builder(program)
        .size((640.0, 480.0))
        .trace(
            icedwright_trace::TraceConfig::new()
                .mode(icedwright_trace::TraceMode::Always)
                .out_dir(dir),
        )
        .build()?;
    let field = || get_by_test_id(todo::Ids::NewItem).into_role::<role::TextBox>();
    ui.locate(field()).fill("Buy milk")?;
    ui.get_by_role(role::Button).name("Add").click()?;
    ui.locate(field()).fill("Water the beans")?;
    ui.locate(field()).press(chord!(Enter))?;
    ui.locate(field()).press(chord!(Enter))?;
    Ok(())
}

// milestone: Traces and studio
#[test]
fn stepping_shows_each_steps_effect_with_the_mark_of_its_input() -> icedwright::Result {
    use icedwright_studio::model::Marker;
    use icedwright_studio::viewer::{NO_CHANGE, SnapshotTab};
    let trace = common::record_trace("inputs", typed_clicked_and_pressed)?;
    let mut ui = common::studio(
        common::services(trace, common::no_app(), None),
        icedwright_studio::StartMode::Trace(std::path::PathBuf::from("inputs.iwtrace")),
        common::DESKTOP,
    )?;
    expect(ui.get_by_role(role::Tab).name("After")).to_be_selected()?;
    ui.keyboard().press(chord!(Home))?;
    let steps = ui.state().trace().steps().to_vec();
    let kinds: Vec<Option<Marker>> = steps.iter().map(|s| s.marker()).collect();
    assert!(matches!(&kinds[0], Some(Marker::Typed { text, .. }) if text == "Buy milk"));
    assert!(
        matches!(kinds[1], Some(Marker::Pointer(_))),
        "a click marks its point"
    );
    assert!(matches!(&kinds[2], Some(Marker::Typed { text, .. }) if text == "Water the beans"));
    assert!(matches!(&kinds[3], Some(Marker::Keys { chord, .. }) if chord == "Enter"));
    assert!(
        steps[3].action_point().is_none(),
        "a key press is never a mouse dot"
    );
    let mut previous: Option<Vec<u8>> = None;
    for (index, step) in steps.iter().enumerate() {
        if index > 0 {
            ui.keyboard().press(chord!(ArrowDown))?;
        }
        let viewer = ui.state().trace().viewer.clone();
        let shown = viewer.shown(&steps);
        let after = shown.after.and_then(|f| f.rgba()).map(<[u8]>::to_vec);
        let changed = step.visual_change() == Some(true);
        let caption = ui
            .get_by_role(role::Image)
            .name("Snapshot")
            .resolve()?
            .node()
            .and_then(|n| n.description.clone())
            .unwrap_or_default();
        if changed {
            assert_ne!(after, previous, "step {} shows its own effect", index + 1);
            assert!(!caption.contains(NO_CHANGE), "{caption}");
        } else {
            assert!(caption.contains(NO_CHANGE), "step {}: {caption}", index + 1);
        }
        previous = after;
    }
    assert_eq!(
        steps[4].visual_change(),
        Some(false),
        "Enter on an empty field changes nothing"
    );
    let mut viewer = ui.state().trace().viewer.clone();
    viewer.snapshot = SnapshotTab::Action;
    viewer.selected = 3;
    let action = viewer.shown(&steps);
    assert_eq!(action.point, None);
    assert_eq!(action.badge.map(|b| b.1).as_deref(), Some("Key Enter"));
    viewer.selected = 1;
    assert!(
        viewer.shown(&steps).point.is_some(),
        "the click is marked where it landed"
    );
    Ok(())
}

// milestone: Traces and studio
#[test]
fn recent_traces_say_how_their_test_went_and_when() -> icedwright::Result {
    let scene = find(scenes::trace(), "trace-recent")?;
    let mut ui = opened(&scene, common::DESKTOP)?;
    expect(
        ui.get_by_role(role::ListItem)
            .name("a_failing_expect_says_what_it_found failed 28 Nov 2026 22:04 UTC"),
    )
    .to_be_visible()?;
    expect(
        ui.get_by_role(role::ListItem)
            .name("adds_an_item passed 28 Nov 2026 22:00 UTC"),
    )
    .to_be_visible()?;
    expect(
        ui.get_by_role(role::ListItem)
            .name("the_picker_shows_the_locator failed 26 Nov 2026 14:31 UTC"),
    )
    .to_be_visible()?;
    Ok(())
}
