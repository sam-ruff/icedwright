//! Saving and loading through the store: named tasks held and answered by the test, the
//! "Saved" toast on virtual time, and retrying assertions over the list.

mod common;

use icedwright::prelude::*;
use todo::store::{FileStore, LoadTodos, MemoryStore, SaveTodos, Store, StoreError};
use todo::{Annotations, Ids, TOAST_FOR};

fn toast() -> Locator<role::Status> {
    get_by_role(role::Status).name("Saved")
}

// milestone: Core
#[test]
fn a_held_save_shows_the_toast_only_once_it_is_resolved() -> icedwright::Result {
    let mut h = common::builder(MemoryStore::default(), Annotations::On)
        .tasks(|rules| {
            rules.hold::<SaveTodos>();
        })
        .build()?;
    common::add(&mut h, "Buy milk")?;
    h.expect_tasks().to_have_held::<SaveTodos>()?;
    expect(h.locate(toast())).to_have_count(0)?;

    h.tasks().resolve::<SaveTodos>(Ok(()))?;
    expect(h.locate(toast())).to_be_visible()?;
    let shown = h.now();
    h.advance(VirtualDuration::from(TOAST_FOR) - VirtualDuration::from_millis(10))?;
    expect(h.locate(toast()))
        .timeout(VirtualDuration::ZERO)
        .to_be_visible()?;
    h.advance(VirtualDuration::from_millis(10))?;
    expect(h.locate(toast()))
        .timeout(VirtualDuration::ZERO)
        .to_have_count(0)?;
    assert_eq!(h.now() - shown, VirtualDuration::from(TOAST_FOR));
    h.finish()
}

// milestone: Core
#[test]
fn a_failed_save_shows_the_error_and_no_toast() -> icedwright::Result {
    let mut h = common::builder(MemoryStore::default(), Annotations::On)
        .tasks(|rules| {
            rules.hold::<SaveTodos>();
        })
        .build()?;
    common::add(&mut h, "Buy milk")?;
    h.tasks()
        .fail::<SaveTodos>(StoreError::Io("disk full".to_owned()))?;
    expect(h.get_by_text("could not reach the store: disk full")).to_be_visible()?;
    expect(h.locate(toast())).to_have_count(0)?;
    h.finish()
}

// milestone: Core
#[test]
fn the_toast_comes_and_goes_without_the_test_moving_the_clock() -> icedwright::Result {
    let mut h = common::harness(Annotations::On)?;
    common::add(&mut h, "Buy milk")?;
    let start = h.now();
    expect(h.locate(toast())).to_be_visible()?;
    expect(h.locate(toast())).to_be_hidden()?;
    assert_eq!(h.now() - start, VirtualDuration::from(TOAST_FOR));
    Ok(())
}

// milestone: Core
#[test]
fn three_added_items_are_listed_in_order() -> icedwright::Result {
    let mut h = common::harness(Annotations::On)?;
    for title in ["Buy milk", "Water the beans", "Sow the leeks"] {
        common::add(&mut h, title)?;
    }
    expect(
        h.locate(
            get_by_test_id(Ids::TodoList)
                .get_by_role(role::ListItem)
                .get_by_role(role::CheckBox),
        ),
    )
    .to_have_texts(["Buy milk", "Water the beans", "Sow the leeks"])?;
    Ok(())
}

// milestone: Core
#[test]
fn a_deleted_item_stays_gone() -> icedwright::Result {
    let mut h = common::with_titles(&["Buy milk", "Water the beans"])?;
    h.get_by_role(role::ListItem)
        .name("Buy milk")
        .get_by_role(role::Button)
        .name("Delete")
        .click()?;
    h.get_by_role(role::Dialog)
        .get_by_role(role::Button)
        .name("Delete")
        .click()?;
    expect(h.get_by_role(role::ListItem).name("Buy milk"))
        .during(VirtualDuration::from_secs(5))
        .to_be_hidden()?;
    Ok(())
}

// milestone: Core
#[test]
fn reload_is_busy_while_its_load_is_held() -> icedwright::Result {
    let mut h = common::with_titles(&["Buy milk"])?;
    h.tasks().rules().hold::<LoadTodos>();
    h.get_by_role(role::Button).name("Reload").click()?;
    h.expect_tasks().to_have_held::<LoadTodos>()?;
    expect(h.locate(sel!(r#"role=button[name="Reload"][busy]"#))).to_have_count(1)?;
    h.tasks().release::<LoadTodos>()?;
    expect(h.locate(sel!(r#"role=button[name="Reload"][busy=false]"#))).to_have_count(1)?;
    h.expect_tasks().to_be_idle()?;
    h.finish()
}

// milestone: Core
#[test]
fn a_save_reaches_the_file_in_a_temporary_directory() -> icedwright::Result {
    let dir = tempfile::tempdir()?;
    let mut h = common::on_disk(dir.path())?;
    common::add(&mut h, "Buy milk")?;
    h.get_by_role(role::CheckBox).name("Buy milk").check()?;
    let stored = FileStore::new(dir.path()).load().unwrap_or_default();
    assert_eq!(stored.len(), 1);
    assert_eq!(stored[0].title, "Buy milk");
    assert!(stored[0].done);
    Ok(())
}
