# Semantic tree

icedwright's locators, actions, audits, snapshots and inspector all read one data structure, the semantic tree, built from a single `widget::Operation` run over a live `iced_runtime::UserInterface`. iced 0.14 has no accessibility tree of its own, and what its widgets report through `Operation` is thin: a button reports itself as a plain container (`iced_widget-0.14.2/src/button.rs:264`), a checkbox reports only its label text with no checked state (`checkbox.rs:464`), and a slider, toggler, radio, pick list or combo box reports nothing at all. So the tree merges three sources, in this order of precedence: explicit annotations from `icedwright-probe`, annotations iced-cube components emit when built with their `icedwright` feature, and inference from the built-in operation calls. A fourth source, AccessKit, slots in later without changing the tree's shape.

The work is split across four crates so that a running binary and the test harness build trees with the same code (`review.md`, "Round two", "Shared types").

- `icedwright-types`, on the probe's 0.1 version line, depends on nothing but two optional features: `serde`, and `iced`, which adds `iced_core` 0.14 and holds every conversion between iced and icedwright types, both ways, as ordinary `From` impls (local types, so the orphan rule allows them). The probe enables `iced`; since the featureless probe already depends on `iced_core`, its dependency set does not change. This file owns its role parts: the runtime `Role` enum, one marker type per role, `AnyRole`, `RoleKind`, `RoleType`, the sealed capability traits and `Capabilities`. It also holds the geometry types (`Rect`, `Point`, `Vector`, `Size`) and the units (`Logical`, `Physical`, `ScaleFactor`), whose design is `harness.md`'s.
- `icedwright-protocol` holds the types a live app sends out: `RawTree` and its nodes, `RawWindowInfo` and `WidgetId`, built on `icedwright-types` geometry and serde.
- `icedwright-probe` holds the annotation builder, `TestId`, and the `RawRecorder` operation, which records calls into a protocol `RawTree`. Its run-time dependencies are `iced_core` and `icedwright-types`, plus the `icedwright-probe-macros` proc-macro crate, which runs only at compile time; under `semantics` it adds `icedwright-protocol`. The probe dependency check in CI allows exactly these (`testing.md`).
- `icedwright-semantics` holds `infer(&icedwright_protocol::RawTree) -> SemanticTree` and everything after it, and depends on the probe, the protocol and the types, never the other way round.

The remote endpoint ships a `RawTree` as a typed value and the client infers (`remote.md`).

## The node

A tree is an arena of nodes. It is plain data: `Clone`, `Send`, and serialisable with serde, with no references back into widget state, so traces, `yaml::read` and the remote protocol can keep, ship and rebuild it. So every field uses `icedwright-types` geometry and owned strings (`Cow<'static, str>` where a literal is common, such as `Kind`), never `iced_core` types, which have no serde impls in 0.14 that this crate could add. The conversion from `iced_core::Rectangle`, `Vector` and `Pixels` happens once, in `RawRecorder`, through the `From` impls behind `icedwright-types`' `iced` feature. All geometry in a tree is in logical pixels, always, so tree fields use bare `Rect`, `Point`, `Vector` and `f32` rather than `Logical<..>`: the newtype marks APIs where a caller could hand over either unit, and nothing outside `RawRecorder` writes a tree. Code that takes geometry from a tree into such an API wraps it there.

```rust
use icedwright_types::{Rect, Point, Vector, Logical, Role};
use icedwright_protocol::{WidgetId, WindowId};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SemanticTree {
    nodes: Vec<Node>,
    roots: Vec<NodeId>,          // one Role::Window node per window
    warnings: Vec<TreeWarning>,  // unresolved keys, relation cycles, merge conflicts
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NodeId(u32);          // index into this snapshot only; never compare across snapshots

pub type SemanticNode = Node;    // the name beyond.md uses

pub struct Node {
    pub id: NodeId,
    pub role: Role,
    pub name: Option<String>,
    pub name_source: NameSource,
    pub description: Option<String>,
    pub value: Option<Value>,
    pub placeholder: Option<String>,
    pub tooltip: Option<String>,
    pub states: States,
    pub relations: Relations,
    pub set: SetInfo,                        // level, position in set, set size
    pub test_id: Option<String>,             // beyond.md's probe_id
    pub widget_id: Option<WidgetId>,
    pub kind: Kind,                          // what reported it, for of_type and the inspector
    pub sources: SourceSet,                  // which sources contributed fields
    pub props: BTreeMap<String, String>,     // component extras, such as a tab's "unsaved"
    pub text_size: Option<f32>,              // logical px, from annotations and iced-cube only
    pub text_geometry: Option<TextGeometry>,
    pub cursor_seen: Option<CursorSeen>,     // annotated nodes, this frame only
    pub bounds: Rect,                        // window coordinates, scroll translation applied
    pub visible_bounds: Option<Rect>,
    pub scroll: Option<Scroll>,              // this node's own scroll state, if it scrolls
    pub scroll_ancestors: Vec<ScrollAncestor>, // innermost last
    pub focusable_ordinal: Option<u32>,
    pub layer: Layer,
    pub window: WindowId,
    pub order: u32,                          // operation order, which is paint order within a layer
    pub parent: Option<NodeId>,
    pub children: Vec<NodeId>,
    pub raw: Vec<u32>,                       // index path in the RawTree it came from
    pub ignored: bool,                       // unnamed generic, transparent to queries and YAML
    pub path: NodePath,
}

pub enum Value {
    Text(String),
    Number { now: f64, min: Option<f64>, max: Option<f64>, step: Option<f64> },
}

/// `None` means no source could say. Derived states are always known.
pub struct States {
    pub disabled: Option<bool>,
    pub readonly: Option<bool>,
    pub checked: Option<Checked>,   // True, False, Mixed
    pub pressed: Option<bool>,
    pub expanded: Option<bool>,
    pub selected: Option<bool>,
    pub focused: Option<bool>,
    pub current: Option<bool>,
    pub busy: Option<bool>,
    pub required: Option<bool>,
    pub invalid: Option<bool>,
    pub multiline: Option<bool>,
    pub multiselectable: Option<bool>,
    pub modal: bool,
    pub focusable: bool,
    pub hidden: bool,               // derived: explicit, zero-sized, or under a hidden ancestor
    pub offscreen: bool,            // derived: has size but clipped out by a scrollable or the window
    pub inert: bool,                // derived: outside the topmost modal
    sources: StateSources,
}

impl States {
    /// Provenance of a known state. `None` when the state itself is `None`.
    pub fn source(&self, state: StateName) -> Option<StateSource>;  // Annotation, Component, Inferred, Derived
}

pub struct Relations {
    pub labelled_by: Vec<NodeId>,
    pub described_by: Vec<NodeId>,
    pub controls: Vec<NodeId>,
    pub owns: Vec<NodeId>,          // logical children that live elsewhere, such as an overlay panel
    pub owner: Option<NodeId>,      // the inverse of owns
}

pub struct Scroll { pub content_bounds: Rect, pub translation: Vector }
pub struct ScrollAncestor { pub ordinal: u32, pub bounds: Rect, pub content_bounds: Rect, pub translation: Vector }

pub struct TextGeometry { pub carets: Vec<(usize, Point)> }   // byte offset to caret top, sorted
impl TextGeometry { pub fn caret(&self, byte: usize) -> Option<Point>; }

pub enum CursorSeen { Available, Levitating, Unavailable }
pub enum Layer { Base, Overlay(u16) }   // nesting depth from overlay::Nested
// WidgetId is icedwright_protocol's: enum WidgetId { Custom(String), Unique(usize) }
pub enum NameSource { None, Annotation, LabelledBy, LabelFor, Content, Tooltip, Placeholder, Text }

pub enum Kind {
    Inferred(OperationKind),            // Container, Scrollable, Focusable, TextInput, Text, Custom
    Annotated(Cow<'static, str>),       // "app" unless the annotation names a kind
    Component(Cow<'static, str>),       // "iced_cube::tree" and so on
}
// Every type in this block derives Clone, Debug, PartialEq, Serialize and Deserialize.
```

`bounds` and `visible_bounds` follow the arithmetic `iced_selector` 0.14 already uses (`iced_selector-0.14.0/src/find.rs:139` to `215`): bounds are offset by the accumulated scroll translation, and visible bounds are the intersection with the viewport each enclosing scrollable narrows. A node whose `visible_bounds` is `None` but whose bounds have area is `offscreen`, which actions treat as "scroll it into view first" and locators still match.

`scroll_ancestors[i].ordinal` and `focusable_ordinal` count `scrollable` and `focusable` callbacks in traversal order across the whole interface, base layer then overlays. They are how actions reach a scrollable or focusable that has no `widget::Id`: their own operation counts the same callbacks and acts on the matching ordinal (`actions.md`). They are valid only until the interface is rebuilt.

`text_size`, `text_geometry` and `cursor_seen` cannot be inferred: no built-in `operate` reports a text size, a caret position or the cursor a widget was handed. Annotations and iced-cube supply them (below), and `None` elsewhere tells the consumer to fall back, as `actions.md` and the audits in `beyond.md` do.

`WidgetId` is recorded because `iced_core::widget::Id` is opaque: it has `PartialEq` and `Debug` but no accessor for its string (`iced_core-0.14.0/src/widget/id.rs:8`). `RawRecorder` parses the `Debug` form, which is `Id(Custom("name"))` or `Id(Unique(3))`, where the unique counter is a `usize` (`id.rs:40`). That parse is the interim behaviour for `upstream.md`'s `widget-id-as-str` item, and a unit test pins it.

`States` has one encoding of knownness: `None`. `States::source` is provenance only, and `Node::sources` covers non-state fields such as the `VisibleText` marking on a value.

Relations are stored as `NodeId`s after resolution. Annotations name their targets with a `Key`, and `infer` resolves keys at the end; a key that names no node becomes a `TreeWarning::UnresolvedKey` and the relation is dropped. Audits (`beyond.md`) report these warnings.

### Stable paths

A `NodePath` names a node so that a human, a trace or a remote client can find it again in the next frame or the next run. It is a sequence of segments from the window root, skipping ignored generics so that wrapping a widget in another `column!` does not change it:

```
window "Todo" / dialog "Delete Buy milk?" / button "Delete"
window "Cube" / navigation "Sidebar" / list / link "Archive"
window "Cube" / tree "Projects" / treeitem "Roadmap" / treeitem "Q3"
window "Todo" / #todo-list / listitem "Buy milk" / button "Delete"
window "Todo" / list / listitem[2]
```

A segment is `role "name"`, with `[n]` appended when earlier siblings share the same role and name. A test id replaces the segment with `#id`. Owned subtrees print under their owner. `NodePath` implements `Display`, `FromStr`, `Eq`, `Hash` and serde, and `SemanticTree::find_path(&NodePath) -> Option<NodeId>` looks one up in another snapshot. The `Display` form is stable: changing it is a breaking change, because traces, the remote protocol and coverage files store paths. A path follows content, so renaming a button changes its path; locators (`locators.md`) are the durable way to name a node, and paths are what they resolve to.

## Roles

The vocabulary follows ARIA role names in the selector syntax and maps onto AccessKit's `Role` enum, so an AccessKit source can convert with a table. This is the single role and capability table: every role type in `icedwright_types::role`, its `Role` variant, its names, and the capability traits it implements. `actions.md`, `assertions.md`, `remote.md` and `beyond.md` use exactly this table. The AccessKit column needs checking against whichever AccessKit release the AccessKit milestone pins; the ARIA column is fixed.

| Role type (`role::…`) and `Role` variant | Selector name | ARIA | AccessKit | Capabilities | Click target |
|---|---|---|---|---|---|
| `Window` | `window` | (none) | `Window` | | |
| `Generic` | `generic` | `generic` | `GenericContainer` | | |
| `Group` | `group` | `group` | `Group` | | |
| `Region` | `region` | `region` | `Region` | | |
| `Navigation` | `navigation` | `navigation` | `Navigation` | | |
| `Toolbar` | `toolbar` | `toolbar` | `Toolbar` | | |
| `Text` | `text` | (static text) | `Label` | | |
| `Paragraph` | `paragraph` | `paragraph` | `Paragraph` | | |
| `Heading` | `heading` | `heading` | `Heading` | `Leveled` | |
| `Image` | `img` | `img` | `Image` | | |
| `Link` | `link` | `link` | `Link` | | yes |
| `Button` | `button` | `button` | `Button` | `Expandable` | yes |
| `ToggleButton` | `togglebutton` | `button` with `aria-pressed` | `ToggleButton` | `Pressable` | yes |
| `CheckBox` | `checkbox` | `checkbox` | `CheckBox` | `Checkable` | |
| `RadioButton` | `radio` | `radio` | `RadioButton` | `Checkable` | |
| `RadioGroup` | `radiogroup` | `radiogroup` | `RadioGroup` | `Selectable` | |
| `Switch` | `switch` | `switch` | `Switch` | `Checkable` | |
| `TextBox` | `textbox` | `textbox` | `TextInput`, or `MultilineTextInput` when `multiline` | `Editable`, `HasValue` | |
| `SearchBox` | `searchbox` | `searchbox` | `SearchInput` | `Editable`, `HasValue` | |
| `PasswordInput` | `password` | (none) | `PasswordInput` | `Editable`, `HasValue` | |
| `ComboBox` | `combobox` | `combobox` | `ComboBox` | `Editable`, `Selectable`, `Expandable`, `HasValue` | |
| `ListBox` | `listbox` | `listbox` | `ListBox` | `Selectable` | |
| `ListOption` | `option` | `option` | `ListBoxOption` | `SelectableItem` | yes |
| `Slider` | `slider` | `slider` | `Slider` | `RangeValue`, `HasValue` | |
| `SpinButton` | `spinbutton` | `spinbutton` | `SpinButton` | `Editable`, `RangeValue`, `HasValue` | |
| `ProgressIndicator` | `progressbar` | `progressbar` | `ProgressIndicator` | `HasValue` | |
| `ScrollView` | `scrollview` | (none) | `ScrollView` | | |
| `Splitter` | `separator` | `separator` (focusable) | `Splitter` | `RangeValue`, `HasValue` | |
| `Separator` | `separator-static` | `separator` | `GenericContainer` (no exact match) | | |
| `Scrim` | `scrim` | (none) | `GenericContainer` | | |
| `List` | `list` | `list` | `List` | | |
| `ListItem` | `listitem` | `listitem` | `ListItem` | `SelectableItem`, `Leveled` | yes |
| `Tree` | `tree` | `tree` | `Tree` | | |
| `TreeItem` | `treeitem` | `treeitem` | `TreeItem` | `Checkable`, `Expandable`, `SelectableItem`, `Leveled` | yes |
| `Table` | `table` | `table` | `Table` | | |
| `Grid` | `grid` | `grid` | `Grid` | | |
| `Row` | `row` | `row` | `Row` | `Expandable`, `SelectableItem`, `Leveled` | yes |
| `Cell` | `cell` | `cell` / `gridcell` | `Cell` | `SelectableItem` | yes |
| `ColumnHeader` | `columnheader` | `columnheader` | `ColumnHeader` | | yes |
| `RowHeader` | `rowheader` | `rowheader` | `RowHeader` | | |
| `TabList` | `tablist` | `tablist` | `TabList` | `Selectable` | |
| `Tab` | `tab` | `tab` | `Tab` | `SelectableItem` | yes |
| `TabPanel` | `tabpanel` | `tabpanel` | `TabPanel` | | |
| `Menu` | `menu` | `menu` | `Menu` | | |
| `MenuBar` | `menubar` | `menubar` | `MenuBar` | | |
| `MenuItem` | `menuitem` | `menuitem` | `MenuItem` | `Expandable` | yes |
| `MenuItemCheckBox` | `menuitemcheckbox` | `menuitemcheckbox` | `MenuItemCheckBox` | `Checkable` | |
| `MenuItemRadio` | `menuitemradio` | `menuitemradio` | `MenuItemRadio` | `Checkable` | |
| `Dialog` | `dialog` | `dialog` | `Dialog` | | |
| `AlertDialog` | `alertdialog` | `alertdialog` | `AlertDialog` | | |
| `Tooltip` | `tooltip` | `tooltip` | `Tooltip` | | |
| `Status` | `status` | `status` | `Status` | | |
| `Alert` | `alert` | `alert` | `Alert` | | |
| `Document` | `document` | `document` | `Document` | | |
| `Canvas` | `canvas` | (none) | `Canvas` | | |
| `Unknown` | `unknown` | (none) | `Unknown` | | |

`role::ListOption` is the one role type whose name differs from ARIA's: `Option` would shadow `std::option::Option` inside the `role` module and in any crate that glob-imports it. The enum variant is `Role::ListOption` too, so the two always match.

A role is interactive, for audits (`beyond.md`), when it has any capability or a "yes" in the click-target column. Every role can be clicked, hovered and focused, and the visibility and text matchers work on every role, including `AnyRole`; only the methods listed under each capability below are gated.

A multi-line editor is `TextBox` with `multiline: Some(true)`, as in ARIA, so `get_by_role(role::TextBox).name("Body")` finds a `text_editor` and a `text_input` alike. `Scrim` is the layer that blocks the pointer under a dialog or drawer; actions treat it as claiming the pointer (`actions.md`). `Role` is `#[non_exhaustive]`, implements `FromStr` (accepting the AccessKit names as aliases) and `Display` with the selector name, round-tripping exactly, and has `Role::ALL` for the inspector and the fuzzy matcher. Adding a role is a minor release of the probe line.

### Role types and capabilities

The runtime `Role` enum is what trees, YAML, selector strings and the wire carry. Code written by people uses role types instead: one zero-sized type per variant in `icedwright_types::role`, re-exported by the probe, the locator crate and `icedwright::prelude`, so that what a role can do is part of its type and a wrong call does not compile. `get_by_role(role::CheckBox)` gives a `Locator<role::CheckBox>` and, bound to the harness, a `Handle<'h, P, role::CheckBox>` on which `check()` compiles; on `Handle<'h, P, role::Button>` it does not (`locators.md`, `actions.md`).

```rust
// icedwright-types
pub mod role {
    use crate::Role;

    /// The one marker trait every role type and `AnyRole` implement. Sealed.
    /// Handle, RemoteHandle and Locator are bounded by this and nothing else.
    pub trait RoleKind: sealed::Sealed + Copy + Default + ::core::fmt::Debug + Send + Sync + 'static {
        /// The runtime role, or `None` for `AnyRole`.
        const ROLE: ::core::option::Option<Role>;
    }

    /// Implemented by concrete roles only, never by `AnyRole`. Sealed through `RoleKind`.
    #[diagnostic::on_unimplemented(
        message = "`{Self}` is not a concrete role",
        note = "use a role type such as `role::Button`"
    )]
    pub trait RoleType: RoleKind {
        const ROLE_VALUE: Role;
    }

    /// Implemented by `AnyRole` only. Gates `into_role` and `Semantic::role`.
    #[diagnostic::on_unimplemented(
        message = "this already has role `{Self}`",
        note = "call `.any_role()` first if you really mean to change it"
    )]
    pub trait Untyped: RoleKind {}

    /// The role of a node found by text, test id or a run-time selector.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    #[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
    pub struct AnyRole;

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    #[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
    pub struct Button;
    // … one per row of the table above.

    // Capabilities: sealed, each with its own on_unimplemented message.
    #[diagnostic::on_unimplemented(
        message = "`{Self}` cannot be checked",
        label = "this role has no checked state",
        note = "narrow an untyped handle with `.into_role::<role::CheckBox>()`, or use a role that implements `Checkable`"
    )]
    pub trait Checkable: RoleType {}      // check, uncheck, set_checked, to_be_checked; Semantic::checked
    pub trait Editable: HasValue {}       // fill, clear, press_sequentially, to_be_editable; Semantic::placeholder, ::multiline
    pub trait Selectable: RoleType {}     // select_option
    pub trait Expandable: RoleType {}     // expand, collapse, to_be_expanded; Semantic::expanded
    pub trait RangeValue: HasValue {}     // set_value; Semantic::range
    pub trait Pressable: RoleType {}      // to_be_pressed; Semantic::pressed
    pub trait HasValue: RoleType {}       // to_have_value, defined once; Semantic::value
    pub trait SelectableItem: RoleType {} // select, to_be_selected; Semantic::selected
    pub trait Leveled: RoleType {}        // to_have_level; Semantic::level
    // Each of the others carries an on_unimplemented message of the same shape.

    /// The run-time mirror of the traits, for the recorder, the remote client and audits.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    pub struct Capabilities(u16);   // nine capabilities, so a u8 is too small
    impl Capabilities {
        pub const CHECKABLE: Self;  pub const EDITABLE: Self;  pub const SELECTABLE: Self;
        pub const EXPANDABLE: Self; pub const RANGE_VALUE: Self; pub const PRESSABLE: Self;
        pub const HAS_VALUE: Self;  pub const SELECTABLE_ITEM: Self; pub const LEVELED: Self;
        pub const fn contains(self, other: Self) -> bool;
        pub const fn is_empty(self) -> bool;
    }
    impl ::core::ops::BitOr for Capabilities { /* union */ }
}

impl<R: role::RoleType> From<R> for Role { fn from(_: R) -> Role { R::ROLE_VALUE } }
impl TryFrom<Role> for role::Button { type Error = RoleMismatch; /* Ok when the role is Button */ }
// … one TryFrom per role type.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RoleMismatch { pub expected: Role, pub found: Role }   // Display and std::error::Error by hand

impl Role {
    pub const fn capabilities(self) -> role::Capabilities;
    pub const fn is_click_target(self) -> bool;
    pub const fn is_interactive(self) -> bool;    // any capability, or a click target
}
```

The seven capabilities from `review.md`'s round-two ruling are joined by `SelectableItem` and `Leveled`, because `actions.md` gates `select` and `assertions.md` gates `to_be_selected` and `to_have_level` on them. `Editable: HasValue` and `RangeValue: HasValue` make the table's `HasValue` column follow from the other two, plus `ProgressIndicator`, whose value can be read and not set. `HasValue` exists so that `to_have_value` is one matcher defined once (`assertions.md`), taking a value match that accepts text or a number, instead of two methods with one name, which rustc would reject as overlapping for `SpinButton`. There is no `FormControl` capability: `to_be_editable` is gated on `Editable`, and `required`, `invalid` and `readonly` are ungated states, so assertions.md uses `Editable`. `icedwright-types` has no required dependencies, so `Capabilities` is a hand-written bit set, not the `bitflags` crate, and `RoleMismatch` implements `Display` and `std::error::Error` by hand rather than through `thiserror`.

Gated methods are never in a bounded `impl` block. Every type with gated methods (`Semantic`, `Locator`, `Handle`, `RemoteHandle`, the `Scope` trait in `locators.md`) has one `impl` for every `R: RoleKind`, and each gated method carries a method-level `where` clause:

```rust
impl<'h, P: TestProgram, R: RoleKind> Handle<'h, P, R> {
    pub fn check(&mut self) -> icedwright::Result<ActionReport> where R: role::Checkable;
}
```

Misuse is then E0277 on the capability trait, which is the error that shows the `#[diagnostic::on_unimplemented]` message (stable since Rust 1.78). A method in an `impl<R: Checkable>` block would instead fail method lookup with E0599, whose note lists the unmet bound without the message. The cost is that rustdoc and completion list `check` on every handle, with the `where` clause beside it. `into_role` and `Semantic::role` use the same pattern with `where R: role::Untyped`, so calling them on something that already has a role gives the `Untyped` message instead of "no method named `into_role`". The traits are sealed through a private supertrait, so no other crate can make a role checkable and the set stays the one the semantic tree can honour.

The enum, the role types, the capability impls, `Role::capabilities`, `is_click_target`, the selector and AccessKit names and the role table in the docs all come from one `macro_rules!` table in `icedwright-types/src/role.rs`, so they cannot drift. Generated code writes `::core::option::Option` and other absolute paths, so no generated name can shadow a prelude item. Role types are zero-sized, so `semantic(el).role(role::Button)` costs nothing in a release build. Everything that takes a role from code takes a role type; only run-time inputs (selector strings, the wire, YAML) use the enum.

## Annotations: `icedwright-probe`

Apps describe what iced cannot infer by wrapping an element. The wrapper borrows its strings from the view's lifetime, so annotating a row built from app state allocates nothing per frame.

```rust
use icedwright_probe::{TestId, role, semantic, test_id};

// From the todo example.
#[derive(Clone, Copy, Debug, PartialEq, Eq, TestId)]
pub enum Ids {
    TodoList,                 // "todo-list"
    NewItem,                  // "new-item"
    #[test_id("delete-{0}")]
    Delete(ItemId),           // "delete-3", built at run time from the field's Display
}

fn todo_row<'a>(item: &'a Item) -> Element<'a, Message> {
    let delete = button("Delete").on_press(Message::AskDelete(item.id));
    row![
        text(&item.title),
        semantic(delete).role(role::Button).name("Delete").test_id(Ids::Delete(item.id)),
    ]
    .into()
}

// The same thing as a method, for chains. `.placeholder` and `.value` exist because
// role::TextBox is Editable; on role::Button they would not compile.
let field = text_input("What needs doing?", &draft)
    .on_input(Message::DraftChanged)
    .semantic()
    .role(role::TextBox)
    .name("New item")
    .placeholder("What needs doing?")
    .value(&draft)
    .test_id(Ids::NewItem);

// A test id alone.
let list = test_id(Ids::TodoList, column(rows));
```

`Semantic` carries the role type as a parameter, starting at `AnyRole`. `.role(..)` requires `R: Untyped` and moves the builder to that role, so a second `.role(..)` does not compile, and the state setters for capability states require the capability: `.checked(..)` after `.role(role::Button)` is E0277 on `Checkable`, with its message, not a silently ignored state.

```rust
pub fn semantic<'a, Message, Theme, Renderer>(
    content: impl Into<Element<'a, Message, Theme, Renderer>>,
) -> Semantic<'a, Message, Theme, Renderer, AnyRole>;

pub fn test_id<'a, Message, Theme, Renderer>(
    id: impl IntoTestId<'a>,
    content: impl Into<Element<'a, Message, Theme, Renderer>>,
) -> Semantic<'a, Message, Theme, Renderer, AnyRole>;

pub trait SemanticExt<'a, Message, Theme, Renderer>: Into<Element<'a, Message, Theme, Renderer>> {
    fn semantic(self) -> Semantic<'a, Message, Theme, Renderer, AnyRole>;
}

#[must_use = "a Semantic does nothing until it is converted into an Element"]
pub struct Semantic<'a, Message, Theme, Renderer, R: RoleKind = AnyRole> { /* … */ }

// One impl for every role, including AnyRole; gated methods carry a method-level where clause.
impl<'a, M, T, Rd, R: RoleKind> Semantic<'a, M, T, Rd, R> {
    pub fn role<R2: RoleType>(self, role: R2) -> Semantic<'a, M, T, Rd, R2> where R: Untyped;

    pub fn name(self, name: impl text::IntoFragment<'a>) -> Self;
    pub fn description(self, text: impl text::IntoFragment<'a>) -> Self;
    pub fn tooltip(self, text: impl text::IntoFragment<'a>) -> Self;
    pub fn test_id(self, id: impl IntoTestId<'a>) -> Self;
    pub fn kind(self, kind: &'static str) -> Self;
    pub fn prop(self, key: &'static str, value: impl text::IntoFragment<'a>) -> Self;
    pub fn text_size(self, size: impl Into<iced_core::Pixels>) -> Self;
    pub fn click_clock(self, clock: ClickClock) -> Self;   // prop click-clock (actions.md)
    pub fn caret_clock(self, clock: CaretClock) -> Self;   // prop caret-clock (snapshots.md)
    pub fn disabled(self, on: bool) -> Self;
    pub fn current(self, on: bool) -> Self;
    pub fn busy(self, on: bool) -> Self;
    pub fn hidden(self, on: bool) -> Self;
    pub fn position(self, index: u32, of: u32) -> Self;
    pub fn key(self, key: impl Into<Key>) -> Self;
    pub fn labelled_by(self, key: impl Into<Key>) -> Self;
    pub fn label_for(self, key: impl Into<Key>) -> Self;
    pub fn described_by(self, key: impl Into<Key>) -> Self;
    pub fn controls(self, key: impl Into<Key>) -> Self;
    pub fn owns(self, key: impl Into<Key>) -> Self;

    // States with no capability: any role may carry them.
    pub fn modal(self, on: bool) -> Self;
    pub fn required(self, on: bool) -> Self;
    pub fn invalid(self, on: bool) -> Self;
    pub fn readonly(self, on: bool) -> Self;

    // Capability states.
    pub fn checked(self, state: impl Into<Checked>) -> Self where R: Checkable;
    pub fn pressed(self, on: bool) -> Self where R: Pressable;
    pub fn expanded(self, on: bool) -> Self where R: Expandable;
    pub fn selected(self, on: bool) -> Self where R: SelectableItem;
    pub fn level(self, level: u16) -> Self where R: Leveled;   // 0 is reported as TreeWarning::InvalidLevel
    pub fn value(self, text: impl text::IntoFragment<'a>) -> Self where R: HasValue;
    pub fn range(self, now: f64, range: RangeInclusive<f64>) -> Self where R: RangeValue;
    pub fn step(self, step: f64) -> Self where R: RangeValue;  // reported with the range, in either order
    pub fn placeholder(self, text: impl text::IntoFragment<'a>) -> Self where R: Editable;
    pub fn multiline(self, on: bool) -> Self where R: Editable;
}

pub enum Key { Name(Cow<'static, str>), Unique(u64) }
impl Key { pub fn unique() -> Self; }   // atomic counter, like iced_core::widget::Id::unique
```

The capability states are exactly the table's; the others (modal, required, invalid, readonly) have no capability trait, so a misplaced one is caught by audits (`beyond.md`) rather than the compiler. `text_size` takes iced's own logical-pixel newtype, `iced_core::Pixels`, and the tree stores it as a logical `f32`. `level` takes a plain `u16` so callers never need `NonZeroU16::new(..).unwrap()`; ARIA levels start at 1, and a 0 is dropped with `TreeWarning::InvalidLevel`.

### Typed test ids

A test id is a value of a type that implements `TestId`, usually derived on an enum, so the view and the test name the same variant and a typo is a compile error. Strings stay for ids built at run time from data that has no type.

```rust
pub trait TestId: Copy + fmt::Debug + 'static {
    /// The string written into the tree.
    fn test_id(&self) -> Cow<'static, str>;
    /// The Rust path of the variant, `Ids::Delete`, for error messages and recorder output.
    fn rust_path(&self) -> &'static str;
    /// The path from the crate root, `todo::Ids::Delete`, reported in the raw tree.
    fn qualified_path(&self) -> &'static str { self.rust_path() }
}

/// What `.test_id(..)`, `test_id(..)` and `get_by_test_id(..)` accept.
pub trait IntoTestId<'a> {
    fn into_test_id(self) -> TestIdRef<'a>;
    fn qualified_rust_path(&self) -> Option<&'static str> { None }
}
impl<'a> IntoTestId<'a> for &'a str {}
impl IntoTestId<'_> for String {}
impl<'a> IntoTestId<'a> for Cow<'a, str> {}
impl<T: TestId> IntoTestId<'_> for T {}

pub struct TestIdRef<'a> { pub id: Cow<'a, str>, pub rust_path: Option<&'static str> }
```

The blanket impl for `T: TestId` does not overlap the string impls, because `TestId` is local to the probe and no string type implements it; a crate outside the probe cannot add such an impl under the orphan rule. `#[derive(TestId)]` lives in `icedwright-probe-macros`, the proc-macro crate on the probe's 0.1 version line, which the probe re-exports. It runs only at compile time, so a release build links none of it. The generated code names `::icedwright_probe::TestId` and friends by absolute path, and `#[icedwright_probe(crate = path)]` on the enum points it elsewhere when the dependency is renamed or reached through a re-export, as serde's `crate` attribute does. The derive turns `PascalCase` variants into `kebab-case` strings, accepts `#[test_id("…")]` to set one, and allows fields only when the attribute is a format string that uses them. At compile time it rejects a duplicate string, literal text with characters outside `[a-z0-9._-]`, a variant with fields and no format attribute, a format string naming a field that does not exist, and a format string that leaves a field unused. Fields are written `{0}` or `{name}`, with an optional `:spec`. A field's `Display` output is run-time data the derive cannot see, so `infer` checks each test id in the raw tree and records a `TreeWarning::InvalidTestId` for one with other characters; the raw tree has nowhere to carry a warning. With the probe's `semantics` feature off, the derived impl still exists (it is a few `match` arms), but nothing calls it.

`get_by_test_id(Ids::Delete(id))` stores both the string and the Rust path, so a failure says ``get_by_test_id(Ids::Delete(3)) ("delete-3")`` and the recorder writes the variant rather than the string when the app's id type is in scope.

Widget authors who implement `Widget::operate` themselves (iced-cube, or an app's custom canvas widget) call the low-level function instead of wrapping, and can attach what a wrapper cannot know, such as text geometry:

```rust
pub fn report<T, R: RoleKind>(
    operation: &mut dyn iced_core::widget::Operation<T>,
    bounds: iced_core::Rectangle,
    build: impl FnOnce() -> Annotation<'static, R>,
);

/// The typed builder `Semantic` holds. Every setter above exists here too, gated the same way,
/// and both lists come from one macro so they cannot drift.
pub struct Annotation<'a, R: RoleKind = AnyRole> { /* … */ }

impl Annotation<'_, AnyRole> { pub fn new() -> Self; }

impl<'a, R: RoleKind> Annotation<'a, R> {
    pub fn role<R2: RoleType>(self, role: R2) -> Annotation<'a, R2> where R: Untyped;
    pub fn to_static(&self) -> Annotation<'static, AnyRole>;   // what report sends
    pub fn text_geometry(self, carets: impl IntoIterator<Item = (usize, Point)>) -> Self;
    pub fn cursor_seen(self, seen: impl Into<Option<CursorSeen>>) -> Self;
    pub fn component(self, kind: &'static str) -> Self;   // also on Semantic: source Component, kind set
}
```

`component(kind)` marks an annotation as a component library's (`AnnotationSource::Component` in the raw tree), so `stack-annotations` can put app annotations above it; `kind(..)` alone leaves the source as the app. With `semantics` off, `Annotation` is zero-sized and every method is empty.

Props are free-form strings except for the ones other parts read, which the probe types: `click-clock` (`"iced"` or `"probe"`), set by `.click_clock(..)`, tells actions whether a multi-click can be timed on the virtual clock (`actions.md`); `caret-clock` (`"iced"` or `"probe"`), set by `.caret_clock(..)`, tells snapshots whether a caret follows the virtual clock (`snapshots.md`); `unsaved` and `sort` are iced-cube's.

### How an annotation travels

`Semantic` is a widget that delegates every `Widget` method to its content, including `tag`, `state`, `children` and `diff`, so it adds nothing to the widget tree and wrapping or unwrapping never resets the content's state. This is the pattern `iced_widget-0.14.2/src/themer.rs:66` to `105` already uses. It differs in two places. `update` notes the kind of `mouse::Cursor` it was handed for a mouse event (available, levitating under a higher `stack` child, or unavailable under an overlay) in a field on the wrapper, which `operate` reports as `cursor_seen`. It records in `update` only: `stack` calls each layer's `mouse_interaction` with the unlevitated cursor (`iced_widget-0.14.2/src/stack.rs:278` to `297`), so recording there would overwrite a correct `Levitating` with `Available`. And `operate` reports the annotation before traversing:

```rust
fn operate(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &Renderer, operation: &mut dyn Operation) {
    report(operation, layout.bounds(), || self.annotation.to_owned().cursor_seen(self.cursor));
    operation.traverse(&mut |operation| {
        self.content.as_widget_mut().operate(tree, layout, renderer, operation);
    });
}
```

`Operation::custom` takes `&mut dyn Any` (`iced_core-0.14.0/src/widget/operation.rs:65`), so the payload must be `'static`, and the borrowed fragments in `Semantic` are not. `report` asks first and replies only if asked, the same handshake iced-cube's selectable text already uses (`iced-cube/crates/iced-cube/src/data/selectable_text.rs:1278`):

```rust
#[doc(hidden)] pub struct Ask { pub wanted: bool }
#[doc(hidden)] pub struct Annotation { /* owned copies of every field */ }

pub fn report(operation: &mut dyn Operation, bounds: Rectangle, build: impl FnOnce() -> Annotation) {
    let mut ask = Ask { wanted: false };
    operation.custom(None, bounds, &mut ask);
    if !ask.wanted {
        return;
    }
    let mut annotation = build();
    operation.custom(None, bounds, &mut annotation);
}
```

`RawRecorder` downcasts the `Ask` and sets `wanted`. Every other operation (iced's focus and scroll operations, `iced_selector`'s finder) ignores both payloads, because `custom` defaults to doing nothing and the finder only records a `Candidate::Custom`. iced's own wrappers (`black_box`, `map` and chained operations) forward `custom` (`operation.rs:233` to `241`, `335` to `341`, `393` to `399`). No change to iced is needed.

`cursor_seen` describes one frame. The wrapper is rebuilt by every `view()`, and a rebuilt wrapper reports `None` until it handles a mouse event. The harness runs `RawRecorder` on the same `UserInterface` instance that handled the probing `CursorMoved`, right after that `update` and before `into_cache`, so the reading is current even when the event produced a message that will rebuild the view. The probe root (the harness's `HitProbe`, the remote endpoint's `Root`) does the same for its own per-layer reading, so nothing is carried across view rebuilds.

Two versions of `icedwright-probe` in one dependency graph produce two different `Annotation` types, and the downcast silently misses the other one. So the probe has its own version line, starting at 0.1.0, outside the workspace's lockstep, and its annotation types change only with a minor bump. iced-cube depends on `icedwright-probe = "0.1"`, so an icedwright release never gives an app two copies. The workspace root patches `icedwright-probe` to its path with `[patch.crates-io]`, so the `cube` example and iced-cube share one copy, and CI fails if `cargo tree -d` shows two probe versions in any example or test (`ci-release.md`). If a harness still finds two copies at boot, it fails with an error naming both versions.

### Features and cost in release builds

The probe's features are set by the README: none, `semantics`, `control` and `remote`. With no features, the crate depends on `iced_core` and `icedwright-types` (with its `iced` feature), plus `icedwright-probe-macros` at compile time only, `semantic(el)` returns a builder whose conversion into `Element` returns `el` itself, every builder method is an empty `#[inline]` function, `report` is empty, `RawRecorder` does not exist, and `icedwright-protocol` is not a dependency. The arguments are still evaluated, so `.name(format!("{n} items"))` still formats; borrowed and static strings cost nothing. Test ids compile out with everything else. `semantics` turns all of this on. `control` is named tasks (`effects.md`). `remote` implies both.

Apps turn `semantics` on for tests only, through a dev-dependency. Cargo's resolver 2 does not activate dev-dependency features in a normal build, so `cargo build --release` gets the empty version and `cargo test` gets the real one:

```toml
[dependencies]
icedwright-probe = "0.1"

[dev-dependencies]
icedwright-probe = { version = "0.1", features = ["semantics"] }
icedwright = "0.0"
```

With `semantics` on, the costs are: one extra widget per annotated element whose methods forward to the content (one virtual call each per frame, plus a field write in `update` for mouse events), a few borrowed `Cow`s stored at view time, and one `custom` call per annotated node whenever an operation runs. iced runs operations only when a task asks for one (`iced_winit-0.14.1/src/lib.rs:1749`) or a test collects, so a focus change with 1000 annotated rows costs 1000 ignored `custom` calls. Allocation happens only when `RawRecorder` says yes. `icedwright-probe` carries a criterion benchmark of 1000 annotated rows with the feature on and off, and the release notes quote its numbers; the target is under 2% on view plus layout plus draw.

## Collecting the tree

```rust
// icedwright-protocol: serde and icedwright-types[serde]; every type Serialize + Deserialize + Clone + PartialEq
use icedwright_types::{Rect, Vector, Size, Role, ScaleFactor};
pub struct WindowId(pub u64);                // assigned by the recorder's caller, stable for a window's life
pub enum WidgetId { Custom(String), Unique(usize) }

pub struct RawTree { pub windows: Vec<RawWindow> }
pub struct RawWindow { pub id: Option<WindowId>, pub info: Option<RawWindowInfo>, pub root: RawNode }
pub struct RawNode {
    pub call: RawCall,               // Container, Scrollable { content_bounds, translation, ordinal },
                                     // Focusable { focused, ordinal }, TextInput { text }, Text { content },
                                     // Annotation(RawAnnotation), Group (traverse with nothing reported first)
    pub widget_id: Option<WidgetId>,
    pub bounds: Rect,
    pub children: Vec<RawNode>,
}
/// Every annotation field as owned data.
pub struct RawAnnotation { pub role: Option<Role>, pub name: Option<Cow<'static, str>>, pub states: Vec<(StateName, StateValue)>, /* … */ }
/// What the probe knows about a window. The harness's richer `WindowInfo` is harness.md's.
pub struct RawWindowInfo { pub id: WindowId, pub title: String, pub size: Size, pub scale_factor: ScaleFactor }

// icedwright-probe, with `semantics`
pub struct RawRecorder { /* implements Operation<()>, which is what UserInterface::operate takes */ }
impl RawRecorder {
    pub fn new() -> Self;                                   // windows named by WindowMarker
    pub fn for_window(info: RawWindowInfo) -> Self;         // the harness: one known window
    pub fn window_ids(&self) -> &BTreeMap<window::Id, WindowId>;   // first appearance order
    pub fn into_tree(self) -> icedwright_protocol::RawTree;
}
pub struct WindowMarker(pub window::Id);
pub struct OverlayMarker { pub depth: u16 }   // reported, then the overlay's content inside a traverse

// The harness's root wrapper (actions.md), with `semantics`. Reports a LayerCursor per layer
// and an OverlayMarker before each overlay; the recorder ignores LayerCursor.
pub struct HitProbe<'a, Message, Theme, Renderer> { /* … */ }
pub struct LayerCursor { pub depth: u16, pub seen: Option<CursorSeen> }

// icedwright-semantics
pub fn infer(raw: &icedwright_protocol::RawTree) -> SemanticTree;

pub fn collect<Message, Theme, Renderer: iced_core::Renderer>(
    ui: &mut iced_runtime::UserInterface<'_, Message, Theme, Renderer>,
    renderer: &Renderer,
    window: RawWindowInfo,
) -> SemanticTree;   // RawRecorder through ui.operate, then infer
```

`UserInterface::operate` takes `&mut dyn widget::Operation`, which is `Operation<()>` (`iced_runtime-0.14.0/src/user_interface.rs:539` to `543`), so `RawRecorder` implements `Operation<()>` and hands its result out through `into_tree`. The remote endpoint, which runs it as a widget task, wraps it in a forwarding operation whose `finish` returns the tree, the way `task::widget` adapts with `operation::map` (`iced_runtime-0.14.0/src/task.rs:422` to `434`). Every `Operation` must be `Send` (`iced_core-0.14.0/src/widget/operation.rs:20`); `RawRecorder` holds only owned data, so it is.

`RawRecorder` runs through `UserInterface::operate`, which walks the root and then the active overlay chain through `overlay::Nested::operate` (`iced_core-0.14.0/src/overlay/nested.rs:134`). The harness calls `collect` once per window after `settle()`, where it knows the window and passes `RawWindowInfo` directly. The remote endpoint runs the same recorder as a widget task across all windows and splits the output at the `WindowMarker` its root wrapper reports through `custom` before each window's content, and at the `OverlayMarker` it reports before each overlay (`remote.md`). Both end in `infer`, so a tree from a running binary and a tree from the harness are equal for the same view, which `remote.md`'s tests check. `RawRecorder` converts as it records, and this is the only place `iced_core` types become tree types: `Rectangle` and `Vector` to `icedwright_types::Rect` and `Vector` and `Pixels` to a logical `f32`, through the `iced` feature's `From` impls, the downcast probe `Annotation` to a `RawAnnotation`, and `window::Id` to the `WindowId` its caller supplies with each `WindowMarker`. `Role` and `StateName` serialise as their selector names, so the wire and YAML read the same; deserialising a role name this version does not know, which only a newer probe can send, gives `Role::Unknown`, and `infer` adds a `TreeWarning::UnknownRole` for an annotation that carries it.

Recording keeps the call structure. Every callback (`container`, `scrollable`, `focusable`, `text_input`, `text`, `custom` with an annotation or marker) appends a raw node to the current parent. `traverse` makes the most recent raw node at this level the parent of everything reported inside the closure; if nothing was reported first (`table.rs:581` operates its cells with no container of its own), a `Group` node is created. The recorder counts scrollable and focusable callbacks for the ordinals and marks where the overlay pass starts.

`infer` fuses raw nodes into semantic nodes. These are the inference rules, each named so that `testing.md` can give it a fixture view and a test:

- `merge-leaf`: consecutive leaf reports with equal bounds and id merge. `text_input` reports `text_input` then `focusable` (`text_input.rs:681`), and iced-cube controls report a marker `custom` then `focusable` (`iced-cube/crates/iced-cube/src/focus.rs:91`); each becomes one node.
- `absorb`: an annotation absorbs the chain of unannotated raw nodes directly beneath it that have the same bounds. `semantic(button(...))` reports the annotation, then the button's `container`, then its text; the result is one `Button` node with the text as its child. Absorbed nodes donate the fields the annotation left unset: focus state and ordinal, scroll state, widget id, the text input's visible text.
- `stack-annotations`: nested annotations with the same bounds merge, outermost first, app annotations above component annotations, so an app that wraps an iced-cube button to rename it wins. An inner annotation that names a role other than the one the chain already has is never merged: it becomes a child, so a list of one item keeps its `listitem` and a link inside a list item keeps its `link`. The one exception is an app annotation that narrows a component's role for the same control: `ToggleButton` or `Tab` over a component's `Button`, and `SearchBox` over a component's `TextBox`, merge, with the app's role. Without it an iced-cube icon button an app reports as an unpressed toggle would be a toggle button holding an unnamed button.
- `role-text`, `role-textbox`, `role-editor`, `role-scrollview`, `role-generic`: the per-call roles in the table below.
- `ignore-generic`: generic nodes with no id, test id, name or relation are marked `ignored`. They stay in the arena for the inspector, `hit_test` and paint order, but queries see through them and YAML leaves them out.
- `viewport`: viewport and translation are tracked as `find.rs` does, reset to the window when the overlay pass starts, and those nodes are tagged `Layer::Overlay(depth)`. `scroll_ancestors` is filled from the enclosing scrollables.
- `derive-hidden`, `derive-offscreen`, `derive-inert`: zero-area bounds or a hidden ancestor give `hidden`; visible bounds give `offscreen`; every node outside the subtree (and owned subtrees) of the topmost `modal` node, and outside any overlay layer above it, is `inert`.
- `resolve-keys`: keys become relations, and `owner` is filled in from `owns`.
- `name`: names and descriptions are computed (below).
- `path`: paths are assigned last.

`infer` is linear in the number of raw nodes. `testing.md` carries a benchmark that fails CI if inferring a 5000-node tree takes over 5 ms on the self-hosted runner.

Other queries on a finished tree:

```rust
impl SemanticTree {
    pub fn get(&self, id: NodeId) -> &Node;
    pub fn roots(&self) -> &[NodeId];
    pub fn iter(&self) -> impl Iterator<Item = &Node>;               // operation order
    pub fn descendants(&self, id: NodeId) -> impl Iterator<Item = NodeId>; // follows owns
    pub fn ancestors(&self, id: NodeId) -> impl Iterator<Item = NodeId>;
    pub fn text_content(&self, id: NodeId) -> &str;                  // cached
    pub fn find_path(&self, path: &NodePath) -> Option<NodeId>;
    pub fn by_raw(&self, raw: &[u32]) -> Option<NodeId>;            // remote.md's Hovered paths
    pub fn hit_test(&self, window: window::Id, point: Point) -> Option<NodeId>; // deepest node with visible bounds there, highest layer first
    pub fn window(&self, id: window::Id) -> Option<NodeId>;
}

pub fn diff(before: &SemanticTree, after: &SemanticTree) -> TreeDiff;   // added, removed, changed nodes keyed by NodePath
```

## YAML

`icedwright-semantics` writes and reads the YAML format `snapshots.md` describes: one line per node with role, quoted name, states in brackets and a value or text after a colon, ignored generics hoisted. This is the one implementation, and these two functions are its whole API. Snapshots, assertion reports, traces, studio, remote and the MCP server all call them; there is no `SemanticTree::to_yaml` or `from_yaml`.

```rust
pub mod yaml {
    #[derive(Debug, Clone, Default)]
    pub struct YamlOptions {
        pub include_bounds: bool,       // trailing "@ x,y wxh", rounded to whole logical px (snapshots.md)
        pub include_ids: bool,          // test ids and widget ids
        pub include_ignored: bool,      // keep unnamed generics instead of hoisting their children
        pub mask_props: Vec<String>,    // props written as "***" (snapshots.md)
        pub depth: Option<usize>,       // levels below the root
        pub max_lines: Option<usize>,   // cut with "- ..." for elided siblings (assertions.md's 40-line "Around it")
        pub refs: bool,                 // [ref=…] on every actionable node (remote.md's MCP snapshot)
    }
    pub const STATE_NAMES: &[(StateName, &str)];   // shared with the selector parser and snapshots.md's templates
    pub fn write(tree: &SemanticTree, root: NodeId, options: &YamlOptions) -> String;
    pub fn read(yaml: &str) -> Result<SemanticTree, crate::Error>;   // Error::Yaml { line, column, message }
}
```

The root is an argument, not an option: a whole-window snapshot passes the window's root, a subtree snapshot or assertion report passes its node. Snapshot naming (`per_theme`) is a snapshot concern and lives only in `snapshots.md`'s `SnapshotOptions`. `yaml::read` exists for hand-written fixtures in unit tests, traces and studio; it fills bounds with zero when the YAML has none, and `write` after `read` gives back the same text.

## What iced 0.14 widgets report today

This is everything inference can work with, from `iced_widget-0.14.2/src` and `iced_core-0.14.0/src/widget/text.rs`. `Widget::operate` defaults to doing nothing (`iced_core-0.14.0/src/widget.rs:100`), so a widget not listed in the first table reports nothing.

| Widget | `operate` | Calls | Inferred node |
|---|---|---|---|
| `text` | `iced_core/src/widget/text.rs:257` | `text(None, bounds, fragment)` | `Text`, name is the content |
| `text_input` | `text_input.rs:681` | `text_input(id, …)`, `focusable(id, …)` | `TextBox`, focus state, value or placeholder (see below) |
| `text_editor` | `text_editor.rs:1088` | `focusable(id, …)` only | `TextBox` with `multiline`, focus state, no content |
| `scrollable` | `scrollable.rs:539` | `scrollable(id, bounds, content_bounds, translation, state)`, then children | `ScrollView` with offsets |
| `container` | `container.rs:280` | `container(self.id, …)`, then child | `Generic`, kept when it has an id |
| `button` | `button.rs:257` | `container(None, …)`, then content | `Generic`, indistinguishable from a container |
| `checkbox` | `checkbox.rs:464` | `text(None, bounds, label)` if labelled | `Text` covering the whole checkbox, no checked state |
| `column`, `row`, `grid`, `stack`, `keyed_column`, wrapping column and row | `column.rs:240`, `column.rs:542`, `row.rs:229`, `row.rs:530`, `grid.rs:260`, `stack.rs:210`, `keyed/column.rs:279` | `container(None, …)`, then children | ignored `Generic` |
| `pane_grid` | `pane_grid.rs:462` | `container(None, …)`, then panes; only the maximised pane when one is | ignored `Generic` |
| `tooltip` | `tooltip.rs:372` | `container(None, …)`, then content | ignored `Generic`; the tip itself is never reported |
| `table` | `table.rs:581` | each cell, with no container and no row grouping | flat cells, no rows or headers |
| `mouse_area`, `sensor`, `pin`, `float`, `responsive`, `themer`, `lazy`, `opaque`, `hover` | `mouse_area.rs:204`, `sensor.rs:319`, `pin.rs:161`, `float.rs:198`, `responsive.rs:163`, `themer.rs:95`, `lazy.rs:179`, `helpers.rs:648`, `helpers.rs:849` | forward to content | nothing of their own |

Reports nothing at all: `radio`, `toggler`, `slider`, `vertical_slider`, `pick_list`, `combo_box` (not even the text input inside it), `progress_bar`, `image`, `image::viewer`, `svg`, `canvas`, `shader`, `qr_code`, `rule`, `space`, and `rich_text` (`text/rich.rs`), which means `markdown`, built from `rich_text` (`markdown.rs:1297`), contributes no text either.

Overlays: `overlay::Overlay::operate` also defaults to nothing (`iced_core-0.14.0/src/overlay.rs:41`), and none of iced's own overlays override it. The pick list and combo box menu (`overlay/menu.rs:238`), the tooltip bubble (`tooltip.rs:450`), the floating content of `float` (`float.rs:276`), the scrollbar overlay (`scrollable.rs:1424`) and the overlay a `lazy` widget forwards (`lazy.rs:352`) are all invisible to operations. `overlay::Group` does traverse its children (`overlay/group.rs:123`), so an overlay that implements `operate` is reached.

Some consequences inference cannot fix:

- `TextInput::text` returns the value, or the placeholder when the value is empty (`text_input.rs:1568`). An unannotated input with an empty value therefore looks as if its value were its placeholder. `infer` records this text as `Value::Text` with `sources` marked `VisibleText`, `get_by_placeholder` matches it, and `to_have_value` on such a node fails with a message saying the value may be the placeholder. A secure input's paragraph is already masked (`text_input.rs:328`), so passwords appear as bullets.
- `opaque` forwards `operate` without reporting itself (`helpers.rs:648`), so a scrim built from `opaque` and `stack` is invisible to inference, although it captures presses (`helpers.rs:680` to `682`) and answers `Interaction::Idle` (`helpers.rs:699` to `705`), which no operation calls. `infer` cannot produce `Role::Scrim`; iced-cube's dialog and sidebar drawer report it, and apps annotate their own. Actions use the per-layer cursor for overlays and fail with an error naming the gap for an unannotated scrim inside a `stack` (`actions.md`); the `faults` example plants that case.
- `hover` operates both its base and its top layer whether or not the top is drawn (`helpers.rs:849`), so hover-only controls appear present and visible when they are not. Annotate them with `.hidden(!hovered)`, or use iced-cube, whose hover reveal reports correctly.
- A disabled button looks the same as an enabled one, so `disabled` is `None` for every inferred node. `button.rs:424` returns `Interaction::Pointer` only when `on_press` is set, but reading that means sending a `CursorMoved` through `update`, which can fire `mouse_area` enter messages and change hover state, so `infer` does not probe.

The upstream changes that would remove most of these gaps are small and are listed in `upstream.md`: "Role, state and value reports" (`button`, `checkbox`, `toggler`, `radio` and `slider` reporting a marker type with their role and state through `custom`, and `TextInput` growing `value()` and `placeholder()`), `widget-id-as-str`, and "`Overlay::operate` for iced's overlays".

## Names and descriptions

The name is computed once per node after keys resolve, following a reduced version of the W3C accessible name computation. The order matters, so it is numbered:

1. An explicit `.name(...)` from an annotation.
2. `labelled_by`: the names of the referenced nodes, in order, joined with a space. Referenced nodes contribute their own text content and do not follow their own `labelled_by`, which stops cycles.
3. `label_for`: a node that declares `.label_for(key)` labels the node with that key. iced-cube's `field` uses this.
4. Content, for roles that take their name from content: `Button`, `ToggleButton`, `Link`, `Tab`, `TreeItem`, `ListItem`, `ListOption`, `MenuItem` and its variants, `CheckBox`, `RadioButton`, `Switch`, `Cell`, `ColumnHeader`, `RowHeader`, `Heading`, `Tooltip`. The text of non-hidden descendants is joined in tree order with single spaces. Tree order is iced's child order, which is the visual order for rows and columns but not for a `stack` or `float`.
5. The tooltip, for anything still unnamed. This is how an icon button gets "New item".
6. The placeholder, for text inputs still unnamed, but only an annotated `placeholder`. An unannotated `text_input` reports value-or-placeholder as one string (`text_input.rs:1568` to `1575`), so naming it from that string would rename the field, and change its path, as soon as someone typed. It stays unnamed, its path uses a sibling index (`textbox[1]`), and `get_by_placeholder` still matches its visible text while the value is empty.

`Text` nodes take their content as their name with `NameSource::Text`. Names are stored as reported; locators normalise whitespace when they compare (`locators.md`). The description is `.description(...)`, else the `described_by` texts, else the tooltip when the tooltip was not used as the name.

## iced-cube

iced-cube gets an `icedwright` feature that depends on `icedwright-probe = "0.1"` with `semantics` and on `icedwright-locator`. Every component reports itself under `#[cfg(feature = "icedwright")]`: composed components wrap their element in `semantic(...)` inside their `From<…> for Element` impl, and components with their own `operate` call `report`. Apps enable it the same way as the probe, from dev-dependencies, so release builds compile none of it.

```toml
[dev-dependencies]
iced-cube = { version = "0.0", features = ["icedwright"] }
```

| Component | Reports |
|---|---|
| `button`, `icon_button`, `fab` | `Button`, name from label or tooltip, `disabled` when there is no message, `text_size` |
| `toggle`, `toggle_group` | `ToggleButton` with `pressed`; the group as `Group` |
| `checkbox`, `switch`, `radio` | `CheckBox` (with `Mixed`), `Switch`, `RadioButton` in `RadioGroup` |
| `input`, `textarea`, `rich_text_editor` | `TextBox` (with `multiline` for the last two) with value and placeholder as separate fields, `disabled`, `readonly` |
| `field` | the label as `Text` with `label_for`; description as `described_by`; `invalid` when an error is shown; `required` |
| `selectable_text` | `Text` or `Paragraph` with `text_geometry` from `Paragraph::grapheme_position`, and `text_size` |
| `selection_area` | `Document`, named by its id when it has one, holding the selectable texts inside it |
| `combobox`, `multi_combobox`, `select` | `ComboBox` with `expanded` and `controls`; the open list as `ListBox` of `ListOption` with `selected`, owned by the combobox |
| `slider` | `Slider` with `Value::Number` |
| `tabs` | `TabList` of `Tab` with `selected` and `disabled` |
| `document_tabs` | `TabList` of `Tab` with `selected`, prop `unsaved`, and a close `Button` named "Close <label>" inside each tab |
| `tree` | `Tree` of `TreeItem` with `level`, `position`, `expanded`, `selected`, `checked`, `busy` while loading; each row `owns` its children's rows |
| `sidebar` | `Navigation` named "Sidebar" containing `List` of `Link` with `current`; groups as `Group` named by heading; the drawer's backdrop as `Scrim` |
| `breadcrumb` | `Navigation` named "Breadcrumb" containing `List` of `Link`; the folded middle as a `Button` named "Show path" |
| `menu`, `dropdown_menu`, `context_menu`, `menubar` | `Menu` or `MenuBar` of `MenuItem` (and the check and radio variants) with `disabled`; the trigger `owns` the panel |
| `dialog`, `alert_dialog` | `Dialog` or `AlertDialog`, `modal`, named by its title, over a `Scrim` |
| `popover` | `Dialog` that is not modal, owned by its trigger |
| `tooltip` | the trigger's `tooltip` field always; a `Tooltip` node in the overlay layer while it shows |
| `toast` | `Status`, or `Alert` for the error variant |
| `badge` | `Status` named by its label |
| `data_table`, `property_grid` | `Table` of `Row` of `Cell`, with `ColumnHeader` carrying prop `sort` |
| `virtual_list` | `List` with `set_size` the full length, rows with `position`; only rendered rows exist |
| `accordion` | `Button` with `expanded`, controlling a `Region` |
| `split_pane`, `resizable_panel` | `Splitter` with `Value::Number` position |
| `scroll_area` | `ScrollView` |
| `command_palette` | `Dialog` holding a `ComboBox` and its `ListBox` |
| `progress`, `spinner` | `ProgressIndicator`; the spinner sets `busy` on its parent region |

Every annotated iced-cube component records `cursor_seen` the way `Semantic` does, in `update` for mouse events only, and reports it for the current frame only. `document_tabs`, `rich_text_editor`, `column_resize` and the rows in `data/interaction.rs` count clicks through iced's `mouse::Click::new`, which reads the real clock, so they declare `click-clock = "iced"` until iced-cube has its own click counter fed by the app's clock (`upstream.md`). Overlay components key their `owns` relation on a `Key::unique()` created in the anchored widget's `tree::State`, so the key survives frames for as long as the widget state does and never appears in paths or snapshots.

Every component's system test in `crates/iced-cube/tests/<component>.rs` gains a `#[cfg(feature = "icedwright")]` case asserting its YAML subtree, and `scripts/check-features.sh` builds each component with `icedwright` on.

### Component locators

A component locator is a small struct over a `Locator` that knows a component's structure, so tests say `tree.item(["Projects", "Roadmap"])` instead of chaining roles. They live in `iced_cube::testing` behind the same feature and depend only on `icedwright-locator`, which is pure, so iced-cube never depends on the harness and `icedwright-studio` (which uses iced-cube) creates no cycle. They return pure `Locator`s; the harness binds one with `ui.locate(&loc)` into a `Handle<'h, P>`, which carries the actions. The trait is `ComponentLocator`, and no type here has `Handle` in its name, because `Handle<'h, P>` is the harness's.

```rust
pub mod testing {
    use icedwright_locator::{Locator, Role};

    pub trait ComponentLocator: Sized {
        const KIND: &'static str;                 // matches Kind::Component
        fn from_locator(root: Locator) -> Self;
        fn locator(&self) -> &Locator;
    }

    pub struct Tree { root: Locator }
    impl Tree {
        pub fn item(&self, path: impl IntoIterator<Item = impl AsRef<str>>) -> Locator; // follows owns, exact names
        pub fn expander(&self, path: impl IntoIterator<Item = impl AsRef<str>>) -> Locator;
        pub fn selected(&self) -> Locator;
    }

    pub struct Tabs { root: Locator }
    impl Tabs { pub fn tab(&self, name: &str) -> Locator; pub fn selected(&self) -> Locator; }

    pub struct DocumentTabs { root: Locator }
    impl DocumentTabs {
        pub fn tab(&self, name: &str) -> Locator;
        pub fn close_button(&self, name: &str) -> Locator;
        pub fn unsaved(&self) -> Locator;          // tabs with prop unsaved=true
        pub fn active(&self) -> Locator;
    }

    pub struct Menu { root: Locator }
    impl Menu { pub fn item(&self, name: &str) -> Locator; }

    pub struct VirtualList { root: Locator }
    impl VirtualList {
        pub fn row(&self, index: u32) -> Locator;  // position=index; may be unrendered
        pub fn scroll_target(&self, tree: &SemanticTree, index: u32) -> Option<ScrollTarget>;
    }
}
```

```rust
// in the cube example's tests
let tree = iced_cube::testing::Tree::from_locator(get_by_role(role::Tree).name("Projects"));
ui.locate(&tree.item(["Projects", "Roadmap"])).click()?;
expect(ui.locate(&tree.selected())).to_have_accessible_name("Roadmap")?;
```

A virtual list row that is not rendered cannot be located; `scroll_target` computes the offset the row needs from `set_size` and the rendered row height, as a `ScrollTarget { ordinal, offset }` that actions apply to the list's scrollable ordinal before retrying.

## Overlays

The overlay pass reaches every overlay that implements `Overlay::operate`. iced-cube's do: its panels are built on `overlay::anchored`, whose overlay forwards to its content's `operate` (`iced-cube/crates/iced-cube/src/overlay/anchored.rs:947`), and the tooltip bubble does the same (`overlay/tooltip.rs:637`). So menu and context menu rows, list options and popover contents appear with real bounds. iced's own overlays do not, so an open `pick_list` menu or a `combo_box` list does not exist in the tree; the locator error for a missing option says so and names the widget.

Overlay nodes are roots of their layer, not children of the widget that opened them, because `UserInterface::operate` reports them after the whole base tree (`user_interface.rs:572`). The `owns` relation puts them back: scoping from a trigger searches its owned panel, the inspector draws the panel under its trigger, and YAML prints owned subtrees in place. An overlay with no owner, such as one an app builds from scratch, stays a root of its layer and is still found by unscoped locators. `layer` and `order` give occlusion to the actions part, which also checks `cursor_seen` where it exists.

## AccessKit as a fourth source

If iced gains AccessKit support upstream, each window will produce an `accesskit::TreeUpdate`. An `AccessKitSource` converts those nodes through the role table above and merges them into the raw tree by widget id when both sides have one, otherwise by equal bounds. Precedence becomes app annotations, iced-cube annotations, AccessKit, inference. Nothing in `Node` changes, because the fields were chosen from AccessKit's node properties in the first place. The probe can then grow an `accesskit` feature that turns `Annotation` into an `accesskit::Node`, so the annotations apps write for tests become what a screen reader hears.

## Edge cases

| Situation | What the user sees |
|---|---|
| A test asks for `role=button` in an app with no annotations | The locator error says no node has that role, lists text nodes whose content matches the name, and points at the `button.rs:264` limitation with the one-line `semantic(...)` fix |
| An annotation's key names nothing | Relation dropped; `TreeWarning::UnresolvedKey { key, at: NodePath }`; audits fail on it |
| `owns` cycle | The second edge is dropped with `TreeWarning::OwnsCycle` |
| Two annotations at equal bounds disagree on role | They stay two nodes, the inner one a child of the outer; nothing is dropped, so there is no warning |
| Widget inside `hover` that is not drawn | Appears visible (see above); documented in the "Roles and states" reference |
| Two copies of `icedwright-probe` in one test binary | The harness fails at boot naming both versions; CI's duplicate check catches it earlier |
| A wrapper rebuilt since the last mouse event | `cursor_seen` is `None` for that frame; actions fall back as for an inferred node |
| Zero-sized text from the null renderer in unit tests | `hidden`; tests that use `()` as the renderer assert structure, not visibility |
| A state no source reports, such as `disabled` on an iced button | `None`; assertions say the state is unknown and name the fix (`assertions.md`) |
| A `widget::Id` whose `Debug` form changes in an iced upgrade | The `WidgetId` parse test fails on the upgrade, before any user sees wrong ids |
| A remote endpoint built without `semantics` | Cannot happen: `remote` implies it |

## Tests

Unit tests:

- `RawRecorder` (`icedwright-probe`): call its `Operation` methods directly in scripted orders (container then traverse, `table`-style cells without container, text input followed by focusable, an `Ask` then an annotation) and assert the `RawTree`, including ordinals and the overlay boundary. `report` sends `Annotation` only when asked. `Semantic` forwards `tag`, `state`, `children` and `diff`, compared by `Tree` shape with and without the wrapper. It records each `Cursor` kind handed to `update` for a mouse event, ignores the cursor passed to `mouse_interaction` (a `stack` with a levitated lower layer keeps `Levitating`), and a freshly built wrapper reports `None`. A `RawRecorder` passed through an `operation::map`-style wrapper yields the same tree as one run directly. With no features, `semantic(el)` returns the same element.
- `infer`, one test per named rule above over a hand-written `RawTree`, each with the case where the rule must not fire.
- Viewport arithmetic: a scrollable with translation `(0, 300)` shifts child bounds and clips `visible_bounds`, matching `iced_selector`'s numbers for the same calls; `scroll_ancestors` lists both of two nested scrollables.
- Derived states: a modal in the base layer makes siblings `inert` but not its own descendants or owned panel; overlays above the modal stay live; `States::source` reports the right source for each.
- Names: every step of the order, each with a tree where only that step can supply the name, plus cycle safety for `labelled_by`.
- Paths: sibling indices, test ids, ignored generics skipped, owned subtree placement, `Display` and `FromStr` round trip, `find_path` across two trees.
- `hit_test`, `diff` and `by_raw` on hand-built trees with overlapping layers.
- `WidgetId` parse of both `Debug` forms.
- Inference contract: for each widget in the table, build it in a `UserInterface` with iced's null renderer (`iced_core-0.14.0/src/renderer/null.rs`) and assert exactly the raw calls listed. These tests break when an iced upgrade changes what widgets report, which is the point.
- YAML: `write` then `read` round trip for every field the format carries, each `YamlOptions` field on and off, `max_lines` elision, and `insta` snapshots of `write` for a few trees.
- `RawWindowInfo` and marker splitting: two windows separated by `WindowMarker`, overlays by `OverlayMarker`.
- Protocol (`icedwright-protocol`): a serde round trip of a `RawTree` holding every `RawCall` variant gives an equal value; `infer` on the round-tripped tree equals `infer` on the original; an unknown role name yields `Role::Unknown` and the warning. A `cargo tree` check in CI confirms the protocol depends on serde alone and the featureless probe on `iced_core` alone.

- Roles (`icedwright-types`): for every `Role`, `Display` then `FromStr` gives it back, serde gives it back through its selector name, an unknown name deserialises to `Role::Unknown`, every AccessKit alias parses to it, `From<R>` and `TryFrom<Role>` agree for each role type, `TryFrom` with the wrong variant returns `RoleMismatch` with both roles, and `Role::capabilities` and `is_click_target` match the trait impls and the table (checked by a test the `macro_rules!` table generates, one assertion per role and capability). A further test parses the table in this file's generated docs page and compares it with `Role::ALL`, so the page and the code agree.
- `infer` with an annotation `level` of 0 gives `TreeWarning::InvalidLevel`, and a formatted test id with a space gives `TreeWarning::InvalidTestId`.
- Serialisation: a `SemanticTree` from every fixture round-trips through serde JSON and through `yaml::write` then `yaml::read` to an equal value.
- `TestId` derive (unit tests on the expansion): kebab-casing, the `#[test_id("…")]` override, format strings with fields, `rust_path`, `#[icedwright_probe(crate = ..)]` changing the emitted paths, and `IntoTestId` giving the same `TestIdRef` string for `Ids::NewItem` and `"new-item"`.

Compile-fail tests live where `testing.md` puts all of them: each crate's `tests/compile_fail/*.rs` with its `.stderr`, run by that crate's single `compile_fail` test target, all run by one CI job on the pinned toolchain, and included in the docs from those paths. One case per guarantee this file claims:

- `icedwright-types/tests/compile_fail/`: `impl Checkable for MyRole`, `impl RoleType for MyRole` and `impl RoleKind for MyRole` outside the crate fail (sealed); `fn f<R: RoleType>() {} f::<AnyRole>()` fails with the `RoleType` message.
- `icedwright-probe/tests/compile_fail/`: `semantic(el).role(role::Button).checked(true)` fails with E0277 and the `Checkable` message in the `.stderr`; `.placeholder(..)` and `.multiline(..)` on `role::Button`, `.range(..)` on `role::TextBox`, `.pressed(..)` on `role::CheckBox`, `.expanded(..)` on `role::Link` and `.value(..)` on `role::Heading` each fail with their capability's message; `.role(..)` called twice fails with the `Untyped` message; `semantic(el).checked(true)` before any `.role(..)` fails on `AnyRole`; `.text_size(14.0_f64)` fails, `.selected(true)` on `role::Button` and `.level(2)` on `role::Link` fail with their capability's message, with a pass case where `.text_size(14.0)`, `.level(2)` on `role::Heading` and `.selected(true)` on `role::Tab` compile; a `Semantic` dropped without converting into an `Element` warns through `#[must_use]`, and the case denies warnings, so it fails; `.test_id(Ids::Sve)` fails (no such variant), with a pass case where `.test_id("todo-list")` and `.test_id(format!("row-{n}"))` compile.
- `icedwright-probe-macros/tests/compile_fail/`: the derive rejects a duplicate id string, literal text with an upper-case or space character, a variant with fields and no format attribute, a format attribute naming a field that does not exist, and use on a struct or a union; a pass case derives through a renamed dependency with `#[icedwright_probe(crate = ..)]`.

End-to-end tests use the example apps listed in `testing.md`, through each app's `common::harness()` helper built on the entry point `testing.md` names. Each line carries, in brackets, the milestone of the latest feature it uses, as `testing.md` tags its own; `testing.md`'s table is the single list of these tags.

- `widget-zoo` [Core]: its plain pages pin the inference table against real widgets rendered with tiny-skia (generic buttons, the checkbox reported as text, nothing for `pick_list`'s open menu, `hover`'s hidden top reported, `markdown` reporting no text), and its annotated pages show the same widgets with roles and states.
- `todo` [Core]: with `Annotations::On`, the semantic snapshot of the list through `insta::assert_snapshot!` on `yaml::write`, and the confirmation dialog marked `modal` making the list `inert`; with `Annotations::Off`, unnamed text boxes keep the same path before and after typing.
- `notes` [Core]: annotated nodes survive real layout; the annotated editor is a `TextBox` with `multiline` named "Body".
- `notes` [Remote and MCP]: `remote.md`'s equality test compares its harness tree with its remote tree.
- `cube` [Tasks, fakes and iced-cube]: `owns` scoping from a context menu trigger, `inert` while the dialog is open, `Scrim` under the dialog, every component locator, `busy` on a tree row whose children task is held (`effects.md`), `text_geometry` on selectable text, and `cursor_seen` reading `Levitating` for a control under the plain `stack` and `opaque` dialog.
- `faults` [Core]: the unannotated scrim produces the gap error from `actions.md`.
- `faults` [Audits and exploration]: the icon-only button with no name produces an unnamed node that the audits flag.

## Docs

Pages from docs-site.md's navigation, with samples included from `examples/`:

- "How it works": the semantic tree section, covering nodes, sources and precedence, paths and layers.
- "Annotating your app": `semantic(...)`, test ids, the dev-dependency feature setup and the release cost, and iced-cube's `icedwright` feature with its component locators.
- Reference, "Roles and states": the role table, each role type's capabilities and state names, written by a `cargo xtask gen-docs` generator from the role `macro_rules!` table and `yaml::STATE_NAMES`, and the inference table, written by the same generator from the inference contract tests' expectations. `docs-check` reports `GeneratedOutOfDate` when the committed page differs from the generator's output.

## Interfaces

What this part provides:

- In `icedwright-types` (the role parts; probe version line, no dependencies but optional `serde` and `iced`, the latter holding the `From` conversions to and from `iced_core`): `Role` with `Display`, `FromStr`, serde as the selector name, `capabilities`, `is_click_target` and `is_interactive`; the `role` module with one zero-sized type per row of the single table, `AnyRole`, `RoleKind`, `RoleType`, `Untyped`, the sealed capability traits `Checkable`, `Editable`, `Selectable`, `Expandable`, `RangeValue`, `Pressable`, `HasValue`, `SelectableItem` and `Leveled`, and `Capabilities`; `From<R> for Role`, `TryFrom<Role>` per role type, `RoleMismatch`; `StateName` and `StateValue`.
- In `icedwright-protocol` (defined here, crate table in the README): `RawTree`, `RawWindow`, `RawNode`, `RawCall`, `RawAnnotation`, `RawWindowInfo`, `WindowId` and `WidgetId`, on `icedwright-types` geometry.
- In `icedwright-probe` (own 0.1 version line): re-exports of the `role` module and `Role`, `TestId`, `IntoTestId`, `TestIdRef`, the `TestId` derive re-exported from `icedwright-probe-macros`, `Checked`, `CursorSeen`, `ClickClock`, `CaretClock`, `Key`, `Semantic`, `SemanticExt`, `semantic`, `test_id`, `report`, `Annotation`, and with `semantics` (which adds the `icedwright-protocol` dependency), `RawRecorder`, `WindowMarker` and `OverlayMarker`.
- In `icedwright-semantics`: `infer(&icedwright_protocol::RawTree) -> SemanticTree`, `collect(ui, renderer, RawWindowInfo) -> SemanticTree`, `SemanticTree` with the methods above (`hit_test` returning `NodeId`), `Node` (alias `SemanticNode`), `NodeId`, `NodePath`, `States`, `StateName`, `StateSource`, `Relations`, `ScrollAncestor`, `TextGeometry`, `Layer`, `Kind`, `NameSource`, `Value`, `TreeWarning`, `diff` and `TreeDiff`.
- `yaml::{write, read, YamlOptions, STATE_NAMES}`, the only YAML API.
- `TreeBuilder` for hand-built trees in tests: `TreeBuilder::window("Todo").child(role::Button, "Delete", |b| …).build()`, whose state setters are gated by the same capability traits as `Semantic`.
- `icedwright_semantics::Error`, a `#[non_exhaustive]` `thiserror` enum (YAML and path parse errors), folded into `icedwright::Error` with `From`.
- In iced-cube, behind `icedwright`: the component annotations above and `iced_cube::testing::{ComponentLocator, Tree, Tabs, DocumentTabs, Menu, VirtualList, ScrollTarget}`.

What this part assumes:

- The harness (`harness.md`) owns each window's `UserInterface`, calls `collect` after `settle()`, `next_frame()` and each probing `CursorMoved` (before `into_cache`), and exposes `Harness::tree(&mut self) -> Result<&SemanticTree>`; `Harness::locate(&Locator) -> Handle<'_, P>` binds the locators component locators return.
- The remote endpoint's root wrapper reports `WindowMarker(window::Id)` and `OverlayMarker` through `custom`, and the endpoint runs `RawRecorder` as a widget task through a forwarding `Operation<()>` adapter (`remote.md`).
- `ci-release.md` keeps the probe on its own version line, adds the `[patch.crates-io]` entry and the `cargo tree -d` duplicate check.
- `upstream.md` has the items `widget-id-as-str`, "Role, state and value reports", "`Overlay::operate` for iced's overlays" and the iced-cube click counter.
- Snapshots (`snapshots.md`) define the YAML layout and templates; this part implements `write` and `read` to that format.
- Actions (`actions.md`) use `bounds`, `visible_bounds`, `layer`, `order`, `scroll_ancestors`, `focusable_ordinal`, `text_geometry`, `cursor_seen` and the `Scrim` role.
- Audits (`beyond.md`) consume `TreeWarning`s, `NameSource`, `text_size` and `NodePath`.
- `testing.md` gives each named inference rule a fixture and owns the example apps.

## As built

The implementation departs from the text above in these places, each for the reason given:

- `StateName`, `StateValue`, `Checked` and `CursorSeen` live in `icedwright-types::state`, because the featureless probe's `.checked(..)` and the protocol's `RawAnnotation` both need them and neither may depend on the other. Semantics and the locator re-export them.
- `SemanticTree::get` returns `Option<&Node>`, since indexing with an id from another snapshot would panic. `hit_test` and `window` take the protocol's `WindowId`, which is what the tree stores.
- `RawNode` flattens its `RawCall` on the wire (`{"call":"text","content":..,"bounds":..}`). An overlay pass is a `RawCall::Overlay { depth }` node whose children are that layer's content; the recorder emits one at each `OverlayMarker`. `RawAnnotation` carries an `AnnotationSource` (`App` or `Component`) so stacked annotations know their precedence.
- A zero-sized generic is hidden itself but does not hide its descendants, because the recorder's `Group` nodes and collapsed layout containers have no area while their children are drawn. Explicitly hidden nodes and zero-sized nodes of other roles still hide their descendants. The topmost modal's ancestors are not inert, so the window and the stack holding the dialog stay reachable.
- `collect` and `record` sit behind the crate's `collect` feature, which adds the probe, `iced_runtime` and `iced_core`, so the remote client and MCP server, which only infer trees they receive, do not link iced's runtime. The harness turns it on.
- `yaml::read` takes states as written rather than deriving them, so a fixture with no bounds is not hidden. Top-level `window` entries become windows; anything else is wrapped in one untitled window, so `write` of that window after `read` gives back the same text. A node with both a value and children carries the value as a first child `- /value: ..`. The round trip is exact on the text and keeps every field the format carries; fields YAML does not carry (name sources, kinds, raw paths) are not compared.
- `yaml::write` always produces valid YAML, checked by a round trip through `saphyr` (a YAML 1.2 parser) over awkward names and values and a seeded property test. A key containing `: ` or ` #` is single-quoted (`- 'button "a: b"'`); a value YAML or the template reader would read differently (leading indicator characters, `/`, `: `, ` #`, a trailing colon, tabs, surrounding spaces) is double-quoted; characters YAML does not allow unescaped (controls, U+FEFF, U+2028, U+2029, U+FFFE, U+FFFF) are written as `\uXXXX`, which the readers accept beside `\u{..}`; and a key longer than YAML's 1024-character limit for one-line keys becomes an explicit `- ? key` with `: value` on the next line. `yaml::normalise` folds those forms back into one line per entry, leaving a blank line where a second line was so line numbers hold, and `yaml::read` and the template parser call it first.
- A typed test id reaches the raw tree with its path. `#[derive(TestId)]` also implements `TestId::qualified_path`, each variant's `concat!(module_path!(), "::Ids::Save")`, so the path starts at the app's crate (`todo::Ids::Save`, or `todo::ui::Ids::Save` from a submodule) and resolves from an integration test when the enum is public there. `rust_path` stays the short `Ids::Save` that locator errors print. `IntoTestId::qualified_rust_path` hands the path to the annotation, which keeps it beside the id rather than in `TestIdRef`, whose fields are public, and the recorder writes it to `RawAnnotation::rust_path` (`None` for a string id; `#[serde(default)]` lets older trees read). Both trait methods have defaults, so impls written by hand still compile. `TestIdRef`'s own `IntoTestId` impl does not carry the qualified path.
- Named tasks have no `unsafe`. `TaskName::task` returns `impl NamedTask<Output = N::Output> + Send + 'static` in every feature set. Without `control` it is the future itself (same size, no wrapper, no pin projection), and `NamedTask::detail` and `external` are no-ops implemented for every future. With `control` it is `Named<N, F>`, declared through `pin-project-lite`, an optional dependency only that feature adds, and `Named` exists only then. Callers of `.detail(..)` or `.external()` bring `NamedTask` into scope. Calling them on a plain future rather than a `task` result compiles only without `control`. The featureless probe's dependencies stay `iced_core`, `icedwright-types` and the macros, which `probe-deps` checks.
- `TreeBuilder::window("Todo").child(role::Button, "Delete", |b| ..)` takes an empty name for an unnamed node. A content-named role given a name and no children gets an inner `text` with that name, as a real button has, so `get_by_text` behaves as it would in an app.

## Open questions

- Should the probe infer `Role::Button` for `semantic(button(...))` without `.role`? It cannot see that the content is a button, because `Element` is type-erased. Recommended: no, and no drop-in `icedwright_probe::widget::button(...)` either, because it would need `iced_widget`, which the probe must not depend on. Keep `semantic` explicit.
- Should `.name_with(|| format!(…))` exist so formatted names cost nothing in release? Recommended: yes, as a closure called only on `Ask`.
- Should inference treat a `Generic` whose only descendant is one `Text` as a probable button? Recommended: no. It would turn every padded label into a button and make strictness errors worse; the error message's annotation hint is the better fix.
- Should selector role names follow ARIA (`textbox`) or AccessKit (`text_input`)? Recommended: ARIA, because Playwright users already know them, with AccessKit names accepted as aliases by the parser.
- Is `Splitter` versus `Separator` worth two roles? Recommended: yes, because a focusable, draggable divider and a decorative rule need different audits.
