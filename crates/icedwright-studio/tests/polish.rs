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
    ui.get_by_role(role::ToggleButton)
        .name("More tabs")
        .click()?;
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

// milestone: Traces and studio
#[test]
fn recent_traces_say_how_their_test_went_and_when() -> icedwright::Result {
    let scene = find(scenes::trace(), "trace-recent")?;
    let mut ui = opened(&scene, common::DESKTOP)?;
    expect(
        ui.get_by_role(role::ListItem)
            .name("a_failing_expect_says_what_it_found failed just now"),
    )
    .to_be_visible()?;
    expect(
        ui.get_by_role(role::ListItem)
            .name("adds_an_item passed 5 min ago"),
    )
    .to_be_visible()?;
    expect(
        ui.get_by_role(role::ListItem)
            .name("the_picker_shows_the_locator failed 2 days ago"),
    )
    .to_be_visible()?;
    Ok(())
}
