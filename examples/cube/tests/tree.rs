//! The library tree: lazy children behind a named task, expanding and collapsing, opening a
//! document in a tab, and dragging rows to reorder them.

mod common;

use cube::library::LoadChildren;
use icedwright::prelude::*;

use common::tree_item;

// milestone: Tasks, fakes and iced-cube
#[test]
fn a_lazy_row_is_busy_while_its_children_are_held() -> icedwright::Result {
    let mut h = common::builder()
        .tasks(|rules| {
            rules.hold::<LoadChildren>();
        })
        .build()?;
    h.get_by_role(role::Button)
        .name("Expand Projects")
        .click()?;
    h.expect_tasks().to_have_held::<LoadChildren>()?;
    expect(h.get_by_text("Loading...")).to_be_visible()?;
    insta::assert_snapshot!(common::yaml(h.locate(tree_item("Projects")))?, @r#"
    - treeitem "Projects" [expanded] [selected=false] [busy] [level=1] [position=1] [set-size=4]:
      - button "Collapse Projects":
        - textbox [focused=false] [multiline] [focusable]
        - text: v
      - text [hidden]
      - text: Projects
      - text: Loading...
    "#);

    h.tasks().release::<LoadChildren>()?;
    expect(h.locate(tree_item("Roadmap"))).to_be_visible()?;
    expect(h.get_by_text("Loading...")).to_be_hidden()?;
    let projects = common::yaml(h.locate(tree_item("Projects")))?;
    assert!(projects.contains("[busy=false]"), "{projects}");
    Ok(())
}

// milestone: Tasks, fakes and iced-cube
#[test]
fn expand_and_collapse_move_a_folder_between_its_states() -> icedwright::Result {
    let mut h = common::harness()?;
    h.locate(tree_item("Projects")).expand()?;
    expect(h.locate(tree_item("Projects"))).to_be_expanded()?;
    expect(h.locate(tree_item("Roadmap"))).to_have_level(2)?;
    expect(h.locate(tree_item("Projects"))).to_have_level(1)?;

    h.locate(tree_item("Projects")).collapse()?;
    (!expect(h.locate(tree_item("Projects")))).to_be_expanded()?;
    expect(h.locate(tree_item("Roadmap"))).to_have_count(0)?;
    Ok(())
}

// --8<-- [start:coverage]
// milestone: Audits and exploration
#[test]
fn expanding_a_folder_covers_the_toggle_message() -> icedwright::Result {
    let mut h = common::harness()?;
    h.locate(tree_item("Projects")).expand()?;

    let missing: Vec<String> = h
        .coverage()
        .missing()
        .iter()
        .map(|variant| variant.to_string())
        .collect();
    assert!(!missing.iter().any(|v| v == "Toggle"), "{missing:?}");
    assert!(missing.iter().any(|v| v == "Notify"), "{missing:?}");

    let file = icedwright::CoverageFile::of("tree::expanding_a_folder", &mut h);
    let Some(messages) = &file.messages else {
        return Err(icedwright::Error::other(std::io::Error::other(
            "Message derives Messages, so the file lists its variants",
        )));
    };
    assert!(messages.known.iter().any(|v| v == "Notify"));
    assert_eq!(messages.seen.get("Toggle"), Some(&1));
    Ok(())
}
// --8<-- [end:coverage]

// milestone: Tasks, fakes and iced-cube
#[test]
fn clicking_a_row_opens_its_document_in_a_tab() -> icedwright::Result {
    let mut h = common::harness()?;
    h.locate(tree_item("Projects")).expand()?;
    h.locate(tree_item("Roadmap")).click()?;
    expect(h.locate(tree_item("Roadmap"))).to_be_selected()?;
    expect(h.get_by_role(role::TabPanel).name("Roadmap"))
        .to_have_text("The roadmap lists what ships this quarter.")?;
    assert_eq!(h.state().open_tabs(), [10]);
    Ok(())
}

// --8<-- [start:drag-yaml]
// milestone: Tasks, fakes and iced-cube
#[test]
fn dragging_a_row_onto_another_moves_it_there() -> icedwright::Result {
    let mut h = common::harness()?;
    h.locate(tree_item("Changelog"))
        .drag_to(tree_item("Projects"))?;
    insta::assert_snapshot!(common::yaml(h.get_by_role(role::Tree).name("Library"))?, @r#"
    - tree "Library":
      - treeitem "Changelog" [selected=false] [busy=false] [level=1] [position=1] [set-size=4]:
        - text [hidden]
        - text: Changelog
      - treeitem "Projects" [expanded=false] [selected=false] [busy=false] [level=1] [position=2] [set-size=4]:
        - button "Expand Projects":
          - textbox [focused=false] [multiline] [focusable]
          - text: ">"
        - text [hidden]
        - text: Projects
      - treeitem "Notes" [expanded=false] [selected=false] [busy=false] [level=1] [position=3] [set-size=4]:
        - button "Expand Notes":
          - textbox [focused=false] [multiline] [focusable]
          - text: ">"
        - text [hidden]
        - text: Notes
      - treeitem "Readme" [selected=false] [busy=false] [level=1] [position=4] [set-size=4]:
        - text [hidden]
        - text: Readme
    "#);
    assert!(h.state().open_tabs().is_empty(), "a drag is not a click");
    Ok(())
}
// --8<-- [end:drag-yaml]
