//! The harness every `cube` suite starts from, on the sample library.

#![allow(dead_code, reason = "each suite uses its own subset of these helpers")]

use cube::library::InMemoryLibrary;
use cube::{Cube, Message};
use icedwright::HarnessBuilder;
use icedwright::prelude::*;
use icedwright::snapshot::YamlOptions;

/// A builder for the app on the sample library, for tests that add task rules first.
pub fn builder() -> HarnessBuilder<impl TestProgram<State = Cube, Message = Message>> {
    Harness::builder(cube::program(Box::new(InMemoryLibrary::sample())))
}

/// The app on the sample library, with its roots loaded.
pub fn harness() -> icedwright::Result<Harness<impl TestProgram<State = Cube, Message = Message>>> {
    builder().build()
}

/// A section in the sidebar. iced-cube's sidebar draws its items inside one widget, so until
/// its `icedwright` feature ships they are found by their text.
pub fn section(name: &str) -> Locator {
    get_by_role(role::Navigation)
        .name("Sections")
        .get_by_text(name)
}

/// A row of the library tree.
pub fn tree_item(name: &str) -> Locator<role::TreeItem> {
    get_by_role(role::Tree)
        .name("Library")
        .get_by_role(role::TreeItem)
        .name(name)
}

/// Opens a page from the sidebar.
pub fn show<P: TestProgram>(h: &mut Harness<P>, name: &str) -> icedwright::Result {
    h.locate(section(name)).click()?;
    Ok(())
}

/// A subtree's YAML without bounds or ids, the form the snapshots hold.
pub fn yaml<P: TestProgram, R: icedwright::RoleKind>(
    mut handle: Handle<'_, P, R>,
) -> icedwright::Result<String> {
    handle.semantic_yaml(&YamlOptions::default())
}
