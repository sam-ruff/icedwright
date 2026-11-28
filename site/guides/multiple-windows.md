---
title: Multiple windows
description: Finding, focusing and closing windows, and per-window scale factors.
---

# Multiple windows

A harness runs every window an iced daemon opens, and a locator searches all of them unless you scope it to one. `h.wait_for_window(|info| info.title == "Preferences")` waits, in virtual time, for a window whose `WindowInfo` matches and returns its `window::Id`; `h.window(id)?` then gives a `WindowRef` whose `get_by_role`, `get_by_text`, `get_by_test_id` and `locate` only look inside that window. The samples on this page come from the `windows` example, a daemon with a main window and a Preferences window.

```rust
--8<-- "windows/tests/windows.rs:open-and-scope"
```

`main_window()` is the oldest open window, `windows()` lists the open ones in order and `focused()` returns the focused one. `h.expect_windows()` asserts on the set with retries: `to_have_count`, and through `.window(id)` the title and theme mode of one window.

But the harness has no real window manager. Windows have no stacking order beyond focus, positions are only what the app or a test set, and a request that has no headless meaning, such as dragging a window, is recorded rather than carried out.

## Focus and the keyboard

Each window keeps its own focused widget, as it would on a desktop. Keyboard input from `h.keyboard()` goes to the focused window, and `WindowRef::focus` moves focus between windows the way clicking a window's title bar would.

```rust
--8<-- "windows/tests/windows.rs:focus"
```

Opening a window focuses it, and when the focused window closes, focus moves to the most recently opened window left.

## Closing

`request_close` sends the close request a user's click on the title bar would send. An `iced::application` exits when its last window closes; a daemon decides for itself, and the `windows` example's daemon exits only once both windows are gone, which `has_exited()` reports.

```rust
--8<-- "windows/tests/windows.rs:close"
```

An id kept after its window closed fails with `HarnessError::NoSuchWindow`, which is why `window(id)`, `info` and `requests` return a `Result`.

## Sizes and scale factors

`resize` changes a window's logical size as a user dragging its border would, refused for a window that is not resizable and clamped to its limits; `force_size` ignores both, as a tiling window manager would. `set_scale_factor` changes one window's scale factor, as moving it to another monitor would. Logical bounds in the tree stay the same, and the rendered `Frame` grows in physical pixels.

```rust
--8<-- "windows/tests/theme.rs:scale-factor"
```

The system scale factor for every window is `HarnessConfig::scale_factor`; [Sizes, scale factors and themes](sizes-scale-factors-and-themes.md) runs a test at several.

## Themes per window

A window whose `theme` returns `None` follows the system theme, which a test changes with `set_system_theme`. One that returns a theme keeps it. `to_have_theme_mode` checks what each window drew with.

```rust
--8<-- "windows/tests/theme.rs:theme-per-window"
```

## What the app asked the platform for

Requests with no headless meaning (dragging or drag-resizing a window, showing the system menu, asking for the user's attention, setting the icon) are recorded as `WindowRequest` values on the window, in order. The `notes` example has a custom title bar whose drag area asks the platform to move the window:

```rust
--8<-- "notes/tests/windows.rs:drag-request"
```

[Fakes](../reference/fakes.md) lists every `WindowRequest`, and [Harness](../reference/harness.md) every `WindowRef` method, including `move_to` and the file-drop methods `hover_files`, `leave_files` and `drop_files`.
