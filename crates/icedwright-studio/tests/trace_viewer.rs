//! The trace viewer, driven through icedwright on a trace the harness wrote for `todo`.

mod common;

use icedwright::prelude::*;
use icedwright::units::Size;
use icedwright_studio::StartMode;
use std::path::PathBuf;

fn open(
    name: &str,
    size: Size,
) -> icedwright::Result<
    Harness<
        impl TestProgram<State = icedwright_studio::Studio, Message = icedwright_studio::Message>,
    >,
> {
    let trace = common::todo_trace(name)?;
    common::studio(
        common::services(trace, common::no_app(), None),
        StartMode::Trace(PathBuf::from("todo.iwtrace")),
        size,
    )
}

fn step_label(
    h: &Harness<impl TestProgram<State = icedwright_studio::Studio>>,
    index: usize,
) -> String {
    let model = h.state().trace().model.clone();
    let label = model
        .and_then(|m| m.steps.get(index).map(|s| s.label.clone()))
        .unwrap_or_default();
    format!("{} {label}", index + 1)
}

// milestone: Traces and studio
#[test]
fn a_trace_opens_at_its_failing_step_with_one_list_entry_per_step() -> icedwright::Result {
    let mut ui = open("opens", common::DESKTOP)?;
    let steps = ui
        .state()
        .trace()
        .model
        .as_ref()
        .map(|m| m.steps.len())
        .unwrap_or_default();
    assert_eq!(steps, 4, "fill, click, check and the failing expect");
    expect(
        ui.get_by_role(role::List)
            .name("Steps")
            .get_by_role(role::ListItem),
    )
    .to_have_count(steps)?;
    let failing = step_label(&ui, 3);
    expect(ui.get_by_role(role::ListItem).name(failing.as_str())).to_be_selected()?;
    expect(ui.get_by_role(role::Alert)).to_be_visible()?;
    Ok(())
}

// milestone: Traces and studio
#[test]
fn scrubbing_the_timeline_shows_that_steps_frame_and_tree_diff() -> icedwright::Result {
    let mut ui = open("scrubs", common::DESKTOP)?;
    ui.get_by_role(role::Slider)
        .name("Timeline")
        .set_value(1.0)?;
    let add = step_label(&ui, 1);
    assert!(add.contains("click"), "{add}");
    expect(ui.get_by_role(role::ListItem).name(add.as_str())).to_be_selected()?;
    expect(ui.get_by_role(role::Image).name("Frame"))
        .to_have_accessible_description("before and after step 2")?;
    let row = get_by_role(role::Tree)
        .name("Semantic tree")
        .get_by_role(role::TreeItem)
        .name("listitem \"Buy milk\"");
    expect(ui.locate(&row)).to_have_accessible_description("added")?;
    Ok(())
}

// milestone: Traces and studio
#[test]
fn selecting_a_step_shows_its_messages_and_source_line() -> icedwright::Result {
    let mut ui = open("messages", common::DESKTOP)?;
    let add = step_label(&ui, 1);
    ui.get_by_role(role::ListItem).name(add.as_str()).click()?;
    ui.get_by_role(role::Tab).name("Messages").click()?;
    expect(ui.get_by_role(role::Tab).name("Messages")).to_be_selected()?;
    let messages = get_by_role(role::List)
        .name("Messages")
        .get_by_role(role::ListItem);
    expect(ui.locate(messages.filter_has_text(TextMatch::contains("Add")))).to_have_count(1)?;
    ui.get_by_role(role::Tab).name("Source").click()?;
    expect(ui.get_by_role(role::TabPanel).name("Source"))
        .to_contain_text(TextMatch::contains("tests/common/mod.rs"))?;
    Ok(())
}

// milestone: Traces and studio
#[test]
fn picking_a_tree_row_lists_locators_that_find_it() -> icedwright::Result {
    let mut ui = open("locators", common::DESKTOP)?;
    ui.get_by_role(role::Slider)
        .name("Timeline")
        .set_value(1.0)?;
    ui.get_by_role(role::TreeItem)
        .name("button \"Add\"")
        .click()?;
    expect(ui.get_by_role(role::TreeItem).name("button \"Add\"")).to_be_selected()?;
    ui.get_by_role(role::Tab).name("Locators").click()?;
    // Trace trees carry test ids, so the id comes first and role and name follow.
    let texts = get_by_role(role::List)
        .name("Locators")
        .get_by_role(role::Text);
    expect(ui.locate(texts.clone().nth(2))).to_have_text("get_by_test_id(\"add\")")?;
    expect(ui.locate(texts.clone().nth(1))).to_have_text("Recommended, matches 1")?;
    expect(
        ui.locate(
            get_by_role(role::List)
                .name("Locators")
                .get_by_text("get_by_role(role::Button).name(\"Add\")"),
        ),
    )
    .to_be_visible()?;
    Ok(())
}

// milestone: Traces and studio
#[test]
fn the_viewer_works_at_800_by_600_and_at_1920_by_1080() -> icedwright::Result {
    for (name, size) in [
        ("small", Size::new(800.0, 600.0)),
        ("large", Size::new(1920.0, 1080.0)),
    ] {
        let mut ui = open(name, size)?;
        expect(ui.get_by_role(role::Slider).name("Timeline")).to_be_visible()?;
        expect(ui.get_by_role(role::List).name("Steps")).to_be_in_viewport()?;
        expect(ui.get_by_role(role::Image).name("Frame")).to_be_in_viewport()?;
        expect(ui.get_by_role(role::TabList).name("Details")).to_be_in_viewport()?;
    }
    Ok(())
}

// milestone: Traces and studio
#[test]
fn a_damaged_trace_is_reported() -> icedwright::Result {
    let mut ui = common::studio(
        common::services(b"not a zip".to_vec(), common::no_app(), None),
        StartMode::Trace(PathBuf::from("broken.iwtrace")),
        common::DESKTOP,
    )?;
    expect(ui.get_by_role(role::Alert)).to_contain_text(TextMatch::contains("corrupt archive"))?;
    Ok(())
}
