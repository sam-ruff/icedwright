//! Overlays: a tree row's context menu and its "Archive" confirmation, the "File" dropdown,
//! the command palette and the toasts they raise.
//!
//! iced-cube's `icedwright` feature (upstream.md, `cube-feature`) is not released, so menu
//! rows are plain text in an overlay layer and the dialog has no `Scrim`. These tests find
//! them by text and assert what the harness can tell today.

mod common;

use cube::Section;
use icedwright::actions::{ActionFailure, Blocker, NotActionable};
use icedwright::prelude::*;
use icedwright::{ActionError, Error};

use common::tree_item;

// milestone: Tasks, fakes and iced-cube
#[test]
fn escape_closes_a_context_menu_and_the_next_click_reaches_the_tree() -> icedwright::Result {
    let mut h = common::harness()?;
    h.locate(tree_item("Readme")).right_click()?;
    expect(h.get_by_text("Archive")).to_be_visible()?;

    h.keyboard().press(chord!(Escape))?;
    expect(h.get_by_text("Archive")).to_be_hidden()?;

    h.locate(tree_item("Readme")).click()?;
    expect(h.locate(tree_item("Readme"))).to_be_selected()?;
    expect(h.get_by_role(role::TabPanel).name("Readme")).to_be_visible()?;
    Ok(())
}

// milestone: Tasks, fakes and iced-cube
#[test]
fn archive_asks_first_and_cancel_keeps_the_row() -> icedwright::Result {
    let mut h = common::harness()?;
    h.locate(tree_item("Readme")).right_click()?;
    h.get_by_text("Archive").click()?;
    expect(h.get_by_text("Archive item?")).to_be_visible()?;
    expect(h.get_by_text("Readme will be moved to the archive.")).to_be_visible()?;

    h.get_by_role(role::Button).name("Cancel").click()?;
    expect(h.get_by_text("Archive item?")).to_be_hidden()?;
    expect(h.locate(tree_item("Readme"))).to_be_visible()?;
    Ok(())
}

// milestone: Tasks, fakes and iced-cube
#[test]
fn confirming_the_archive_removes_the_row_and_says_so() -> icedwright::Result {
    let mut h = common::harness()?;
    h.locate(tree_item("Readme")).right_click()?;
    h.get_by_text("Archive").click()?;
    h.get_by_role(role::Button).name("Archive").click()?;
    expect(h.locate(tree_item("Readme"))).to_have_count(0)?;
    expect(h.get_by_text("Archived Readme")).to_be_visible()?;
    Ok(())
}

// milestone: Tasks, fakes and iced-cube
#[test]
fn a_click_under_the_archive_dialog_is_refused_until_it_closes() -> icedwright::Result {
    let mut h = common::harness()?;
    h.locate(tree_item("Readme")).right_click()?;
    h.get_by_text("Archive").click()?;

    let error = h.get_by_role(role::Button).name("Commands").click().err();
    let refused = matches!(
        &error,
        Some(Error::Action(ActionError {
            reason: ActionFailure::Timeout { last, .. },
            ..
        })) if matches!(**last, Blocker::Check(NotActionable::UnannotatedScrim { .. }))
    );
    assert!(refused, "{error:?}");
    assert_eq!(h.state().section(), Section::Library);

    h.get_by_role(role::Button).name("Cancel").click()?;
    h.get_by_role(role::Button).name("Commands").click()?;
    expect(h.get_by_text("Show rows")).to_be_visible()?;
    Ok(())
}

// milestone: Tasks, fakes and iced-cube
#[test]
fn the_file_menu_opens_and_its_item_raises_a_toast() -> icedwright::Result {
    let mut h = common::harness()?;
    common::show(&mut h, "Controls")?;
    h.get_by_role(role::Button).name("File").click()?;
    expect(h.get_by_role(role::Button).name("File")).to_be_expanded()?;
    h.get_by_text("New document").click()?;
    expect(h.get_by_text("New document")).to_be_visible()?;
    (!expect(h.get_by_role(role::Button).name("File"))).to_be_expanded()?;
    Ok(())
}

// milestone: Tasks, fakes and iced-cube
#[test]
fn the_command_palette_switches_the_page() -> icedwright::Result {
    let mut h = common::harness()?;
    h.get_by_role(role::Button).name("Commands").click()?;
    h.get_by_text("Show rows").click()?;
    expect(h.get_by_role(role::List).name("Rows")).to_be_visible()?;
    assert_eq!(h.state().section(), Section::Rows);
    Ok(())
}
