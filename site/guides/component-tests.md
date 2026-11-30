---
title: Component tests
description: Test one widget or view on its own with Mount.
---

# Component tests

`Mount` puts one view function on screen with its props and no app around it, inside an ordinary harness, so locators, actions, `expect` and the typed message log work as they do in a test of a whole app. The `cube` example mounts iced-cube's document tabs on their own and checks that a click on a tab sends `Event::Activate(11)`:

```rust
--8<-- "cube/tests/mount.rs:mount-from-fn"
```

The test needs these imports:

```rust
--8<-- "cube/tests/mount.rs:mount-imports"
```

A mounted view is found by role exactly as an app is. The `cube` example's tests turn on iced-cube's `icedwright` feature, so the strip reports itself as a tab list and each document as a tab; the test wraps it in `semantic(..)` only to give the strip a name. It clicks the top copy of the label rather than the tab: iced-cube 0.0.23's tab reports no enabled state, and at the tab's middle the pointer probe finds no pointer cursor, so a click on the tab is refused as not enabled. Without that feature an iced-cube component reports what plain iced widgets do, and a mount needs the annotations an app would add.

## Props and messages

The props are the mounted program's state, and the view borrows them. `Mount::new(props, view)` clones the props for each boot, so `Props` must be `Clone`; `Mount::from_fn(make, view)` builds them from a function instead, for props that cannot be cloned, such as the tabs' state above. The view is typed on the component's own message, and every message it produces is logged with that type, so `m.expect_messages().to_contain(..)` and `m.messages()` compare real values, not strings.

By default a message is only logged. `on_message(|props, message| ..)` says what the parent would do with it, which for most iced-cube components is calling the state's `update`. Without it the props never change and the component stays where it started. A closure over another message type does not compile:

```rust
--8<-- "icedwright/tests/compile_fail/mount_wrong_message.rs"
```

```text
--8<-- "icedwright/tests/compile_fail/mount_wrong_message.stderr"
```

`set_props(|props| ..)` changes the props from outside, as a parent would between frames, and settles so the next tree shows the change. A select mounted over a plain value shows both directions:

```rust
--8<-- "cube/tests/mount.rs:mount-new"
```

## What the mount is

`Mount` derefs to `Harness<MountProgram<Props, M>>`, and has no method whose name a `Harness` method uses, so anything in the [Harness reference](../reference/harness.md) works on it: `advance`, `tasks()`, `to_match_image`, or an audit run on `&mut *m`. `MountProgram` is the program it runs; its `update` hands each message to the `on_message` closure. `with_config(config)` mounts again from fresh props with another `HarnessConfig`, for a size or theme, and `into_harness()` hands the harness over for calls that consume it, such as `finish`. A `Mount` that is built and never used is a warning, which the workspace denies.

The view is drawn directly as the window's content, not inside a container sized to it, with `iced::Theme` and iced's own renderer. A component that needs tasks from its parent (a lazy tree loading children, say) gets none, because the mount's `update` returns no task; test that behaviour in the app instead, as the `cube` example's tree tests do.

The [cube example](../examples/cube.md) holds the three mounts on this page, and [Snapshots](snapshots.md) works the same way on a mounted view.
