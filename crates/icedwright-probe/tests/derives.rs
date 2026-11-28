//! `#[derive(TestId)]` and `#[derive(Messages)]` through the probe's re-exports.

use icedwright_probe::{Messages, TestId, VariantPath};

#[derive(Debug, Clone, Copy, PartialEq, Eq, TestId)]
enum Ids {
    TodoList,
    NewItem,
    #[test_id("search")]
    SearchBox,
    #[test_id("delete-{0}")]
    Delete(u32),
    #[test_id("cell-{row}.{col:02}")]
    Cell {
        row: u16,
        col: u16,
    },
}

#[test]
fn test_ids_kebab_case_and_format() {
    assert_eq!(Ids::TodoList.test_id(), "todo-list");
    assert_eq!(Ids::NewItem.test_id(), "new-item");
    assert_eq!(Ids::SearchBox.test_id(), "search");
    assert_eq!(Ids::Delete(3).test_id(), "delete-3");
    assert_eq!(Ids::Cell { row: 1, col: 4 }.test_id(), "cell-1.04");
    assert_eq!(Ids::Delete(3).rust_path(), "Ids::Delete");
    assert_eq!(Ids::Cell { row: 0, col: 0 }.rust_path(), "Ids::Cell");
    assert_eq!(Ids::Delete(3).qualified_path(), "derives::Ids::Delete");
    assert_eq!(Ids::NewItem.qualified_path(), "derives::Ids::NewItem");
    assert!(matches!(
        Ids::TodoList.test_id(),
        std::borrow::Cow::Borrowed(_)
    ));
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, TestId)]
enum Generic<T: Copy + std::fmt::Debug + std::fmt::Display + 'static> {
    #[test_id("row-{0}")]
    Row(T),
    Header,
}

#[test]
fn test_ids_on_generic_enums() {
    assert_eq!(Generic::Row(7_u8).test_id(), "row-7");
    assert_eq!(Generic::<u8>::Header.test_id(), "header");
}

mod shim {
    pub use icedwright_probe::*;
}

#[derive(Debug, Clone, Copy, TestId, Messages)]
#[icedwright_probe(crate = crate::shim)]
enum ThroughShim {
    Save,
}

#[test]
fn the_crate_attribute_reaches_the_probe_through_a_re_export() {
    assert_eq!(ThroughShim::Save.test_id(), "save");
    assert_eq!(ThroughShim::Save.variant(), VariantPath::new("Save"));
}

mod editor {
    #[derive(Debug, Clone, icedwright_probe::Messages)]
    pub enum Message {
        Insert(char),
        Undo,
        Bold { on: bool },
    }
}

#[derive(Debug, Clone, Messages)]
enum Message {
    TitleChanged(String),
    Save,
    #[messages(nested)]
    Editor(editor::Message),
    #[messages(nested)]
    Sidebar {
        inner: editor::Message,
    },
    Saved,
}

fn names<M: Messages>() -> Vec<&'static str> {
    M::variants().iter().map(VariantPath::as_str).collect()
}

#[test]
fn flat_enums_list_their_variants_in_order() {
    assert_eq!(names::<editor::Message>(), ["Insert", "Undo", "Bold"]);
    let bold = editor::Message::Bold { on: true };
    assert_eq!(bold.variant().as_str(), "Bold");
    assert_eq!(bold.variant_index(), 2);
}

#[test]
fn nested_enums_list_their_inner_variants_under_the_outer_one() {
    assert_eq!(
        names::<Message>(),
        [
            "TitleChanged",
            "Save",
            "Editor::Insert",
            "Editor::Undo",
            "Editor::Bold",
            "Sidebar::Insert",
            "Sidebar::Undo",
            "Sidebar::Bold",
            "Saved",
        ]
    );
    let values = [
        Message::TitleChanged(String::new()),
        Message::Save,
        Message::Editor(editor::Message::Undo),
        Message::Sidebar {
            inner: editor::Message::Bold { on: false },
        },
        Message::Saved,
    ];
    for value in &values {
        assert_eq!(Message::variants()[value.variant_index()], value.variant());
    }
    assert_eq!(values[2].variant().as_str(), "Editor::Undo");
    assert_eq!(values[3].variant_index(), 7);
    assert_eq!(values[4].variant_index(), 8);
}

#[derive(Debug, Clone, Messages)]
enum Wrapper<M: Messages + 'static> {
    Start,
    #[messages(nested)]
    Inner(M),
}

#[derive(Debug, Clone, Messages)]
enum Plain<T> {
    Value(T),
    Empty,
}

#[test]
fn generic_enums_get_one_table_per_type() {
    assert_eq!(
        names::<Wrapper<editor::Message>>(),
        ["Start", "Inner::Insert", "Inner::Undo", "Inner::Bold"]
    );
    assert_eq!(
        names::<Wrapper<Wrapper<editor::Message>>>(),
        [
            "Start",
            "Inner::Start",
            "Inner::Inner::Insert",
            "Inner::Inner::Undo",
            "Inner::Inner::Bold"
        ]
    );
    let value: Wrapper<editor::Message> = Wrapper::Inner(editor::Message::Bold { on: true });
    assert_eq!(value.variant().as_str(), "Inner::Bold");
    assert_eq!(value.variant_index(), 3);
    assert!(std::ptr::eq(
        Wrapper::<editor::Message>::variants(),
        Wrapper::<editor::Message>::variants()
    ));

    assert_eq!(names::<Plain<u8>>(), ["Value", "Empty"]);
    assert_eq!(Plain::Value(1_u8).variant_index(), 0);
}

#[test]
fn every_variant_maps_to_its_own_index() {
    let editor = [
        editor::Message::Insert('a'),
        editor::Message::Undo,
        editor::Message::Bold { on: true },
    ];
    for (index, value) in editor.iter().enumerate() {
        assert_eq!(value.variant_index(), index);
        if let editor::Message::Insert(c) = value {
            assert_eq!(*c, 'a');
        }
    }
    if let Message::TitleChanged(title) = Message::TitleChanged("t".to_owned()) {
        assert_eq!(title, "t");
    }
    if let editor::Message::Bold { on } = &editor[2] {
        assert!(on);
    }
    let start: Wrapper<editor::Message> = Wrapper::Start;
    assert_eq!(start.variant_index(), 0);
    assert_eq!(Plain::<u8>::Empty.variant_index(), 1);
    if let Plain::Value(v) = Plain::Value(5_u8) {
        assert_eq!(v, 5);
    }
}

#[derive(Debug, Clone, Messages)]
enum Never {}

#[test]
fn an_empty_enum_has_no_variants() {
    assert!(Never::variants().is_empty());
}
