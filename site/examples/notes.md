---
title: notes
description: What the app demonstrates and which guides use it.
---

# notes

`notes` is a small networked notes app: a list of notes in a sidebar, a title field and a Markdown body, a reader that renders the body, and an autosave that runs once typing has stopped for 500 ms. It is shaped like a typical desktop client, so it is the example for everything that touches production code: annotations, typed test ids, named tasks and the app's own network trait. Its tests drive it against an in-memory server and never reach the network or the real clock.

```rust
--8<-- "notes/tests/autosave.rs:landing"
```

## How it is built

`notes::program(api, desktop, data_dir, locale)` builds the app from its services: a `NotesApi` for the server, a `Desktop` for opening links and picking files, a directory for drafts and a locale. `run()` hands it the reqwest client and the Linux desktop. Every button is an iced `button` wrapped in `semantic(..).role(role::Button)`, the view's test ids are the `notes::Ids` enum, and the three server calls are the named tasks `ListNotes`, `OpenNote` and `SaveNote`. `#[derive(Messages)]` on `notes::Message` gives the coverage runs their list of variants. Both traits carry `#[cfg_attr(test, mockall::automock)]`, so the app's own unit tests check the logic around each call with `MockNotesApi` and `MockDesktop`.

The tests' `common::harness()` boots the app on `notes::fake::Handle`, a server that records every call, and on a fake desktop built from `icedwright::fake::Calls`, with a fresh `TempDir` for drafts. It returns the harness with those services and derefs to it, so a test reads `ui.get_by_role(..)` as on a bare harness and `ui.server().calls()` for what the app sent.

## What the suites cover

| File | What it shows |
|---|---|
| `autosave.rs` | the debounce on the virtual clock, `advance`, the test macro with a fixture and a run matrix |
| `saving.rs` | holding, releasing, resolving and failing `SaveNote`; rules set before boot |
| `tasks.rs` | `hold_matching`, routes, `deny_unrouted`, `replace`, `next_held` and an unnamed task |
| `buttons.rs` | annotated buttons by role, and two buttons with one name told apart by their toolbar |
| `editing.rs` | the multiline body, layout from the real view, and a press refused as a double click |
| `reader.rs` | the clipboard and primary selection, a denied clipboard, a link opened through the desktop |
| `files.rs` | hovering and dropping files, and the picker on Wayland |
| `ime.rs` | composing Japanese through the input method |
| `boot.rs` | a draft restored at boot, and the same log in twenty harnesses |
| `windows.rs` | the About window under a dark system theme, and a drag request |
| `looks.rs` | visual snapshots of the reader across themes and scales, and the caret hidden |

Two details of the tree shape the tests. Each note row nests a `Link` inside a `ListItem` with the same bounds, so the two annotations merge and the outer role wins: tests click `role::ListItem`. And the status line appearing above the editor shifts it in its column, and iced matches child state by position, so the editor loses focus the first time the line appears; tests that need a focused body edit the title first, then `focus()` the body.

Copying from the reader with Ctrl+C is not tested, because iced-cube 0.0.18's selection area clears its selection on any key press carrying Ctrl, including the Ctrl key's own press.

The pages built on `notes` are [Adopting icedwright in an existing app](../guides/adopting-icedwright-in-an-existing-app.md), [Annotating your app](../guides/annotating-your-app.md), [Tasks and side effects](../guides/tasks-and-side-effects.md), [Time](../guides/time.md) and [Fakes](../reference/fakes.md).
