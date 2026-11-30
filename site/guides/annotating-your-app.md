---
title: Annotating your app
description: "`semantic(...)`, `#[derive(TestId)]`, the probe's features and their release cost."
---

# Annotating your app

One `semantic(..)` call around a widget gives it a role, a name and states that iced 0.14 does not report, and in a release build that call compiles back to the widget itself. The annotations come from `icedwright-probe`, the one icedwright crate your app links, whose run-time dependencies without features are `iced_core` and `icedwright-types`.

iced reports little through its operations. A text input and a text editor say they are focusable, text says what it shows and a scrollable says where it is scrolled. A plain `button` reports a container (`iced_widget` 0.14.2 `button.rs:264`), and checkboxes, radios, togglers, sliders, pick lists and canvases report nothing that names them. So `get_by_role(role::Button).name("Save")` finds no plain iced button, and the error says why: "Built-in iced buttons report as containers; annotate with semantic(...).role(role::Button)". There is no drop-in `icedwright_probe::widget::button(..)`, because the probe would have to depend on `iced_widget`. iced-cube components report their own roles, names and states when iced-cube's `icedwright` feature is on; turn it on in your dev-dependencies, as the `cube` example does, and wrap a component in `semantic(..)` only to add what it cannot know, such as a name or a test id. An app annotation may also narrow a component's role at the same bounds, such as a toggle button or a tab made from an iced-cube button, or a search box from its input, and the two stay one node. Any other role over a component's is a node of its own, so the tree has both.

## A role, a name and states

The Save button in the `notes` example is an iced `button` wrapped in `semantic`:

```rust
--8<-- "notes/src/view.rs:save-button"
```

`semantic(el)` returns a `Semantic` value that converts into an `Element`. Anything that converts into an `Element` also has `.semantic()` through the `SemanticExt` trait, for long builder chains. `test_id(el, id)` wraps an element with only a test id.

The role comes first and only once. `.role(role::Button)` moves the annotation from `AnyRole` to that role type, and a second `.role(..)` does not compile. States that need a capability compile only for roles that have it, so `.checked(..)` on a button is a type error (see [What the compiler checks](what-the-compiler-checks.md)).

Setters every role accepts: `name`, `description`, `tooltip`, `test_id`, `kind`, `component`, `prop`, `text_size`, `click_clock`, `caret_clock`, `disabled`, `current`, `busy`, `hidden`, `modal`, `required`, `invalid`, `readonly` and `position`. Setters gated by capability: `checked` (`Checkable`), `pressed` (`Pressable`), `expanded` (`Expandable`), `selected` (selectable items), `level` (headings and other levelled roles), `value` (`HasValue`), `range` and `step` (`RangeValue`, for sliders), and `placeholder` and `multiline` (`Editable`). `checked` takes anything that converts into `Checked`, which has a mixed state as well as on and off.

## Relations between nodes

A label elsewhere in the view names a field through a `Key`. The title field in `notes` keys its label and points at it:

```rust
--8<-- "notes/src/view.rs:title-field"
```

`key` gives a node its key, and `labelled_by`, `label_for`, `described_by`, `controls` and `owns` refer to other keys. `Key::unique()` returns a key no other call returns; keep it in widget state so it survives frames.

## Typed test ids

Where names repeat or change with the content, a test id is steadier. Derive `TestId` on an enum in the app and use the same values in the view and in the tests:

```rust
--8<-- "notes/src/app.rs:ids"
```

The view writes `.test_id(Ids::Save)` and a test reads `h.get_by_test_id(Ids::Save)`, so a misspelt variant does not compile. Unit variants become their name in kebab case (`DropZone` is `"drop-zone"`), `#[test_id("delete-{0}")]` sets the string or a format string over the fields, and two variants may not share a string. Both sides accept anything that implements `IntoTestId`: a `TestId` value, or a plain string for an id built at run time. The tree carries a `TestIdRef`, the string plus the Rust path of the variant it came from, which error messages and the recorder print. The derive is `derive_test_id` in `icedwright-probe-macros`, reached through the probe.

## Message coverage

`#[derive(Messages)]` on the message enum adds a table of its variants and a `match` from each value to its index, and nothing else, so it goes in production code without `cfg_attr(test)`. The `Messages` trait it implements lives in `icedwright-types` and has `variants()`, `variant()` and `variant_index()`. Each variant is a `VariantPath`: `VariantPath::new` for a static name, `VariantPath::nested` for `Editor::Bold` under `#[messages(nested)]`, `as_str` for the joined path and `segments` for its parts. The derive is `derive_messages`. [Exploring and coverage](exploring-and-coverage.md) shows what reads it.

## Features and what they cost

```toml
[dependencies]
icedwright-probe = "0.1"

[dev-dependencies]
icedwright = "0.0"
icedwright-probe = { version = "0.1", features = ["semantics"] }
```

Cargo's resolver turns dev-dependency features on only for tests, so a release build has the featureless probe. In it, `semantic(el)` converts back into `el`, every setter does nothing and `SaveNote::task(future)` only delegates `poll`.

| Feature | Adds | Turn on from |
|---|---|---|
| none | pass-through annotations and task names | `[dependencies]` |
| `semantics` | annotations reach the recorder; adds `icedwright-protocol` | `[dev-dependencies]` |
| `control` | a harness can hold, answer and fail named tasks | the harness turns it on |
| `remote` | the endpoint another process drives, with `semantics` and `control` | a feature of your own, see [Driving a running app](driving-a-running-app.md) |
| `remote-in-release` | lets the endpoint open in a release build | never in a build you ship |

## For widget authors

A widget with its own `operate` describes itself by building an `Annotation` with `Annotation::new()`, setting it like `semantic`, and calling `report(operation, bounds, || annotation)` before it traverses its children. `report` first sends an `Ask` through `Operation::custom` and builds the annotation only when a recorder answers, so every other operation costs one ignored call. `component("my_crate::tree")` marks a library's annotation, so an app's annotation at the same bounds wins. A widget that counts clicks on `icedwright_probe::time::now()` says so with `.click_clock(ClickClock::Probe)`, which lets a harness time its double clicks; `ClickClock::Iced` is iced's real-clock counter. `CaretClock` says the same of a blinking caret, and `cursor_seen` takes a `CursorSeen` reading for the actionability check.

The rest of the `semantics` surface is what the harness itself uses: `RawRecorder` is the operation that collects a window's annotations, `WindowMarker` and `OverlayMarker` start a window and an overlay layer, and `HitProbe` reports a `LayerCursor` for each layer. The probe re-exports `Role`, the `role` module of role types, `Checked`, `TaskName`, `NamedTask`, `Fallible`, `Named` and `task_name!`, which [Tasks and side effects](tasks-and-side-effects.md) covers.
