---
title: Recording a test
description: Click through the app and get the test written for you.
---

# Recording a test

Studio's recorder turns a session of clicks and typing into a Rust test that uses role types, typed chords and the same locators the inspector recommends, so a recording that would not work does not compile. But recording a real running app from studio does not work yet. The probe's endpoint now answers `record` and pushes each real input event as `observed`, but studio's socket connection does not read that stream, so `icedwright-studio attach` can inspect an app while starting a recording still fails with "the probe refuses `record` until it pushes observed input". The recorder itself, from events to formatted code, is built and tested in studio's own suite against the `todo` example, and this page describes what it writes.

## What it writes

A session that clicks the todo example's input, types "Buy milk", presses Enter and ticks the new item's checkbox comes out as a `#[icedwright::test]` function that builds its harness with `common::harness()`, fills the input through `ui.get_by_test_id("new-item").into_role::<role::TextBox>().fill("Buy milk")?`, presses `ui.keyboard().press(chord!(Enter))?` and checks the box with `ui.get_by_role(role::CheckBox).name("Buy milk").check()?`. Those are the same calls [Your first test](../first-test.md) makes by hand.

The recorder folds raw events into gestures before it writes anything:

- A press and release in one place is a click, with its button and modifiers. Two clicks in one place get a comment, because the harness refuses double clicks on widgets that count clicks with the real clock.
- A press, moves and a release elsewhere is a drag, written as `drag_to` against the widget under the release point.
- A click into an input followed by typing that leaves exactly that text in it is a `fill`; other typing is `type_text`.
- A key that types nothing, or any key with Control, Alt or the logo key held, is a `press` with a `chord!`, so the key name is checked when the test compiles.
- Wheel movement is a scroll over its scrollable, or `scroll_into_view` when it brought the next gesture's widget on screen.
- An expectation picked by hand from the inspector ("Expect visible" or "Expect text") becomes `expect(..).to_be_visible()` or `to_have_text(..)`.

Each target is the inspector's recommended locator, resolved against the tree the event was delivered on, never the current one. A role's capabilities decide which method is written: typing into something that is not `Editable` becomes keyboard input on the focused widget, and an untyped query that is then filled or checked gets `.into_role::<..>()` with the node's role. A target whose best locator is the positional `nth` fallback gets a `TODO` comment asking for a test id.

## Choices and limits

The output targets the harness by default or `icedwright-remote` on request (`app` instead of `ui`), in builder calls or as `sel!` selector literals. Test ids are written as strings, because the probe does not report the Rust path of a `#[derive(TestId)]` variant; the library can map id strings to paths, but studio's window has no control for that yet. The harness comes from `common::harness()` unless another helper is named. Comments survive formatting, which `prettyplease` would otherwise drop, because they are written as placeholder statements and restored afterwards.

Nothing compiles recorder output in icedwright's own CI yet; the `examples/recorded` package that is meant to hold it is empty. Read a recording before you commit it.

## The recorder as a library

The code is in studio's `recorder` module. A `Recorder` built with `Recorder::new` takes each `Observed` event with `push` (and a picked expectation with its `Assertion`), says whether it `is_empty`, and returns its `gestures`. A `Gesture` points at a `Target`, which holds the point and, when one was found, a `TargetNode` with its path, role, recommended locator and checked state; `target_at` finds one at a point in a tree and `target_of` for a node. `emit(gestures, options)` writes the source, where `EmitOptions` holds the `CodeStyle` (`Builder` or `Selectors`), the `Driver` (`Harness` or `Remote`), the harness helper, the test id paths and the test's name.

The recorder uses studio's inspector to choose locators, so [Debugging a failure](debugging-a-failure.md) explains how those are ranked.
