//! The harness every `todo` suite starts from, and the stores they seed it with.

#![allow(dead_code, reason = "each suite uses its own subset of these helpers")]

use icedwright::prelude::*;
use icedwright::snapshot::YamlOptions;
use icedwright::{HarnessBuilder, units};
use icedwright_semantics::yaml;
use todo::store::{FileStore, MemoryStore, Store};
use todo::{Annotations, Message, Todo};

/// Titles for a list long enough to need scrolling at the default window size.
pub const LONG_LIST: [&str; 20] = [
    "Buy milk",
    "Water the beans",
    "Sow the leeks",
    "Mend the fence",
    "Feed the cat",
    "Post the parcel",
    "Call the plumber",
    "Book the dentist",
    "Return the library books",
    "Clean the gutters",
    "Wash the car",
    "Paint the shed",
    "Sharpen the mower",
    "Order the logs",
    "Pay the window cleaner",
    "Prune the roses",
    "Fix the bike",
    "Sort the recycling",
    "Plant the garlic",
    "Bake the bread",
];

/// A builder for the app over `store`, for tests that set a size or task rules first.
pub fn builder(
    store: impl Store + 'static,
    annotations: Annotations,
) -> HarnessBuilder<impl TestProgram<State = Todo, Message = Message>> {
    Harness::builder(todo::program(Box::new(store), annotations))
}

/// The app over an empty store, plain or annotated, with its first load answered.
pub fn harness(
    annotations: Annotations,
) -> icedwright::Result<Harness<impl TestProgram<State = Todo, Message = Message>>> {
    builder(MemoryStore::default(), annotations).build()
}

/// The annotated app over a store already holding `titles`.
pub fn with_titles(
    titles: &[&'static str],
) -> icedwright::Result<Harness<impl TestProgram<State = Todo, Message = Message>>> {
    builder(
        MemoryStore::with_titles(titles.iter().copied()),
        Annotations::On,
    )
    .build()
}

/// The annotated app writing to `todos.json` in `dir`.
pub fn on_disk(
    dir: &std::path::Path,
) -> icedwright::Result<Harness<impl TestProgram<State = Todo, Message = Message>>> {
    builder(FileStore::new(dir), Annotations::On).build()
}

/// A window of `width` by 640 logical pixels.
pub fn width(width: f32) -> Logical<units::Size> {
    Logical(units::Size::new(width, 640.0))
}

/// The YAML of every window, without bounds or ids, the form the snapshots hold.
pub fn window_yaml<P: TestProgram>(h: &mut Harness<P>) -> icedwright::Result<String> {
    let tree = h.tree()?;
    Ok(tree
        .roots()
        .iter()
        .map(|root| yaml::write(&tree, *root, &YamlOptions::default()))
        .collect())
}

/// Types `title` into the annotated build's new item field and presses Enter.
pub fn add<P: TestProgram>(h: &mut Harness<P>, title: &str) -> icedwright::Result {
    let mut field = h
        .get_by_test_id(todo::Ids::NewItem)
        .into_role::<role::TextBox>();
    field.fill(title)?;
    field.press(chord!(Enter))?;
    Ok(())
}
