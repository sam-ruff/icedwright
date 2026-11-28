---
title: Roles and states
description: Every role type, its Role variant and capabilities, ARIA and AccessKit names, state names, and what inference sees.
---

# Roles and states

Each role is a zero-sized type in `icedwright::role` (`role::Button`, `role::CheckBox`) for typed locators, and a variant of the runtime `Role` enum for trees, YAML and selector strings. The role type carries capability traits, which decide at compile time which actions and matchers a handle offers. The tables on this page are generated from `Role::ALL`, `Capabilities::NAMED` and `yaml::STATE_NAMES` by `cargo xtask gen-docs`, so they list exactly what the code knows.

## Every role

The selector name is what `role=` takes and what YAML snapshots print. `Role::from_selector_name` reads it; `Role::from_accesskit_name` and `FromStr` also accept the AccessKit name (and `MultilineTextInput` for a text box). `Role::selector_name()`, `aria_name()`, `accesskit_name()` and `type_name()` give each form, and `Role::capabilities()` and `is_click_target()` the last two columns. A click target is a role whose press does not depend on where it lands, so the harness may move a press inside it to keep two clicks apart.

<!-- generated:roles:start -->
| Role type | Selector | ARIA | AccessKit | Capabilities | Click target |
|---|---|---|---|---|---|
| `Window` | `window` | | `Window` | | |
| `Generic` | `generic` | `generic` | `GenericContainer` | | |
| `Group` | `group` | `group` | `Group` | | |
| `Region` | `region` | `region` | `Region` | | |
| `Navigation` | `navigation` | `navigation` | `Navigation` | | |
| `Toolbar` | `toolbar` | `toolbar` | `Toolbar` | | |
| `Text` | `text` | | `Label` | | |
| `Paragraph` | `paragraph` | `paragraph` | `Paragraph` | | |
| `Heading` | `heading` | `heading` | `Heading` | `Leveled` | |
| `Image` | `img` | `img` | `Image` | | |
| `Link` | `link` | `link` | `Link` | | yes |
| `Button` | `button` | `button` | `Button` | `Expandable` | yes |
| `ToggleButton` | `togglebutton` | `button` | `ToggleButton` | `Pressable` | yes |
| `CheckBox` | `checkbox` | `checkbox` | `CheckBox` | `Checkable` | |
| `RadioButton` | `radio` | `radio` | `RadioButton` | `Checkable` | |
| `RadioGroup` | `radiogroup` | `radiogroup` | `RadioGroup` | `Selectable` | |
| `Switch` | `switch` | `switch` | `Switch` | `Checkable` | |
| `TextBox` | `textbox` | `textbox` | `TextInput` | `Editable`, `HasValue` | |
| `SearchBox` | `searchbox` | `searchbox` | `SearchInput` | `Editable`, `HasValue` | |
| `PasswordInput` | `password` | | `PasswordInput` | `Editable`, `HasValue` | |
| `ComboBox` | `combobox` | `combobox` | `ComboBox` | `Editable`, `Selectable`, `Expandable`, `HasValue` | |
| `ListBox` | `listbox` | `listbox` | `ListBox` | `Selectable` | |
| `ListOption` | `option` | `option` | `ListBoxOption` | `SelectableItem` | yes |
| `Slider` | `slider` | `slider` | `Slider` | `RangeValue`, `HasValue` | |
| `SpinButton` | `spinbutton` | `spinbutton` | `SpinButton` | `Editable`, `RangeValue`, `HasValue` | |
| `ProgressIndicator` | `progressbar` | `progressbar` | `ProgressIndicator` | `HasValue` | |
| `ScrollView` | `scrollview` | | `ScrollView` | | |
| `Splitter` | `separator` | `separator` | `Splitter` | `RangeValue`, `HasValue` | |
| `Separator` | `separator-static` | `separator` | `GenericContainer` | | |
| `Scrim` | `scrim` | | `GenericContainer` | | |
| `List` | `list` | `list` | `List` | | |
| `ListItem` | `listitem` | `listitem` | `ListItem` | `SelectableItem`, `Leveled` | yes |
| `Tree` | `tree` | `tree` | `Tree` | | |
| `TreeItem` | `treeitem` | `treeitem` | `TreeItem` | `Checkable`, `Expandable`, `SelectableItem`, `Leveled` | yes |
| `Table` | `table` | `table` | `Table` | | |
| `Grid` | `grid` | `grid` | `Grid` | | |
| `Row` | `row` | `row` | `Row` | `Expandable`, `SelectableItem`, `Leveled` | yes |
| `Cell` | `cell` | `cell` | `Cell` | `SelectableItem` | yes |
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
| `Canvas` | `canvas` | | `Canvas` | | |
| `Unknown` | `unknown` | | `Unknown` | | |
<!-- generated:roles:end -->

`Unknown` is a role this version does not know, or one nothing could give. `Role::is_interactive()` is true for click targets and for any role with a capability a person acts through; a heading's level or a progress bar's value alone does not count. Audits use it.

## Capabilities

Each capability is a sealed trait, so only icedwright's own role types implement it. Gated methods carry a method-level `where R: Checkable` and so on, and calling one on the wrong role is error E0277 with the trait's own message, as [What the compiler checks](../guides/what-the-compiler-checks.md) shows. The middle column is each trait's own doc comment.

<!-- generated:capabilities:start -->
| Trait | What it is for | Roles |
|---|---|---|
| `Checkable` | Roles that have a checked state: `check`, `uncheck`, `set_checked`, `to_be_checked`. | `CheckBox`, `RadioButton`, `Switch`, `TreeItem`, `MenuItemCheckBox`, `MenuItemRadio` |
| `Editable` | Roles whose text can be typed into: `fill`, `clear`, `press_sequentially`, `to_be_editable`. | `TextBox`, `SearchBox`, `PasswordInput`, `ComboBox`, `SpinButton` |
| `Selectable` | Roles that own a set of options to pick from: `select_option`. | `RadioGroup`, `ComboBox`, `ListBox`, `TabList` |
| `Expandable` | Roles that open and close: `expand`, `collapse`, `to_be_expanded`. | `Button`, `ComboBox`, `TreeItem`, `Row`, `MenuItem` |
| `RangeValue` | Roles with a numeric value in a range: `set_value`. | `Slider`, `SpinButton`, `Splitter` |
| `Pressable` | Toggle buttons, which report whether they are pressed: `to_be_pressed`. | `ToggleButton` |
| `HasValue` | Roles that have a value to read: `to_have_value`. | `TextBox`, `SearchBox`, `PasswordInput`, `ComboBox`, `Slider`, `SpinButton`, `ProgressIndicator`, `Splitter` |
| `SelectableItem` | Items inside a list, tree, table or tab list that can be selected: `select`, `to_be_selected`. | `ListOption`, `ListItem`, `TreeItem`, `Row`, `Cell`, `Tab` |
| `Leveled` | Roles with a nesting level: `to_have_level`. | `Heading`, `ListItem`, `TreeItem`, `Row` |
<!-- generated:capabilities:end -->

`Editable` and `RangeValue` both imply `HasValue`. Locator filters follow the same traits: `.checked(..)` needs `Checkable`, `.expanded(..)` `Expandable`, `.pressed(..)` `Pressable`, `.selected(..)` `SelectableItem` and `.level(..)` `Leveled`. `click`, `hover`, `focus` and the visibility and text matchers work on every role. `RoleKind` is implemented by every role type and by `AnyRole`; `RoleType` only by concrete roles, and `Untyped` only by `AnyRole`, which is what `into_role` is gated on. At run time the same set is a `Capabilities` value, with `contains`, `union`, `is_empty` and `names`. `RoleMismatch` says which role was expected and which found, and `ParseRoleError` carries the unknown name and its `suggestions`.

## States

A node's states are `Option`s: `None` means no source could say, and a locator or matcher that asks for an unknown state never treats it as false; the failure says it was unknown. The names below are used by selectors (`[checked=false]`), YAML and templates, in the order the YAML writer prints them, and each meaning is the doc comment on its `StateName` variant.

<!-- generated:states:start -->
| State | Meaning |
|---|---|
| `disabled` | The node takes no input. |
| `readonly` | The node shows a value that cannot be changed. |
| `checked` | Checked, unchecked or mixed. |
| `pressed` | A toggle button is pressed. |
| `expanded` | The node's content or popup is shown. |
| `selected` | An item is selected in its container. |
| `focused` | The node has keyboard focus. |
| `current` | The current item in a set, such as the open page in a sidebar. |
| `busy` | The node is loading or updating. |
| `required` | A form control must be filled in. |
| `invalid` | A form control's value is rejected. |
| `multiline` | A text box takes more than one line. |
| `multiselectable` | A container allows more than one selected item. |
| `modal` | Everything outside the node is inert while it is shown. |
| `focusable` | The node can take keyboard focus. |
| `hidden` | The node is not shown. |
| `offscreen` | The node has size but is clipped out of view. |
| `inert` | The node is outside the topmost modal. |
<!-- generated:states:end -->

Most states are known only when an annotation sets them. Inference also reports `focused` for text inputs and `multiline` for `text_editor`. `modal` and `focusable` are always known, and `hidden`, `offscreen` and `inert` are always derived from the tree's geometry and layers.

`StateValue` is `Bool(..)` or `Mixed`, with `as_bool()` and `as_checked()`; `Checked` is `True`, `False` or `Mixed` and converts from `bool`. `StateName::ALL` lists every state and `StateName::name()` gives the string form. A misspelt name fails with `ParseStateError`, which suggests close names, and a bad value with `ParseStateValueError`. `CursorSeen` is what the probe saw of the pointer for a node on its last frame: `Available`, `Levitating` under a higher stack layer, or `Unavailable` under an overlay.

## What inference sees

Without annotations, a node's role comes from what the iced 0.14 widget reports through `operate`, and that is little:

| Widget | Inferred as |
|---|---|
| `text` | `Text`, named by its content |
| `text_input` | `TextBox` with its focus state and its visible text; unnamed, and its placeholder is read only while the value is empty |
| `text_editor` | `TextBox` with `multiline` and focus; no content |
| `scrollable` | `ScrollView` with its offsets |
| `container` | `Generic`, kept when it has an id |
| `button` | `Generic`, the same as a container |
| `checkbox` | `Text` covering the whole checkbox, with no checked state |
| `column`, `row`, `stack`, `tooltip` and other layouts | ignored `Generic` |
| `radio`, `toggler`, `slider`, `pick_list`, `combo_box`, `progress_bar`, `image`, `svg`, `canvas`, `rich_text` | nothing |

Overlays report nothing either, so pick list menus and tooltip bubbles are not in the tree. A disabled plain button looks the same as an enabled one, so `disabled` is unknown on every inferred node. The upstream change `role-reports` on the [Status](../status.md) page would let iced report these itself.

## The semantic tree

`icedwright-semantics` holds the tree these roles live in. A live app records a raw tree of operation calls and annotations, `record` captures it and `collect` records and infers in one step (both behind the crate's `collect` feature, which the harness turns on), and `infer` fuses a raw tree into a `SemanticTree`. `named_from_content` says which roles take their name from their content.

A `SemanticTree` holds every window's nodes. Each `Node` (also called `SemanticNode`) has a `NodeId` valid only in its own tree, a `NodePath` of `Segment`s that names it across snapshots, its `Role`, name and `NameSource` (annotation, labelled-by, label-for, content, tooltip, placeholder or text), an optional `Value` (text, or a number with its range), `States` with a `StateSource` per state (annotation, component, inferred or derived), `Relations` (labelled by, described by, controls, owns), `SetInfo` (level, position and set size), a `Kind` saying what reported it (an `OperationKind` for inferred nodes), a `SourceSet` of the sources that contributed, its bounds and visible bounds, a `Scroll` state and its `ScrollAncestor`s, optional `TextGeometry` carets, its `Layer` (base or an overlay depth), its `WindowId` and, when it has one, its iced `WidgetId`.

`TreeWarning` lists what went wrong while building: an unresolved or duplicate key, an `owns` cycle, two annotations at equal bounds naming different roles (the outer one wins), a level of 0, a malformed test id or an unknown role name. `diff(before, after)` compares two trees by path as a `TreeDiff` of `NodeChange`s. `Error` is the crate's error type.

`TreeBuilder` builds trees by hand for pure tests, one `NodeBuilder` at a time: `TreeBuilder::window("Todo").child(role::Button, "Delete", |b| ..)`. Its builder methods are gated by the same capabilities, so a heading cannot be given a value. [Snapshots](snapshots.md) has the YAML form of the tree.
