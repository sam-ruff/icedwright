---
title: windows
description: What the app demonstrates and which guides use it.
---

# windows

`examples/windows` is an `iced::daemon` with two windows: a main window with a name field, a Preferences button and a Reset button, and a Preferences window with a dark-mode switch, a display name field and a Close button. Its tests are the reference for [Multiple windows](../guides/multiple-windows.md): opening a second window and waiting for it, scoping locators to one window, focus that each window keeps for itself, closing windows one at a time, and a theme and scale factor per window. Every control is annotated with `semantic(..)`, and the fields and switch carry test ids from `#[derive(TestId)] enum Ids`.

Run it with `cargo run -p examples-windows`, and its tests with `cargo nextest run -p examples-windows`.

## A layout that reflows

The main window lays its panels side by side from 600 logical pixels wide and stacks them below that, through iced's `responsive`. The test resizes the window across that width and reads each node's bounds from the semantic tree.

```rust
--8<-- "windows/tests/windows.rs:resize"
```

## A modal confirmation

Reset opens a confirmation drawn in a `stack` over the main window, behind an `opaque` scrim annotated with `role::Scrim`, and the dialog itself is annotated `.modal(true)`. While it shows, everything outside the dialog is inert, so a click on Preferences fails with an error saying what it is behind, and only the dialog's own buttons can be clicked.

```rust
--8<-- "windows/tests/modal.rs:modal"
```

The harness in these tests is built with `Draw::EveryFrame`, so a window that fails to draw fails the step that opened it; [Harness](../reference/harness.md) shows that builder.
