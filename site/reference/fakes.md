---
title: Fakes
description: "`FakeClipboard`, `WindowRequest`, files, theme, IME, `Platform`, `fake::Calls`."
---

# Fakes

The harness answers every system service iced reaches through its runtime (the clipboard, window requests, dropped files, the system theme and the input method) from fakes it owns, so no test touches the desktop it runs on. Services the app reaches through its own traits, such as a server, get a test-side fake built from `icedwright::fake::Calls`. Full signatures are on [docs.rs](https://docs.rs/icedwright).

## Clipboard

`FakeClipboard` keeps the standard clipboard and the primary selection apart, as X11 and Wayland do. Every widget update and every `clipboard` task uses it. Reach it with `ui.clipboard()`, or start from one with `HarnessConfig::clipboard(FakeClipboard::with_text(..))`.

| Method | Effect |
|---|---|
| `with_text(text)` | a clipboard already holding `text` |
| `text()`, `primary()` | what the standard clipboard and the primary selection hold |
| `set_text(text)`, `set_primary(text)` | write them, as another app would |
| `clear()` | empties both |
| `deny(true)` | reads return nothing and writes are dropped, as in a sandboxed session |
| `writes()` | every write in order, denied ones included |

Each `ClipboardWrite` has the `kind` (standard or primary), the `contents`, the virtual instant `at`, who wrote it in `by`, and whether it was `denied`. A `Writer` is `Widget(window)` for a widget during `update`, `Task(id)` for a `clipboard::write` task, or `Test`.

```rust
--8<-- "notes/tests/reader.rs:clipboard"
```

`ui.expect_clipboard()` retries `to_have_text`, `to_have_primary_text` and `to_be_empty`.

## Windows

Window requests with no headless meaning are recorded instead of carried out, and `ui.main_window()?.requests()?` returns them as `WindowRequest` values: `Drag`, `DragResize(direction)`, `ShowSystemMenu`, `RequestUserAttention(..)`, `SetIcon`, `MousePassthrough(on)` and `AutomaticTabbing(on)`. iced's `Direction` and `UserAttention` have no `PartialEq`, so two requests compare by their `Debug` names. Opening, focusing, resizing and closing windows are real operations on the harness's windows; [Multiple windows](../guides/multiple-windows.md) covers them.

## Files

`WindowRef::hover_files(paths)`, `leave_files()` and `drop_files(paths)` send winit's file events to a window, and `Handle::drop_files(paths)` moves the pointer over a widget first:

```rust
--8<-- "notes/tests/files.rs:drop-files"
```

`Platform` says which desktop the fake is. The default, `Platform::X11`, delivers drops; `Platform::Wayland`, set with `HarnessConfig::platform`, refuses them as winit does there, so a test can check the app's other way in:

```rust
--8<-- "notes/tests/files.rs:wayland"
```

## Theme

`HarnessConfig::system_theme(mode)` sets the system theme at boot and `ui.set_system_theme(mode)` changes it while the app runs, broadcasting the change and settling. `ui.expect_windows().to_have_theme_mode(mode)` reads what each window chose. [Sizes, scale factors and themes](../guides/sizes-scale-factors-and-themes.md) runs one test in both.

## Input method

`ui.ime()` drives the input method of the focused window: `open()`, `preedit(text, cursor)`, `commit(text)`, `close()`, and `compose(steps, result)` for a whole composition. `requested()` returns what the focused widget last asked of the input method, including where it wants the candidate window. `fill` commits its whole text through the input method when the field has enabled one, and types key by key when the window's request is `Disabled`. There is no fake for an input method that refuses to enable yet.

## Your own services

`fake::Calls<Req, Resp>` records the requests a fake receives and answers them. `Calls::new(name)` has no answer; `reply_with(|request| ..)` adds one. `call(request)` records and answers at once, and returns `Unanswered` (naming the fake and the request) when no closure was given. `call_async::<N>(request)` answers through a task named `N`, so the test can hold, resolve or fail it like any named task, and such tasks are exempt from `deny_unrouted`; unheld with no answer, the step fails with "fake .. had no answer for ..". `calls()` returns every request so far. Clones share one record, so the test keeps one and the app's fake holds the other:

```rust
--8<-- "notes/tests/common/mod.rs:fake-desktop"
```

[Tasks and side effects](../guides/tasks-and-side-effects.md) shows the test that reads it.
