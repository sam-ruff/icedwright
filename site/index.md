---
title: Introduction
description: What icedwright is, a test in ten lines, and the Cargo.toml lines it needs.
---

# Introduction

icedwright tests iced 0.14 applications the way Playwright tests web pages. A test finds the Save button by its role and name, clicks it once it is visible and enabled, and waits for "Saved" to appear, while the app's tasks run on a virtual clock. The example notes app saves after half a second without typing, and its tests check that save without waiting half a second.

```rust
--8<-- "notes/tests/autosave.rs:landing"
```

Tests are plain `#[test]` functions. `h.get_by_role(role::Button).name("Save")` gives a handle on a widget in the running app, and its role decides at compile time what you can do with it: a button can be clicked, not filled. Each action blocks until it is done, and `expect` retries in virtual time. Test ids are an enum your app derives with `#[derive(TestId)]`, so a misspelt id does not compile.

icedwright is early. It runs on iced 0.14 only, it is tested on Linux first, and the API will change before 1.0. iced reports little about its own widgets, so a plain iced button has no button role until you wrap it in `semantic(..).role(role::Button)`, and a few behaviours wait on changes to iced itself. The [Status](status.md) page says what works today.

## Install

```toml
[dependencies]
icedwright-probe = "0.1"

[dev-dependencies]
icedwright = "0.0"
icedwright-probe = { version = "0.1", features = ["semantics"] }
```

The probe goes in your app for its annotations, and without features it is a pass-through. Turning on `semantics` only in dev-dependencies keeps the annotations out of release builds. If you only use the widgets icedwright can infer, `cargo add --dev icedwright` is enough.

## What it adds to iced_test

`iced_test` finds widgets by exact text or id and leaves you to feed messages back into `update` by hand. icedwright runs the whole program (`update`, tasks, subscriptions and redraws) and gives widgets a role and a name, inferred from what iced already reports or set with a one-line annotation where it reports too little.

| | iced_test 0.14 | icedwright |
|---|---|---|
| Find a widget | text, `widget::Id`, point or closure | role, name, label, placeholder, tooltip, test id, scoped and filtered |
| Tasks | not run by the simulator | run on the harness's executor, and named tasks held, failed or reordered on request |
| Time | real | virtual, moved forward only when the app is idle |
| Assertions | one look at one frame | retried until they pass or time runs out |
| When a test fails | an error | what was expected, what was found, the nearest match, a screenshot and a trace |

## Where to go next

[How it works](how-it-works.md) explains the semantic tree and the virtual clock in one page. [Your first test](first-test.md) goes from `cargo add` to a passing test. [Adopting icedwright in an existing app](guides/adopting-icedwright-in-an-existing-app.md) lists the small changes a real app needs, and [Coming from iced_test](guides/coming-from-iced-test.md) maps the calls you already know.

The documentation is also plain Markdown for agents, indexed at [llms.txt](llms.txt) with everything in one file at [llms-full.txt](llms-full.txt).
