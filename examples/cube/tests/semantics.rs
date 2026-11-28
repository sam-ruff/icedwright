//! What the app's annotations put in the semantic tree: typed test ids for every component,
//! and the pointer reading of a control under the plain `stack` and `opaque` dialog.

mod common;

use cube::Ids;
use icedwright::prelude::*;
use icedwright_types::state::CursorSeen;

// milestone: Tasks, fakes and iced-cube
#[test]
fn every_component_is_found_by_its_typed_test_id() -> icedwright::Result {
    let mut h = common::harness()?;
    expect(h.get_by_test_id(Ids::Sections)).to_have_role(Role::Navigation)?;
    expect(h.get_by_test_id(Ids::Tree)).to_have_role(Role::Tree)?;
    expect(h.get_by_test_id(Ids::TreeRow(3))).to_have_accessible_name("Readme")?;
    expect(h.get_by_test_id(Ids::Documents)).to_have_role(Role::TabList)?;

    common::show(&mut h, "Controls")?;
    expect(h.get_by_test_id(Ids::FileMenu)).to_have_accessible_name("File")?;
    expect(h.get_by_test_id(Ids::StatusSelect)).to_have_role(Role::ComboBox)?;
    expect(h.get_by_test_id(Ids::TitleField)).to_have_role(Role::TextBox)?;

    common::show(&mut h, "Rows")?;
    expect(h.get_by_test_id(Ids::Rows)).to_have_role(Role::List)?;

    common::show(&mut h, "Reading")?;
    expect(h.get_by_test_id(Ids::Reading)).to_have_role(Role::Document)?;
    Ok(())
}

// --8<-- [start:template]
// milestone: Visual snapshots and the matrix
#[test]
fn the_library_lists_its_four_roots_in_order() -> icedwright::Result {
    let mut h = common::harness()?;
    h.get_by_role(role::Tree).name("Library").to_match_semantic(
        r#"
            - /children: equal
            - treeitem "Projects" [expanded=false] [level=1]
            - treeitem "Notes" [expanded=false]
            - treeitem /Read(me)?/
            - treeitem "Changelog"
            "#,
    )
}
// --8<-- [end:template]

// milestone: Tasks, fakes and iced-cube
#[test]
fn a_control_under_the_plain_dialog_sees_a_levitating_cursor() -> icedwright::Result {
    let mut h = common::harness()?;
    common::show(&mut h, "Controls")?;
    let notify = get_by_role(role::Button).name("Notify");
    let centre = h
        .locate(&notify)
        .resolve()?
        .node()
        .map(|n| n.bounds.center());
    h.get_by_role(role::Button)
        .name("Open plain dialog")
        .click()?;
    expect(h.get_by_test_id(Ids::PlainDialog)).to_be_visible()?;

    let Some(centre) = centre else {
        return Err(icedwright::Error::other(std::io::Error::other(
            "Notify has no node",
        )));
    };
    // A reading lasts one frame, so it is read from the interface that handled the move.
    let window = h.main_window()?.id();
    let moved = iced::Event::Mouse(iced::mouse::Event::CursorMoved {
        position: iced::Point::new(centre.x, centre.y),
    });
    let probed = h.send_probed(window, &[moved])?;
    let seen = probed
        .tree
        .iter()
        .find(|n| n.role == Role::Button && n.name.as_deref() == Some("Notify"))
        .and_then(|n| n.cursor_seen);
    assert_eq!(seen, Some(CursorSeen::Levitating));
    Ok(())
}
