//! The trace viewer, driven through icedwright on a trace the harness wrote for `todo`: the
//! actions list, the filmstrip, the snapshot tabs, the detail tabs, the locator picker, the
//! keyboard, exports, and the empty, loading and error states.

mod common;

use std::path::PathBuf;

use icedwright::prelude::*;
use icedwright::units::{Logical, Point, Size};
use icedwright_studio::viewer::{
    CompareMode, DetailTab, Mark, SnapshotTab, StepTimes, ViewerMessage,
};
use icedwright_studio::{Appearance, Message, StartMode, Studio};

fn open_at(
    name: &str,
    size: Size,
    exports: common::FakeExports,
) -> icedwright::Result<Harness<impl TestProgram<State = Studio, Message = Message>>> {
    let trace = common::todo_trace(name)?;
    common::studio(
        common::services_with(trace, common::no_app(), None, exports),
        StartMode::Trace(PathBuf::from("out/traces/todo.iwtrace")),
        size,
    )
}

fn open(
    name: &str,
) -> icedwright::Result<Harness<impl TestProgram<State = Studio, Message = Message>>> {
    open_at(name, common::DESKTOP, common::FakeExports::default())
}

/// The timeline slider's value at step `index`, which is where its tick sits, 0 to 1.
fn place_of(h: &Harness<impl TestProgram<State = Studio>>, index: usize) -> f64 {
    let places = StepTimes::of(h.state().trace().steps(), false).places();
    let at = places.get(index).or(places.last()).copied();
    f64::from(at.unwrap_or_default())
}

fn step_label(h: &Harness<impl TestProgram<State = Studio>>, index: usize) -> String {
    let label = h
        .state()
        .trace()
        .steps()
        .get(index)
        .map(|s| s.label.clone())
        .unwrap_or_default();
    format!("{} {label}", index + 1)
}

fn selected(h: &Harness<impl TestProgram<State = Studio>>) -> usize {
    h.state().trace().viewer.selected
}

fn missing(what: &str) -> icedwright::Error {
    icedwright::Error::other(std::io::Error::other(format!("{what} is missing")))
}

/// Where the middle of the todo app's Add button is drawn inside the Snapshot image, for the
/// step shown, relative to the image's corner.
fn add_on_snapshot(
    ui: &mut Harness<impl TestProgram<State = Studio, Message = Message>>,
) -> icedwright::Result<Logical<Point>> {
    let viewer = ui.state().trace().viewer.clone();
    let steps = ui.state().trace().steps().to_vec();
    let shown = viewer.shown(&steps);
    let frame = shown.after.ok_or_else(|| missing("the shown frame"))?;
    let tree = shown.tree.ok_or_else(|| missing("the shown tree"))?;
    let add = get_by_role(role::Button).name("Add");
    let id = icedwright_locator::resolve(tree, &add).map_err(icedwright::Error::other)?;
    let bounds = tree
        .get(id)
        .map(|n| n.bounds)
        .ok_or_else(|| missing("Add"))?;
    let centre = Point::new(
        bounds.x + bounds.width / 2.0,
        bounds.y + bounds.height / 2.0,
    );
    let image = ui
        .get_by_role(role::Image)
        .name("Snapshot")
        .resolve()?
        .node()
        .map(|n| n.bounds)
        .ok_or_else(|| missing("the snapshot"))?;
    Ok(common::on_image(image, frame.logical_size(), centre))
}

// milestone: Traces and studio
#[test]
fn a_trace_opens_at_its_failing_step_with_one_list_entry_per_step() -> icedwright::Result {
    let mut ui = open("opens")?;
    let steps = ui.state().trace().steps().len();
    assert_eq!(steps, 4, "fill, click, check and the failing expect");
    expect(
        ui.get_by_role(role::List)
            .name("Steps")
            .get_by_role(role::ListItem),
    )
    .to_have_count(steps)?;
    let failing = step_label(&ui, 3);
    expect(ui.get_by_role(role::ListItem).name(failing.as_str())).to_be_selected()?;
    expect(ui.get_by_role(role::ListItem).name(failing.as_str()))
        .to_have_accessible_description("failed")?;
    let banner = get_by_role(role::Alert).name(TextMatch::contains("Water the beans"));
    expect(ui.locate(banner.nth(0))).to_be_visible()?;
    expect(ui.get_by_role(role::Status).name("Failed")).to_be_visible()?;
    expect(
        ui.get_by_role(role::Status)
            .name("Step 4 of 4  ·  34 ms to 134 ms"),
    )
    .to_be_visible()?;
    Ok(())
}

// milestone: Traces and studio
#[test]
fn scrubbing_the_timeline_shows_that_steps_frame_and_tree_diff() -> icedwright::Result {
    let mut ui = open("scrubs")?;
    let at = place_of(&ui, 1);
    ui.get_by_role(role::Slider)
        .name("Timeline")
        .set_value(at)?;
    let add = step_label(&ui, 1);
    assert!(add.contains("click"), "{add}");
    expect(ui.get_by_role(role::ListItem).name(add.as_str())).to_be_selected()?;
    ui.get_by_role(role::Tab).name("After").click()?;
    expect(ui.get_by_role(role::Image).name("Snapshot"))
        .to_have_accessible_description("Step 2, after")?;
    ui.get_by_role(role::Tab).name("Tree").click()?;
    let row = get_by_role(role::Tree)
        .name("Semantic tree")
        .get_by_role(role::TreeItem)
        .name("listitem \"Buy milk\"");
    expect(ui.locate(&row)).to_have_accessible_description("added")?;
    ui.keyboard().press(chord!(Home))?;
    assert_eq!(selected(&ui), 0);
    expect(ui.get_by_role(role::Slider).name("Timeline")).to_have_value(0.0)?;
    Ok(())
}

// milestone: Traces and studio
#[test]
fn keys_move_through_the_steps_and_the_snapshot_tabs() -> icedwright::Result {
    let mut ui = open("keys")?;
    ui.keyboard().press(chord!(Home))?;
    assert_eq!(selected(&ui), 0);
    for expected in 1..4 {
        ui.keyboard().press(chord!(ArrowDown))?;
        assert_eq!(selected(&ui), expected);
    }
    ui.keyboard().press(chord!(ArrowDown))?;
    assert_eq!(selected(&ui), 3, "the last step stays selected");
    ui.keyboard().press(chord!("k"))?;
    assert_eq!(selected(&ui), 2);
    ui.keyboard().press(chord!("f"))?;
    assert_eq!(selected(&ui), 3, "F goes to the failure");
    ui.keyboard().press(chord!(Home))?;
    ui.keyboard().press(chord!("2"))?;
    assert_eq!(ui.state().trace().viewer.snapshot, SnapshotTab::Before);
    expect(ui.get_by_role(role::Tab).name("Before")).to_be_selected()?;
    ui.keyboard().press(chord!("4"))?;
    expect(ui.get_by_role(role::Image).name("Snapshot"))
        .to_have_accessible_description("Step 1, before and after")?;
    ui.keyboard().press(chord!(End))?;
    let last = step_label(&ui, 3);
    expect(ui.get_by_role(role::ListItem).name(last.as_str())).to_be_selected()?;
    Ok(())
}

// milestone: Traces and studio
#[test]
fn the_compare_switches_modes_and_leaves_the_arrows_stepping() -> icedwright::Result {
    let mut ui = open("compare")?;
    ui.keyboard().press(chord!(Home))?;
    ui.get_by_role(role::Tab).name("Compare").click()?;
    expect(ui.get_by_role(role::Tab).name("Slider")).to_be_selected()?;
    // Pressing the divider makes the compare the last thing pressed, where iced-cube's own
    // keys would move it.
    ui.get_by_role(role::Image).name("Snapshot").click()?;
    ui.keyboard().press(chord!(ArrowRight))?;
    assert_eq!(
        selected(&ui),
        1,
        "the arrow stepped rather than moving the divider"
    );
    ui.keyboard().press(chord!(End))?;
    assert_eq!(selected(&ui), 3);
    assert!((ui.state().trace().viewer.divider - 0.5).abs() < f32::EPSILON);
    ui.get_by_role(role::Tab).name("Side by side").click()?;
    expect(ui.get_by_role(role::Tab).name("Side by side")).to_be_selected()?;
    assert_eq!(ui.state().trace().viewer.compare, CompareMode::SideBySide);
    ui.get_by_role(role::Tab).name("Overlay").click()?;
    assert_eq!(ui.state().trace().viewer.compare, CompareMode::Overlay);
    expect(ui.get_by_role(role::Image).name("Snapshot"))
        .to_have_accessible_description(TextMatch::contains("Step 4, before and after"))?;
    Ok(())
}

// milestone: Traces and studio
#[test]
fn the_timeline_takes_its_own_keys_once_pressed() -> icedwright::Result {
    let mut ui = open("timeline-keys")?;
    let first = place_of(&ui, 0);
    ui.get_by_role(role::Slider)
        .name("Timeline")
        .set_value(first)?;
    ui.keyboard().press(chord!(ArrowRight))?;
    assert_eq!(selected(&ui), 1);
    let second = place_of(&ui, 1);
    expect(ui.get_by_role(role::Slider).name("Timeline")).to_have_value(second)?;
    ui.keyboard().press(chord!(End))?;
    assert_eq!(selected(&ui), 3);
    ui.keyboard().press(chord!(ArrowUp))?;
    assert_eq!(selected(&ui), 2, "studio's own keys still step");
    Ok(())
}

// milestone: Traces and studio
#[test]
fn clicking_a_row_selects_it_and_shows_its_call_log_messages_and_source() -> icedwright::Result {
    let mut ui = open("details")?;
    let add = step_label(&ui, 1);
    ui.get_by_role(role::ListItem).name(add.as_str()).click()?;
    assert_eq!(selected(&ui), 1);
    expect(ui.get_by_role(role::Tab).name("Call")).to_be_selected()?;
    expect(ui.get_by_role(role::TabPanel).name("Call"))
        .to_contain_text(TextMatch::contains("role=button[name=\"Add\"]"))?;
    ui.get_by_role(role::Tab).name("Log").click()?;
    let log = get_by_role(role::List)
        .name("Call log")
        .get_by_role(role::ListItem);
    expect(ui.locate(log.filter_has_text(TextMatch::contains("click at ")))).to_have_count(1)?;
    ui.get_by_role(role::Tab).name("Messages").click()?;
    let messages = get_by_role(role::List)
        .name("Messages")
        .get_by_role(role::ListItem);
    expect(ui.locate(messages.filter_has_text(TextMatch::contains("Add")))).to_have_count(1)?;
    ui.get_by_role(role::Tab).name("Source").click()?;
    expect(ui.get_by_role(role::TabPanel).name("Source"))
        .to_contain_text(TextMatch::contains("tests/common/mod.rs"))?;
    expect(
        ui.get_by_role(role::Row)
            .name("ui.get_by_role(role::Button).name(\"Add\").click()?;"),
    )
    .to_be_selected()?;
    ui.get_by_role(role::Tab).name("Tasks").click()?;
    expect(ui.get_by_role(role::TabPanel).name("Tasks")).to_be_visible()?;
    ui.get_by_role(role::Tab).name("State").click()?;
    expect(ui.get_by_role(role::Heading).name("No state recorded")).to_be_visible()?;
    Ok(())
}

// milestone: Traces and studio
#[test]
fn the_expect_logs_each_attempt_and_the_failure_screenshot_is_attached() -> icedwright::Result {
    let exports = common::FakeExports::default();
    let mut ui = open_at("attempts", common::DESKTOP, exports.clone())?;
    ui.get_by_role(role::Tab).name("Log").click()?;
    let attempts = get_by_role(role::List)
        .name("Call log")
        .get_by_role(role::ListItem);
    expect(ui.locate(attempts.filter_has_text(TextMatch::contains("0 matched"))))
        .to_have_count(2)?;
    ui.get_by_role(role::Tab).name("Attachments").click()?;
    let shot = get_by_role(role::List)
        .name("Attachments")
        .get_by_role(role::ListItem)
        .name(TextMatch::contains(".expect-1.png"));
    expect(ui.locate(shot.clone())).to_have_count(1)?;
    ui.locate(shot.get_by_role(role::Button).name("Save"))
        .click()?;
    let written = exports.written();
    let [(path, bytes)] = written.as_slice() else {
        return Err(missing("the saved attachment"));
    };
    assert!(path.starts_with("out/traces/todo.exports"), "{path:?}");
    assert!(bytes.starts_with(b"\x89PNG"));
    expect(
        ui.get_by_role(role::Status)
            .name(TextMatch::contains("Saved out/traces")),
    )
    .to_be_visible()?;
    Ok(())
}

// milestone: Traces and studio
#[test]
fn picking_a_tree_row_lists_locators_that_find_it() -> icedwright::Result {
    let mut ui = open("locators")?;
    let at = place_of(&ui, 1);
    ui.get_by_role(role::Slider)
        .name("Timeline")
        .set_value(at)?;
    ui.get_by_role(role::Tab).name("Tree").click()?;
    ui.get_by_role(role::TreeItem)
        .name("button \"Add\"")
        .click()?;
    expect(ui.get_by_role(role::TreeItem).name("button \"Add\"")).to_be_selected()?;
    ui.get_by_role(role::Tab).name("Locator").click()?;
    // Trace trees carry test ids, so the id comes first and role and name follow.
    let locators = get_by_role(role::List).name("Locators");
    let codes = locators
        .clone()
        .get_by_role(role::Text)
        .name(TextMatch::regex("^get_by"));
    expect(ui.locate(codes.clone().nth(0))).to_have_text("get_by_test_id(\"add\")")?;
    expect(ui.locate(codes.name("get_by_role(role::Button).name(\"Add\")"))).to_have_count(1)?;
    let copy = locators.get_by_role(role::Button).name("Copy");
    ui.locate(copy.clone()).scroll_into_view()?;
    ui.locate(copy).click()?;
    ui.expect_clipboard()
        .to_have_text("get_by_test_id(\"add\")")?;
    Ok(())
}

// milestone: Traces and studio
#[test]
fn the_picker_shows_the_locator_under_the_pointer_and_picks_it() -> icedwright::Result {
    let mut ui = open("picker")?;
    let add = step_label(&ui, 1);
    ui.get_by_role(role::ListItem).name(add.as_str()).click()?;
    ui.keyboard().press(chord!("p"))?;
    assert!(ui.state().trace().viewer.picking);
    expect(ui.get_by_role(role::ToggleButton).name("Pick locator")).to_be_pressed()?;
    let at = add_on_snapshot(&mut ui)?;
    ui.get_by_role(role::Image)
        .name("Snapshot")
        .hover_with(Hover::new().position(at))?;
    expect(ui.get_by_role(role::Text).name("get_by_test_id(\"add\")")).to_be_visible()?;
    ui.get_by_role(role::Image)
        .name("Snapshot")
        .click_with(Click::new().position(at))?;
    assert!(!ui.state().trace().viewer.picking, "a pick ends picking");
    expect(ui.get_by_role(role::Tab).name("Locator")).to_be_selected()?;
    expect(
        ui.get_by_role(role::List)
            .name("Locators")
            .get_by_text("get_by_test_id(\"add\")"),
    )
    .to_have_count(1)?;
    ui.keyboard().press(chord!(Ctrl + "c"))?;
    ui.expect_clipboard()
        .to_have_text("get_by_test_id(\"add\")")?;
    Ok(())
}

// milestone: Traces and studio
#[test]
fn a_typed_locator_counts_and_outlines_its_matches() -> icedwright::Result {
    let mut ui = open("typed")?;
    let check = step_label(&ui, 2);
    ui.get_by_role(role::ListItem)
        .name(check.as_str())
        .click()?;
    ui.get_by_role(role::Tab).name("Locator").click()?;
    ui.get_by_role(role::TextBox)
        .name("Locator")
        .fill("role=togglebutton")?;
    expect(ui.get_by_role(role::Status).name("3 matches")).to_be_visible()?;
    let viewer = ui.state().trace().viewer.clone();
    let outlines = viewer.outlines(ui.state().trace().steps());
    let matches = outlines.iter().filter(|o| o.mark == Mark::Match).count();
    assert_eq!(matches, 3);
    ui.get_by_role(role::TextBox)
        .name("Locator")
        .fill("role=button[name=\"Add\"]")?;
    expect(ui.get_by_role(role::Status).name("1 match")).to_be_visible()?;
    ui.get_by_role(role::TextBox)
        .name("Locator")
        .fill("role=")?;
    expect(
        ui.get_by_role(role::TabPanel)
            .name("Locator")
            .get_by_role(role::Alert),
    )
    .to_be_visible()?;
    Ok(())
}

// milestone: Traces and studio
#[test]
fn the_filter_narrows_the_actions_list() -> icedwright::Result {
    let mut ui = open("filter")?;
    ui.get_by_role(role::SearchBox)
        .name("Filter actions")
        .fill("click")?;
    let rows = get_by_role(role::List)
        .name("Steps")
        .get_by_role(role::ListItem);
    expect(ui.locate(rows.clone())).to_have_count(1)?;
    expect(ui.locate(rows.nth(0))).to_have_accessible_name(TextMatch::contains("2 click"))?;
    expect(ui.get_by_text("1 of 4")).to_be_visible()?;
    ui.get_by_role(role::SearchBox)
        .name("Filter actions")
        .fill("nothing like this")?;
    expect(ui.get_by_text("No step matches \"nothing like this\"")).to_be_visible()?;
    Ok(())
}

// milestone: Traces and studio
#[test]
fn hovering_the_filmstrip_previews_a_step_without_selecting_it() -> icedwright::Result {
    let mut ui = open("preview")?;
    ui.get_by_role(role::Tab).name("Action").click()?;
    ui.dispatch(Message::Trace(ViewerMessage::Preview(Some(0))))?;
    expect(ui.get_by_role(role::Image).name("Snapshot"))
        .to_have_accessible_description("Preview: step 1, as it was acted on")?;
    assert_eq!(selected(&ui), 3, "the selection stays on the failing step");
    ui.dispatch(Message::Trace(ViewerMessage::Preview(None)))?;
    expect(ui.get_by_role(role::Image).name("Snapshot")).to_have_accessible_description(
        "Step 4, as it was acted on  ·  No visual change in this step",
    )?;
    Ok(())
}

// milestone: Traces and studio
#[test]
fn hovering_the_timeline_previews_the_step_under_the_pointer() -> icedwright::Result {
    let mut ui = open("timeline-preview")?;
    ui.get_by_role(role::Tab).name("Action").click()?;
    let track = ui
        .get_by_role(role::Slider)
        .name("Timeline")
        .resolve()?
        .node()
        .map(|n| n.bounds)
        .ok_or_else(|| missing("the timeline"))?;
    let x = track.width * place_of(&ui, 0) as f32;
    ui.get_by_role(role::Slider)
        .name("Timeline")
        .hover_with(Hover::new().position(Logical(Point::new(x.max(0.5), track.height / 2.0))))?;
    expect(ui.get_by_role(role::Image).name("Snapshot"))
        .to_have_accessible_description("Preview: step 1, as it was acted on")?;
    assert_eq!(selected(&ui), 3, "hovering does not select");
    ui.get_by_role(role::Image).name("Snapshot").hover()?;
    expect(ui.get_by_role(role::Image).name("Snapshot")).to_have_accessible_description(
        "Step 4, as it was acted on  ·  No visual change in this step",
    )?;
    Ok(())
}

// milestone: Traces and studio
#[test]
fn save_and_export_write_beside_the_trace() -> icedwright::Result {
    let exports = common::FakeExports::default();
    let mut ui = open_at("exports", common::DESKTOP, exports.clone())?;
    let add = step_label(&ui, 1);
    ui.get_by_role(role::ListItem).name(add.as_str()).click()?;
    ui.get_by_role(role::Tab).name("After").click()?;
    ui.get_by_role(role::Button).name("Save PNG").click()?;
    ui.get_by_role(role::Button).name("Export steps").click()?;
    let written = exports.written();
    let [(png_path, png), (list_path, list)] = written.as_slice() else {
        return Err(missing("two exports"));
    };
    assert_eq!(
        png_path,
        &PathBuf::from("out/traces/todo.exports/step-002-after.png")
    );
    let shown = ui.state().trace().steps()[1]
        .frame_after
        .clone()
        .ok_or_else(|| missing("the frame after"))?;
    let saved = icedwright_studio::FrameImage::decode_png(png, shown.scale)
        .map_err(icedwright::Error::other)?;
    assert_eq!(saved.rgba(), shown.rgba(), "the PNG is the frame shown");
    assert_eq!(
        list_path,
        &PathBuf::from("out/traces/todo.exports/steps.md")
    );
    let list = String::from_utf8_lossy(list);
    assert!(
        list.contains("| 2 | `click role=button[name=\"Add\"]`"),
        "{list}"
    );
    expect(
        ui.get_by_role(role::Status)
            .name("Saved out/traces/todo.exports/steps.md"),
    )
    .to_be_visible()?;
    ui.get_by_role(role::Button).name("Dismiss").click()?;
    expect(ui.get_by_role(role::Button).name("Dismiss")).to_have_count(0)?;
    Ok(())
}

// milestone: Traces and studio
#[test]
fn the_shortcuts_panel_lists_every_binding_and_closes_with_escape() -> icedwright::Result {
    let mut ui = open("shortcuts")?;
    ui.keyboard().press(chord!(Shift + "?"))?;
    assert!(ui.state().shows_shortcuts(), "? opens the panel");
    let panel = get_by_role(role::Dialog).name("Keyboard shortcuts");
    expect(ui.locate(panel.clone())).to_be_visible()?;
    expect(ui.locate(panel.clone().get_by_role(role::ListItem)))
        .to_have_count(icedwright_studio::keys::BINDINGS.len())?;
    expect(
        ui.locate(
            panel
                .clone()
                .get_by_role(role::ListItem)
                .name("Step over: F10"),
        ),
    )
    .to_be_visible()?;
    ui.keyboard().press(chord!(Escape))?;
    expect(ui.locate(panel)).to_have_count(0)?;
    Ok(())
}

// milestone: Traces and studio
#[test]
fn the_theme_switches_from_the_sidebar_and_by_key() -> icedwright::Result {
    let mut ui = open("theme")?;
    ui.get_by_role(role::Button).name("Dark theme").click()?;
    assert_eq!(ui.state().appearance(), Appearance::Dark);
    expect(ui.get_by_role(role::Button).name("Light theme")).to_be_visible()?;
    ui.keyboard().press(chord!(Ctrl + Shift + "d"))?;
    assert_eq!(ui.state().appearance(), Appearance::Light);
    Ok(())
}

// milestone: Traces and studio
#[test]
fn the_viewer_works_at_800_by_600_and_at_1920_by_1080() -> icedwright::Result {
    let mut large = open_at(
        "large",
        Size::new(1920.0, 1080.0),
        common::FakeExports::default(),
    )?;
    expect(large.get_by_role(role::List).name("Steps")).to_be_in_viewport()?;
    expect(large.get_by_role(role::Image).name("Snapshot")).to_be_in_viewport()?;
    expect(large.get_by_role(role::TabList).name("Details")).to_be_in_viewport()?;
    let mut small = open_at(
        "small",
        Size::new(800.0, 600.0),
        common::FakeExports::default(),
    )?;
    expect(small.get_by_role(role::Slider).name("Timeline")).to_be_visible()?;
    expect(small.get_by_role(role::Image).name("Snapshot")).to_be_in_viewport()?;
    small.get_by_role(role::Tab).name("Actions").click()?;
    expect(small.get_by_role(role::List).name("Steps")).to_be_in_viewport()?;
    small.get_by_role(role::Tab).name("Details").click()?;
    expect(small.get_by_role(role::TabList).name("Details")).to_be_in_viewport()?;
    Ok(())
}

// milestone: Traces and studio
#[test]
fn a_narrow_window_shows_one_pane_at_a_time_behind_a_switcher() -> icedwright::Result {
    let mut ui = open_at("narrow", common::NARROW, common::FakeExports::default())?;
    expect(ui.get_by_role(role::Tab).name("Snapshot")).to_be_selected()?;
    expect(ui.get_by_role(role::List).name("Steps")).to_have_count(0)?;
    ui.get_by_role(role::Tab).name("Actions").click()?;
    let fill = step_label(&ui, 0);
    ui.get_by_role(role::ListItem).name(fill.as_str()).click()?;
    assert_eq!(selected(&ui), 0);
    ui.get_by_role(role::Tab).name("Details").click()?;
    ui.get_by_role(role::Tab).name("Log").click()?;
    assert_eq!(ui.state().trace().viewer.tab, DetailTab::Log);
    expect(ui.get_by_role(role::Button).name("Copy locator")).to_be_in_viewport()?;
    Ok(())
}

// milestone: Traces and studio
#[test]
fn an_empty_studio_opens_the_trace_typed_into_it() -> icedwright::Result {
    let trace = common::todo_trace("typed-path")?;
    let mut ui = common::studio(
        common::services(trace, common::no_app(), None),
        StartMode::Empty,
        common::DESKTOP,
    )?;
    expect(ui.get_by_role(role::Heading).name("Open a trace")).to_be_visible()?;
    ui.get_by_role(role::Button).name("Open").click()?;
    expect(
        ui.get_by_role(role::Alert)
            .name("Type the path of an .iwtrace file"),
    )
    .to_be_visible()?;
    ui.get_by_role(role::TextBox)
        .name("Trace file")
        .fill("out/traces/todo.iwtrace")?;
    ui.get_by_role(role::Button).name("Open").click()?;
    expect(ui.get_by_role(role::List).name("Steps")).to_be_visible()?;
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
    expect(ui.get_by_role(role::Alert))
        .to_have_accessible_name("broken.iwtrace is not a trace this studio can read")?;
    expect(ui.get_by_role(role::Alert)).to_contain_text(TextMatch::contains("corrupt archive"))?;
    expect(ui.get_by_role(role::Button).name("Open a trace")).to_be_enabled()?;
    Ok(())
}

// milestone: Traces and studio
#[test]
fn a_trace_still_being_read_says_so() -> icedwright::Result {
    let mut services = common::services(Vec::new(), common::no_app(), None);
    services.traces = std::sync::Arc::new(common::Forever);
    let mut ui = common::studio(
        services,
        StartMode::Trace(PathBuf::from("slow.iwtrace")),
        common::DESKTOP,
    )?;
    expect(ui.get_by_role(role::Status).name("Opening slow.iwtrace")).to_be_visible()?;
    expect(ui.get_by_role(role::List).name("Steps")).to_have_count(0)?;
    Ok(())
}

/// How many different colours the snapshot pane draws.
fn snapshot_colours(
    ui: &mut Harness<impl TestProgram<State = Studio, Message = Message>>,
) -> icedwright::Result<usize> {
    let bounds = ui
        .get_by_role(role::Image)
        .name("Snapshot")
        .resolve()?
        .node()
        .map(|n| n.bounds)
        .ok_or_else(|| icedwright::Error::other(std::io::Error::other("no snapshot")))?;
    let window = ui.main_window()?.id();
    let frame = ui.render(window)?;
    let crop = frame
        .crop(Logical(icedwright::units::Rect::new(
            Point::new(bounds.x, bounds.y),
            Size::new(bounds.width, bounds.height),
        )))
        .map_err(icedwright::Error::other)?;
    let colours: std::collections::BTreeSet<&[u8]> = crop.rgba().chunks(4).collect();
    Ok(colours.len())
}

// milestone: Traces and studio
#[test]
fn the_snapshot_shows_at_actual_size_and_fits_again_and_the_dock_folds() -> icedwright::Result {
    let mut ui = open("zoom")?;
    expect(ui.get_by_role(role::ToggleButton).name("Fit to pane")).to_be_pressed()?;
    ui.keyboard().press(chord!("="))?;
    assert_eq!(ui.state().trace().viewer.zoom, Some(1.0));
    expect(ui.get_by_role(role::ToggleButton).name("Actual size")).to_be_pressed()?;
    let actual = snapshot_colours(&mut ui)?;
    assert!(
        actual > 8,
        "at actual size the snapshot still draws the app, not a blank pane ({actual} colours)"
    );
    ui.get_by_role(role::ToggleButton)
        .name("Fit to pane")
        .click()?;
    assert_eq!(ui.state().trace().viewer.zoom, None);
    assert!(
        snapshot_colours(&mut ui)? > 8,
        "fitted again, the snapshot draws the app"
    );
    ui.get_by_role(role::Button).name("Hide details").click()?;
    expect(ui.get_by_role(role::TabPanel)).to_have_count(0)?;
    ui.keyboard().press(chord!("d"))?;
    expect(ui.get_by_role(role::TabPanel).name("Call")).to_be_visible()?;
    Ok(())
}

/// A session whose `expect` names an item that is not there, next to one that nearly is.
fn misspelt_item(dir: &std::path::Path) -> icedwright::Result<()> {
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
    ui.get_by_test_id(todo::Ids::NewItem)
        .into_role::<role::TextBox>()
        .fill("Buy milk")?;
    ui.get_by_role(role::Button).name("Add").click()?;
    let missing = expect(ui.get_by_role(role::ListItem).name("Buy milks"))
        .timeout(VirtualDuration::from_millis(100))
        .to_be_visible();
    if missing.is_ok() {
        return Err(icedwright::Error::other(std::io::Error::other(
            "the misspelt item must not be found",
        )));
    }
    Ok(())
}

// milestone: Traces and studio
#[test]
fn a_failure_says_why_up_front_and_outlines_the_closest_node() -> icedwright::Result {
    let trace = common::record_trace("misspelt", misspelt_item)?;
    let mut ui = common::studio(
        common::services(trace, common::no_app(), None),
        StartMode::Trace(PathBuf::from("misspelt.iwtrace")),
        common::DESKTOP,
    )?;
    let reason = "Expected visible, received not attached; closest: listitem \"Buy milk\"";
    expect(
        ui.get_by_role(role::Alert)
            .get_by_role(role::Text)
            .name(reason),
    )
    .to_be_visible()?;
    let viewer = &ui.state().trace().viewer;
    let outlines = viewer.outlines(ui.state().trace().steps());
    assert!(
        outlines.iter().any(|o| o.mark == Mark::Closest),
        "the failing step outlines the node its locator came closest to"
    );
    let call = get_by_role(role::TabPanel).name("Call");
    expect(ui.locate(call.get_by_role(role::Alert)))
        .to_contain_text(TextMatch::contains("Received: not attached"))?;
    Ok(())
}
