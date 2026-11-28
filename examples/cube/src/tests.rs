use std::sync::Arc;

use futures::executor::block_on;
use iced::Point;
use iced_cube::overlay::{context_menu, dropdown_menu};

use super::*;
use crate::library::{InMemoryLibrary, MockLibrary};

fn booted(library: impl Library + 'static) -> Cube {
    let (mut cube, task) = Cube::new(Arc::new(library));
    assert!(task.units() > 0, "boot loads the roots");
    let roots = InMemoryLibrary::sample().children(None).unwrap();
    let _ = cube.update(Message::RootsLoaded(Ok(roots)));
    cube
}

fn labels(cube: &Cube) -> Vec<String> {
    cube.outline()
        .lines()
        .into_iter()
        .map(|line| line.label)
        .collect()
}

#[test]
fn boot_shows_the_roots_once_they_arrive() {
    let cube = booted(InMemoryLibrary::sample());
    assert_eq!(labels(&cube), ["Projects", "Notes", "Readme", "Changelog"]);
}

#[test]
fn update_never_calls_the_library_itself() {
    let mut library = MockLibrary::new();
    library.expect_children().times(0);
    library.expect_document().times(0);
    let mut cube = booted(library);
    let task = cube.update(Message::Toggle(1));
    assert!(task.units() > 0, "the first expansion starts a load");
    assert!(cube.outline().is_loading(1));
}

#[test]
fn the_children_future_asks_the_library_for_that_parent() {
    let mut library = MockLibrary::new();
    library
        .expect_children()
        .withf(|parent| *parent == Some(1))
        .times(1)
        .returning(|_| Ok(vec![Entry::document(10, "Roadmap")]));
    let result = block_on(fetch_children(Arc::new(library), 1));
    assert_eq!(result, Ok(vec![Entry::document(10, "Roadmap")]));
}

#[test]
fn the_roots_future_asks_for_no_parent() {
    let mut library = MockLibrary::new();
    library
        .expect_children()
        .withf(Option::is_none)
        .times(1)
        .returning(|_| Err(LibraryError::Unavailable));
    let result = block_on(fetch_roots(Arc::new(library)));
    assert_eq!(result, Err(LibraryError::Unavailable));
}

#[test]
fn the_document_future_passes_errors_through() {
    let mut library = MockLibrary::new();
    library
        .expect_document()
        .times(1)
        .returning(|id| Err(LibraryError::NotFound(id)));
    let result = block_on(fetch_document(Arc::new(library), 7));
    assert_eq!(result, Err(LibraryError::NotFound(7)));
}

#[test]
fn loaded_children_appear_and_a_second_expansion_loads_nothing() {
    let mut cube = booted(InMemoryLibrary::sample());
    let _ = cube.update(Message::Toggle(1));
    let _ = cube.update(Message::ChildrenLoaded(
        1,
        Ok(vec![Entry::document(10, "Roadmap")]),
    ));
    assert_eq!(labels(&cube)[1], "Roadmap");
    let _ = cube.update(Message::Toggle(1));
    let again = cube.update(Message::Toggle(1));
    assert_eq!(again.units(), 0);
}

#[test]
fn a_failed_load_collapses_the_row_and_shows_the_error() {
    let mut cube = booted(InMemoryLibrary::sample());
    let _ = cube.update(Message::Toggle(1));
    let _ = cube.update(Message::ChildrenLoaded(1, Err(LibraryError::Unavailable)));
    assert!(!cube.outline().lines()[0].expanded);
    assert_eq!(cube.error.as_deref(), Some("the library is unavailable"));
}

#[test]
fn press_and_release_on_another_row_reorders() {
    let mut cube = booted(InMemoryLibrary::sample());
    let _ = cube.update(Message::RowPressed(4));
    let _ = cube.update(Message::RowEntered(1));
    assert_eq!(cube.drop_target, Some(1));
    let task = cube.update(Message::RowReleased(1));
    assert_eq!(task.units(), 0);
    assert_eq!(labels(&cube), ["Changelog", "Projects", "Notes", "Readme"]);
    assert_eq!(cube.selected(), None);
}

#[test]
fn press_and_release_on_one_document_selects_and_opens_it() {
    let mut cube = booted(InMemoryLibrary::sample());
    let _ = cube.update(Message::RowPressed(3));
    let task = cube.update(Message::RowReleased(3));
    assert!(task.units() > 0, "the document loads");
    assert_eq!(cube.selected(), Some(3));
    assert_eq!(cube.open_tabs(), [3]);
}

#[test]
fn clicking_a_folder_selects_it_without_a_tab() {
    let mut cube = booted(InMemoryLibrary::sample());
    let _ = cube.update(Message::RowPressed(1));
    let task = cube.update(Message::RowReleased(1));
    assert_eq!(task.units(), 0);
    assert_eq!(cube.selected(), Some(1));
    assert!(cube.open_tabs().is_empty());
}

#[test]
fn hovering_without_a_press_sets_no_drop_target() {
    let mut cube = booted(InMemoryLibrary::sample());
    let _ = cube.update(Message::RowEntered(2));
    assert_eq!(cube.drop_target, None);
}

fn open_menu_on(cube: &mut Cube, id: NodeId) {
    let _ = cube.update(Message::RowMenu(context_menu::Event::Open(
        id,
        Point::new(4.0, 4.0),
    )));
    assert!(cube.row_menu.is_open_on(&id));
}

#[test]
fn archive_from_the_context_menu_asks_first() {
    let mut cube = booted(InMemoryLibrary::sample());
    open_menu_on(&mut cube, 3);
    let _ = cube.update(Message::RowMenu(context_menu::Event::Menu(
        dropdown_menu::Event::Activate(RowAction::Archive),
    )));
    assert_eq!(cube.confirm_archive, Some(3));
    assert!(labels(&cube).contains(&"Readme".to_owned()));
}

#[test]
fn confirming_archives_and_cancelling_keeps_the_row() {
    let mut cube = booted(InMemoryLibrary::sample());
    open_menu_on(&mut cube, 3);
    let _ = cube.update(Message::RowMenu(context_menu::Event::Menu(
        dropdown_menu::Event::Activate(RowAction::Archive),
    )));
    let _ = cube.update(Message::ArchiveCancelled);
    assert_eq!(cube.confirm_archive, None);
    assert!(labels(&cube).contains(&"Readme".to_owned()));

    open_menu_on(&mut cube, 3);
    let _ = cube.update(Message::RowMenu(context_menu::Event::Menu(
        dropdown_menu::Event::Activate(RowAction::Archive),
    )));
    let _ = cube.update(Message::ArchiveConfirmed);
    assert!(!labels(&cube).contains(&"Readme".to_owned()));
    assert_eq!(cube.toasts.len(), 1);
}

#[test]
fn open_from_the_context_menu_opens_a_tab() {
    let mut cube = booted(InMemoryLibrary::sample());
    open_menu_on(&mut cube, 4);
    let _ = cube.update(Message::RowMenu(context_menu::Event::Menu(
        dropdown_menu::Event::Activate(RowAction::Open),
    )));
    assert_eq!(cube.open_tabs(), [4]);
}

#[test]
fn a_loaded_document_is_not_fetched_again() {
    let mut cube = booted(InMemoryLibrary::sample());
    let _ = cube.update(Message::RowReleased(3));
    let _ = cube.update(Message::DocumentLoaded(3, Ok("Body".to_owned())));
    let again = cube.update(Message::RowReleased(3));
    assert_eq!(again.units(), 0);
    assert_eq!(cube.open_tabs(), [3]);
}

#[test]
fn the_status_select_holds_each_option() {
    let mut cube = booted(InMemoryLibrary::sample());
    for status in Status::ALL {
        let _ = cube.update(Message::StatusChosen(status));
        assert_eq!(cube.status(), status);
    }
    assert_eq!(
        Status::ALL.map(|status| status.to_string()),
        ["Draft", "Review", "Published"]
    );
}

#[test]
fn an_empty_title_is_invalid() {
    let mut cube = booted(InMemoryLibrary::sample());
    assert_eq!(cube.title_error(), Some(TITLE_REQUIRED));
    let _ = cube.update(Message::TitleChanged("  ".to_owned()));
    assert_eq!(cube.title_error(), Some(TITLE_REQUIRED));
    let _ = cube.update(Message::TitleChanged("Plan".to_owned()));
    assert_eq!(cube.title_error(), None);
}

#[test]
fn the_palette_switches_sections() {
    let mut cube = booted(InMemoryLibrary::sample());
    let _ = cube.update(Message::Palette(command_palette::Event::Open));
    let _ = cube.update(Message::Palette(command_palette::Event::Command(
        command::Event::Activate(2),
    )));
    assert_eq!(cube.section(), Section::Rows);
}

#[test]
fn the_plain_dialog_opens_and_closes() {
    let mut cube = booted(InMemoryLibrary::sample());
    let _ = cube.update(Message::OpenPlainDialog);
    assert!(cube.plain_dialog);
    let _ = cube.update(Message::ClosePlainDialog);
    assert!(!cube.plain_dialog);
}

#[test]
fn notify_queues_a_toast() {
    let mut cube = booted(InMemoryLibrary::sample());
    let _ = cube.update(Message::Notify);
    assert_eq!(cube.toasts.len(), 1);
}

#[test]
fn the_virtual_list_has_five_hundred_rows() {
    let cube = booted(InMemoryLibrary::sample());
    assert_eq!(cube.rows.len(), ROW_COUNT);
    assert_eq!(cube.rows.get(479).map(String::as_str), Some("Row 480"));
}

#[test]
fn message_variants_are_listed() {
    use icedwright_probe::Messages as _;
    let names: Vec<&str> = Message::variants().iter().map(|v| v.as_str()).collect();
    assert!(names.contains(&"ChildrenLoaded"));
    assert!(names.contains(&"RowMenu"));
}

#[test]
fn test_ids_are_kebab_case() {
    use icedwright_probe::TestId as _;
    assert_eq!(Ids::TreeRow(3).test_id(), "tree-row-3");
    assert_eq!(Ids::StatusSelect.test_id(), "status-select");
}
