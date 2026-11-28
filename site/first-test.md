---
title: Your first test
description: Test a todo app from cargo add to a passing run.
---

# Your first test

This page tests `examples/todo`, a todo list in plain iced 0.14 widgets with no annotations, from `cargo add` to a passing run and then a deliberate failure. It uses only the first milestone's features: the harness, locators, actions and `expect`.

## Add the crate

```sh
cargo add --dev icedwright
```

icedwright works with iced 0.14 and nothing else, so your app must depend on `iced = "0.14"`. A dev-dependency on `icedwright` is enough to start: it turns on the probe's `semantics` and `control` features for test builds, and your release build never links it.

## Look at the app

The app is a library crate with a `program` function that returns the iced application without running it. Its `main.rs` calls `.run()` on the result; the tests hand the same value to the harness instead.

```rust
--8<-- "todo/src/lib.rs:program"
```

`program` takes the store the list is saved to, so tests pass an in-memory one, and `Annotations::Off` draws the widgets exactly as iced gives them.

## Write the test

```rust
--8<-- "todo/tests/first_test.rs:add"
```

`Harness::new` boots the program and returns once it has settled. `h.get_by_role(role::TextBox)` gives a `Handle<'_, P, role::TextBox>`, and `fill` exists on it because a text box is `Editable`; `check` would not compile. A text input is the one control iced 0.14 reports well enough to find with no annotation, which is why this page starts there. An unannotated input has no accessible name, so the test finds it by role alone; there is only one.

Each call blocks until it is done. `fill` waited for the field to be visible, enabled and still before typing into it. `chord!(Enter)` checks the key name while compiling, so `chord!(Entr)` is a build error. `expect` retried in virtual time until "Buy milk" appeared, which here was at once.

## Forget the `?`

An expectation that is never used does nothing, so leaving off the `?` is a warning, and icedwright's own workspace denies warnings. This is the compiler's output for the case, from icedwright's compile-fail tests:

```text
--8<-- "icedwright/tests/compile_fail/unused_expectation.stderr"
```

## Run it

```sh
cargo test --test first_test
```

```text
running 2 tests
test adds_an_item ... ok
test a_failing_expect_says_what_it_found ... ok

test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.05s
```

The second test is the failure in the next step, kept as a passing test so its report cannot drift from this page.

## Make it fail on purpose

Expect "Buy bread" instead of "Buy milk". The test below catches the error and checks its text with `insta`:

```rust
--8<-- "todo/tests/first_test.rs:fail"
```

This is the report, with the traces directory shortened:

```text
--8<-- "todo/tests/snapshots/first_test__a_failing_expect_says_what_it_found.snap"
```

It says what was expected and what was found, which step of the locator emptied the match, every change of reading while it waited, and that the app was idle from three virtual seconds, so nothing could have changed the answer. "Buy milk" is not offered as a nearest match because it is below the 0.6 similarity floor; "Buy milks" would be. The screenshot and the `.iwtrace` file are written under `target/icedwright/traces/` and only for failing tests. [Debugging a failure](guides/debugging-a-failure.md) opens that trace in studio.

## Buttons need a role

A plain iced 0.14 `button` reports itself as a container, so `h.get_by_role(role::Button).name("Add")` finds nothing in the plain todo list, and the error says why:

```rust
--8<-- "todo/tests/plain.rs:no-plain-button"
```

The fix is one wrapper in the view. `icedwright_probe::semantic` takes any element, and `.role(role::Button).name(..)` gives it a role and a name. This is the counter example's view:

```rust
--8<-- "counter/src/lib.rs:view"
```

Add the probe to the app's normal dependencies, and turn on its `semantics` feature only for tests:

```toml
[dependencies]
icedwright-probe = "0.1"

[dev-dependencies]
icedwright = "0.0"
icedwright-probe = { version = "0.1", features = ["semantics"] }
```

Without features, `semantic(..)` returns the element unchanged, so a release build pays nothing. With the wrapper in place, the button is found, waited on and clicked like any other role. This test from `examples/notes` checks that Save starts disabled, becomes enabled after an edit, and saves:

```rust
--8<-- "notes/tests/buttons.rs:probe-button"
```

There is no drop-in replacement for iced's `button` in the probe, because the probe must not depend on `iced_widget`. [Finding widgets](guides/finding-widgets.md) covers names, scoping and test ids, [What the compiler checks](guides/what-the-compiler-checks.md) shows the other mistakes that do not build, and [Adopting icedwright in an existing app](guides/adopting-icedwright-in-an-existing-app.md) lists the changes a real app needs.
