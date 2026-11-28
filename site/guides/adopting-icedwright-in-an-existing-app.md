---
title: Adopting icedwright in an existing app
description: The production changes a test suite needs, and how small each one is.
---

# Adopting icedwright in an existing app

A working iced 0.14 app needs one structural change before icedwright can test it: a function that builds the program from its dependencies, so a test can hand in fakes. Everything else on this page is optional and each step is a few lines, but every step except the first section changes production code, which is the app owner's decision rather than the test author's. The samples come from the `notes` example, a small networked notes app shaped like a typical desktop client.

## What works with no changes

Text inputs, text editors, text and scrollables are inferred from what iced already reports, so a test can fill a field, press Enter and expect text to appear against the app as it is. [Your first test](../first-test.md) does exactly that with the `todo` example. Buttons, checkboxes, sliders and other controls have no role until they are annotated, and the app's own network calls still run for real.

## Expose the program

Split `main` into a `program` function that takes the app's services and returns the iced builder, and a `run` that hands it the real ones:

```rust
--8<-- "notes/src/lib.rs:program"
```

The app becomes a library crate with a thin `main.rs`, so tests in `tests/` can call `notes::program(..)` with fakes. The release binary is unchanged: `run` builds the same program it built before.

## Put the network behind your own trait

icedwright can hold, answer and fail a named task, but it does not stop a real HTTP request inside one. Your trait does. `notes` sends every server call through `NotesApi`, which the app takes as a `Box<dyn NotesApi>`:

```rust
--8<-- "notes/src/api.rs:api-trait"
```

Production holds the real client in `HttpNotesApi`. Each method returns a future that owns what it needs, so the app can wrap it in a named task. The `#[cfg_attr(test, mockall::automock)]` line generates `MockNotesApi` for the app's own unit tests only, never for the release build, and those tests check the logic around a call without a UI:

```rust
--8<-- "notes/src/app.rs:mock-api"
```

End-to-end tests use a hand-written fake instead, `notes::fake::Handle`, an in-memory server that records every call so a test can read what the app sent. The test side builds the program from it:

```rust
--8<-- "notes/tests/common/mod.rs:services"
```

The production changes are the trait, the boxed dependency, `mockall` as a dev-dependency, and the fake module if you keep it in the app crate, as `notes` does because the same fake doubles as an offline demo server. [Tasks and side effects](tasks-and-side-effects.md) shows the test side.

## Add the probe

```toml
[dependencies]
icedwright-probe = "0.1"

[dev-dependencies]
icedwright = "0.0"
icedwright-probe = { version = "0.1", features = ["semantics"] }
```

Without features the probe is a pass-through, so a release build gains `iced_core` (already in your graph through iced), `icedwright-types` and a proc-macro crate that runs only at compile time. [Annotating your app](annotating-your-app.md) lists what each feature adds.

## Annotate what inference misses

Wrap each control a test needs in `semantic(..)` with a role and a name. In `notes` the Save button also says when it is disabled:

```rust
--8<-- "notes/src/view.rs:save-button"
```

In a release build `semantic(el)` converts back into `el` and the setters do nothing.

## Add test ids where names repeat

`#[derive(TestId)]` on an enum gives the view and the tests one spelling the compiler checks:

```rust
--8<-- "notes/src/app.rs:ids"
```

Use a plain string for an id built at run time, such as a row's database key. Where a name repeats only because the same control sits in several places, a scoped locator (`ui.locate(toolbar()).get_by_role(role::Button).name("Bold")`) is often better than an id, because it reads the way a person describes the control.

## Name the tasks a test needs to control

Declare names next to the code that starts the work, with `task_name!`:

```rust
--8<-- "notes/src/api.rs:task-names"
```

`SaveNote::task(future)` is the one way to start a named task. The name's string comes from `module_path!()` and the identifier (`notes::api::SaveNote`), so two names never clash:

```rust
--8<-- "notes/src/app.rs:start-save"
```

A test's `ui.tasks().resolve::<SaveNote>(value)` accepts only a `Result<Note, ApiError>`, and `fail::<SaveNote>(error)` only an `ApiError`. Without the `control` feature, which only the harness turns on, `SaveNote::task(f)` delegates `poll` and nothing more.

## Keep time out of the app

The harness runs the app on a paused tokio clock, so a tokio timer moves with virtual time. `notes` waits out its autosave debounce with one:

```rust
--8<-- "notes/src/debounce.rs:wait"
```

`std::time::Instant::now()` in app code reads the real clock and cannot be intercepted. Read time from the instants iced hands to redraws and `window::frames()`, from a tokio timer, or from `icedwright_probe::time::now()`, which reads the harness's virtual clock under a test and the real one otherwise. To keep real-clock reads out, list `std::time::Instant::now` and `std::time::SystemTime::now` in the app's `clippy.toml` under `disallowed-methods`, as this workspace does along with `tokio::time::sleep`, and mark each legitimate tokio timer with `#[expect(clippy::disallowed_methods, reason = "..")]`. The app must also use iced's `tokio` feature in tests; a `smol` build is refused before boot.

## What you end up with

| Change | File it touches | Cost in a release build |
|---|---|---|
| `program(deps)` and `run` | `lib.rs`, `main.rs` | none |
| the app's own network trait | the API module and its call sites | one boxed trait object |
| `mockall::automock` on that trait | the trait definition | none, it is `cfg(test)` |
| `icedwright-probe` | `Cargo.toml` | `icedwright-types` and a compile-time macro crate |
| `semantic(..)` annotations | the view | none, they convert back into the widget |
| `#[derive(TestId)]` | one enum | a small `TestId` impl |
| `task_name!` and `Name::task(..)` | where tasks start | a wrapper future that delegates `poll` |
| `#[derive(Messages)]`, optional | the message enum | a static table of variant names |
| tokio timers instead of `Instant::now()` | wherever the app reads time | none |
