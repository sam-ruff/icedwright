//! Semantic snapshots of the annotated list: a partial template matched exactly at one level,
//! the report when an item is missing, and a whole-list snapshot kept by `insta`.

mod common;

use icedwright::prelude::*;
use icedwright::snapshot::SemanticOptions;
use todo::Ids;

const THREE: [&str; 3] = ["Buy milk", "Water the beans", "Sow the leeks"];

// milestone: Visual snapshots and the matrix
#[test]
fn the_filtered_list_matches_its_template_exactly() -> icedwright::Result {
    let mut h = common::with_titles(&THREE)?;
    h.get_by_role(role::CheckBox)
        .name("Sow the leeks")
        .check()?;
    h.get_by_role(role::CheckBox)
        .name("Show completed")
        .uncheck()?;
    h.get_by_role(role::ToggleButton).name("Active").click()?;
    h.get_by_test_id(Ids::TodoList).to_match_semantic(
        r#"
        - /children: equal
        - listitem "Buy milk":
          - checkbox "Buy milk" [checked=false]
        - listitem "Water the beans":
          - checkbox "Water the beans" [checked=false]
        "#,
    )?;
    Ok(())
}

// milestone: Visual snapshots and the matrix
#[test]
fn a_missing_item_is_reported_beside_the_actual_tree() -> icedwright::Result {
    let mut h = common::with_titles(&THREE)?;
    h.get_by_role(role::ListItem)
        .name("Water the beans")
        .get_by_role(role::Button)
        .name("Delete")
        .click()?;
    h.get_by_role(role::Dialog)
        .get_by_role(role::Button)
        .name("Delete")
        .click()?;
    let result = h.get_by_test_id(Ids::TodoList).to_match_semantic_with(
        r#"
        - /children: equal
        - listitem "Buy milk"
        - listitem "Water the beans"
        - listitem "Sow the leeks"
        "#,
        &SemanticOptions::new().timeout(VirtualDuration::from_millis(100)),
    );
    let Err(error) = result else {
        return Err(icedwright::Error::other(std::io::Error::other(
            "the template matched a list with an item deleted",
        )));
    };
    let text = error.to_string();
    assert!(text.contains("listitem \"Water the beans\""), "{text}");
    assert!(text.contains("listitem \"Sow the leeks\""), "{text}");
    Ok(())
}

// milestone: Visual snapshots and the matrix
#[test]
fn the_whole_list_is_kept_as_a_semantic_snapshot() -> icedwright::Result {
    let mut h = common::with_titles(&THREE)?;
    h.get_by_role(role::CheckBox).name("Buy milk").check()?;
    assert_semantic_snapshot!(h.get_by_test_id(Ids::TodoList));
    Ok(())
}
