//! The annotated build's semantic tree, pinned as YAML, and the confirmation dialog marked
//! `modal`, which makes everything behind it inert.

mod common;

use icedwright::prelude::*;
use icedwright::snapshot::YamlOptions;
use icedwright_semantics::yaml;
use todo::Ids;

// milestone: Core
#[test]
fn the_annotated_list_is_pinned_as_yaml() -> icedwright::Result {
    let mut h = common::with_titles(&["Buy milk", "Water the beans", "Sow the leeks"])?;
    h.get_by_role(role::CheckBox)
        .name("Water the beans")
        .check()?;
    let tree = h.tree()?;
    let list = h.get_by_test_id(Ids::TodoList).resolve()?;
    let options = YamlOptions {
        include_ids: true,
        ..YamlOptions::default()
    };
    insta::assert_snapshot!(yaml::write(&tree, list.id, &options));
    Ok(())
}

// milestone: Core
#[test]
fn the_modal_dialog_makes_the_list_inert() -> icedwright::Result {
    let mut h = common::with_titles(&["Buy milk", "Water the beans"])?;
    h.get_by_role(role::ListItem)
        .name("Buy milk")
        .get_by_role(role::Button)
        .name("Delete")
        .click()?;
    let tree = h.tree()?;
    let list = h
        .get_by_test_id(Ids::TodoList)
        .include_hidden(true)
        .resolve()?;
    assert!(
        tree.descendants(list.id)
            .chain([list.id])
            .filter_map(|id| tree.get(id))
            .all(|node| node.states.inert),
        "every node of the list is inert"
    );
    expect(h.get_by_role(role::ListItem)).to_have_count(0)?;
    let error = common_click_error(&mut h)?;
    assert!(error.contains("inert behind a modal"), "{error}");
    insta::assert_snapshot!(common::window_yaml(&mut h)?);
    Ok(())
}

/// The error a click on a row's checkbox behind the dialog gives.
fn common_click_error<P: TestProgram>(h: &mut Harness<P>) -> icedwright::Result<String> {
    let result = h
        .get_by_role(role::CheckBox)
        .name("Water the beans")
        .include_hidden(true)
        .click_with(Click::new().timeout(VirtualDuration::from_millis(100)));
    match result {
        Err(icedwright::Error::Action(error)) => Ok(error.to_string()),
        other => Err(icedwright::Error::other(std::io::Error::other(format!(
            "the click behind the dialog was expected to fail, got {other:?}"
        )))),
    }
}
