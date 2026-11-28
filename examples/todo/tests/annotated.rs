//! The annotated build: the same flows by role and test id, strictness and scoping on the
//! repeated "Delete" buttons, the confirmation dialog, and layout relations at two widths.

mod common;

use icedwright::prelude::*;
use todo::{Annotations, Ids};

fn row(title: &str) -> Locator<role::ListItem> {
    get_by_test_id(Ids::TodoList)
        .get_by_role(role::ListItem)
        .name(title)
}

// milestone: Core
#[test]
fn adding_completing_and_filtering_by_role() -> icedwright::Result {
    let mut h = common::harness(Annotations::On)?;
    for title in ["Buy milk", "Water the beans"] {
        h.get_by_test_id(Ids::NewItem)
            .into_role::<role::TextBox>()
            .fill(title)?;
        h.get_by_test_id(Ids::Add).click()?;
    }
    expect(h.get_by_test_id(Ids::NewItem).into_role::<role::TextBox>()).to_have_value("")?;
    expect(h.locate(get_by_test_id(Ids::TodoList).get_by_role(role::ListItem))).to_have_count(2)?;

    h.get_by_role(role::CheckBox).name("Buy milk").check()?;
    expect(h.get_by_role(role::CheckBox).name("Buy milk")).to_be_checked()?;

    h.get_by_role(role::ToggleButton).name("Active").click()?;
    expect(h.get_by_role(role::ToggleButton).name("Active")).to_be_pressed()?;
    expect(h.locate(row("Buy milk"))).to_have_count(0)?;
    expect(h.locate(row("Water the beans"))).to_be_visible()?;

    h.get_by_role(role::ToggleButton)
        .name("Completed")
        .click()?;
    expect(h.locate(row("Buy milk"))).to_be_visible()?;
    expect(h.locate(row("Water the beans"))).to_have_count(0)?;
    Ok(())
}

// --8<-- [start:scoped-row]
// milestone: Core
#[test]
fn completing_and_deleting_an_item() -> icedwright::Result {
    let mut ui = common::harness(Annotations::On)?;
    ui.get_by_placeholder("What needs doing?")
        .into_role::<role::TextBox>()
        .fill("Water the beans")?;
    ui.keyboard().press(chord!(Enter))?;

    // A row's text is its title and "Delete", so a bare string, which matches whole text,
    // would not find it.
    let row = ui
        .get_by_role(role::ListItem)
        .filter(has_text(TextMatch::contains("Water the beans")));
    row.get_by_role(role::CheckBox).check()?;
    expect(ui.get_by_role(role::CheckBox).name("Water the beans")).to_be_checked()?;

    ui.get_by_role(role::ListItem)
        .filter(has_text(TextMatch::contains("Water the beans")))
        .get_by_role(role::Button)
        .name("Delete")
        .click()?;
    ui.get_by_role(role::Dialog)
        .name("Delete Water the beans?")
        .get_by_role(role::Button)
        .name("Delete")
        .click()?;
    expect(ui.get_by_text("Water the beans")).to_be_hidden()?;
    Ok(())
}
// --8<-- [end:scoped-row]

// --8<-- [start:strict]
// milestone: Core
#[test]
fn a_repeated_name_fails_strictly_and_passes_scoped_to_its_row() -> icedwright::Result {
    let mut h = common::with_titles(&["Buy milk", "Water the beans"])?;
    let error = h
        .get_by_role(role::Button)
        .name("Delete")
        .resolve()
        .err()
        .map(|error| error.to_string())
        .unwrap_or_default();
    assert!(error.contains("listitem \"Buy milk\""), "{error}");
    assert!(error.contains("listitem \"Water the beans\""), "{error}");

    h.locate(
        row("Water the beans")
            .get_by_role(role::Button)
            .name("Delete"),
    )
    .click()?;
    assert_eq!(h.state().confirming(), Some(todo::store::ItemId(2)));
    Ok(())
}
// --8<-- [end:strict]

// milestone: Core
#[test]
fn the_open_dialog_makes_its_button_the_only_delete() -> icedwright::Result {
    let mut h = common::with_titles(&["Buy milk", "Water the beans"])?;
    h.locate(row("Buy milk").get_by_role(role::Button).name("Delete"))
        .click()?;
    expect(h.get_by_role(role::Dialog).name("Delete Buy milk?")).to_be_visible()?;
    expect(h.get_by_role(role::Button).name("Delete")).to_have_count(1)?;
    h.get_by_role(role::Button).name("Cancel").click()?;
    expect(h.get_by_role(role::Dialog)).to_have_count(0)?;
    expect(h.get_by_role(role::Button).name("Delete")).to_have_count(2)?;
    Ok(())
}

// --8<-- [start:into-role]
// milestone: Core
#[test]
fn a_text_lookup_narrowed_to_a_checkbox_can_be_checked() -> icedwright::Result {
    let mut h = common::with_titles(&["Buy milk"])?;
    let mut show = h
        .get_by_text("Show completed")
        .into_role::<role::CheckBox>();
    show.uncheck()?;
    show.check()?;
    expect(h.get_by_role(role::CheckBox).name("Show completed")).to_be_checked()?;
    assert!(h.state().show_completed());
    Ok(())
}
// --8<-- [end:into-role]

// --8<-- [start:layout]
// milestone: Core
#[test]
fn the_input_is_right_of_its_label_on_a_desktop_and_below_it_on_a_phone() -> icedwright::Result {
    let mut wide = common::builder(todo::store::MemoryStore::default(), Annotations::On)
        .size(common::width(800.0))
        .build()?;
    let label = get_by_text("New item");
    expect(wide.locate(get_by_role(role::TextBox).right_of(label.clone()))).to_have_count(1)?;
    expect(wide.locate(get_by_role(role::TextBox).below(label.clone()))).to_have_count(0)?;

    let mut narrow = common::builder(todo::store::MemoryStore::default(), Annotations::On)
        .size(common::width(360.0))
        .build()?;
    expect(narrow.locate(get_by_role(role::TextBox).below(label.clone()))).to_have_count(1)?;
    expect(narrow.locate(get_by_role(role::TextBox).right_of(label))).to_have_count(0)?;
    Ok(())
}
// --8<-- [end:layout]

// milestone: Core
#[test]
fn deleting_the_twelfth_item_scrolls_it_into_view_first() -> icedwright::Result {
    let store = todo::store::MemoryStore::with_titles(common::LONG_LIST);
    let mut h = common::builder(store, Annotations::On)
        .size((800.0, 400.0))
        .build()?;
    let twelfth = common::LONG_LIST[11];
    let delete = row(twelfth).get_by_role(role::Button).name("Delete");
    expect(h.locate(&delete)).not().to_be_in_viewport()?;
    let done = h.locate(&delete).click()?;
    assert!(!done.report.scrolls.is_empty(), "{:?}", done.report);
    h.get_by_role(role::Button).name("Cancel").click()?;
    expect(h.locate(&delete)).to_be_in_viewport()?;
    h.locate(&delete).click()?;
    h.get_by_role(role::Dialog)
        .get_by_role(role::Button)
        .name("Delete")
        .click()?;
    expect(h.locate(row(twelfth))).to_have_count(0)?;
    assert_eq!(h.state().items().len(), common::LONG_LIST.len() - 1);
    Ok(())
}
