---
title: Troubleshooting
description: Clock leaks, blocking work, two probe versions, refusals and hangs, and what each error means.
---

# Troubleshooting

Most icedwright failures come from one rule: no test result may depend on real time, thread scheduling or machine load. Where an app or an iced widget reads the real clock, icedwright works around it in a way that gives the same result on every run, or refuses the step with an error that names the cause. Each section below starts with the text you see.

## "iced's time backend is smol, not tokio"

The harness runs the app on a paused tokio clock, and iced built with another executor has no clock it can move, so the harness refuses the app before booting it. The message ends with the fix, ``add `iced = { version = "0.14", features = ["tokio"] }` to [dev-dependencies]``. The `leaky` example is built on `smol` by default to show it:

```rust
--8<-- "leaky/tests/backend.rs:smol"
```

The similar "icedwright runs its own runtime; use #[test] or #[icedwright::test], not #[tokio::test]" means a harness was built inside another tokio runtime.

## Time that does not move

App code that calls `std::time::Instant::now()` or `SystemTime::now()` reads the real clock, which the harness cannot intercept. A redraw requested at a real-clock instant is drawn on the next frame and recorded as a `RealClockRedraw` diagnostic, and the timing the app meant is lost. Use tokio timers or `icedwright_probe::time::now()` instead, and add both `now` functions to `disallowed-methods` in your `clippy.toml`, as [Adopting icedwright in an existing app](adopting-icedwright-in-an-existing-app.md) shows. A component that runs its own ticker on a real-time thread declares it with `icedwright_probe::time::real_timer("name")`, and the step that creates it fails with "name runs on real time, so its ticks would depend on the machine".

## A plain button is not found

`get_by_role(role::Button).name("Save")` finds nothing when the button is a plain iced `button`, because it reports a container. The not-found report says "has the text but its node is text. Built-in iced buttons report as containers (iced_widget 0.14.2 button.rs:264); annotate with semantic(...).role(role::Button)". The same applies to checkboxes, radios, togglers, sliders and pick lists. [Annotating your app](annotating-your-app.md) has the one-line fix.

## A click is refused as a double click

iced counts two presses on one widget less than 6 px apart as a double click when they are under 300 ms apart in real time (`iced_core/src/mouse/click.rs:80`), so whether a second click selects a word would depend on the machine. The harness moves such a press at least 6 px inside its target where the position does not matter, as on buttons and list rows. Where it does matter, in text boxes and selectable text, the press fails with "An earlier press in this test was at x,y, less than 6 px away ..." instead. Aim the second press elsewhere, or use `select_text_range(..)`:

```rust
--8<-- "notes/tests/editing.rs:merge-refused"
```

Deliberate double and triple clicks on iced's own widgets fail with "iced 0.14 counts double and triple clicks with the real clock (iced_core/src/mouse/click.rs:48)". They work on widgets annotated with `.click_clock(ClickClock::Probe)` whose counter reads `icedwright_probe::time::now()`, and everywhere once the `clock` change on the [Status](../status.md) page lands.

## A tooltip with a delay

iced's `tooltip` times its delay on the real clock (`iced_widget/src/tooltip.rs:223`). The harness only knows a trigger when it is annotated with `.tooltip(..)`:

```rust
--8<-- "leaky/src/lib.rs:help-tooltip"
```

Hovering such a trigger fails with "has a tooltip that opens after a delay", and after any settled turn that leaves the pointer resting on one, the harness sends `CursorLeft` and records a `TooltipLeft` diagnostic. A tooltip with a zero delay works as normal. Asserting that a delayed tooltip appears is not refused with an error yet; it simply never shows.

```rust
--8<-- "leaky/tests/tooltips.rs:hover-refused"
```

## "The pointer at x,y reports Idle"

iced's `opaque` captures presses and reports nothing to operations (`iced_widget/src/helpers.rs:648`), so a dialog's backdrop inside a `stack` is invisible to the tree. The harness probes the pointer before a click, and a target that should report a pointer cursor but reads `Idle` fails with `UnannotatedScrim`: "The pointer at x,y reports Idle, but the target is a .., which reports Pointer when it can be pressed. A layer the semantic tree cannot see is probably on top of it", ending "Annotate the layer with semantic(..).role(role::Scrim), or pass Click::new().force() if the click is meant to land on the layer." A layer annotated with `.modal(true)` makes everything outside it inert instead, and the error then says the target is inert.

## "The app was idle"

A waiting `expect` fails fast once nothing the harness owns can run, jumping to its deadline in virtual time. When the value it waits for comes from a thread of your own, declare that source with `.external()` on the named task or `HarnessConfig::external_source(..)`, as [Tasks and side effects](tasks-and-side-effects.md) explains. A wake from an undeclared thread is never an error; it is recorded as a `ForeignWake` diagnostic.

## "the process hung"

The hang detector is not a timeout. It fails a step only when nothing at all has progressed (no task polled to completion, no message, no frame) for its whole window, 120 seconds of real time by default, set with `HarnessConfig::hang_after(HangAfter::After(..))` with a `HangWindow`, which is never zero, `HangAfter::Off` for a debugger session, or `ICEDWRIGHT_WATCHDOG`. The message is "the process hung: no progress for .. during .." with the step's name, followed by the cause.

A cause of "A spawn_blocking job never finished" means a long-lived worker holds the harness's single blocking thread. Blocking work runs one job at a time, in spawn order, and counts as pending work, so `settle()` waits for it. Run the worker on a thread of the app's own and declare it as an external source, or put it behind the app's own trait and fake it in tests. A blocking job that waits for an async task to make progress hangs for the same reason.

## "harness aborted: app call did not return"

App code that never returns, such as an `update` blocked on a channel nobody fills, cannot be interrupted on the test thread, so the hang detector never gets to run. A watchdog thread, one per process, watches every call into app code (`boot`, `update`, `view` and each task's poll) and aborts the process once one has run for the hang window: `ICEDWRIGHT_WATCHDOG` when set, otherwise `HarnessConfig::hang_after`, 120 seconds by default. Before it aborts it prints the test, the step's source line, the app call, the message being applied and every task still alive. It measures only while app code runs, so font loading, rendering and trace encoding never count. Under nextest only that test's process ends; under plain `cargo test` the whole test binary does. Set `ICEDWRIGHT_WATCHDOG=off` in a debugger session.

"the app never settled after N turns; busiest tasks: [..]" is different: the app kept doing work at one virtual instant, usually a task or stream that keeps producing messages without waiting on time or input.

## "started at .. with no route or hold"

A `deny_unrouted` rule caught a named task nothing held or routed. The message names the task and the line that started it. Add a route, a hold, or narrow the pattern; a held task still pending when the test ends fails with "held tasks were still pending at the end of the test".

## Visual snapshots under cargo test

The font database is shared by every test in a process, and a font another test loaded can change the glyphs a snapshot draws, so a visual snapshot run under plain `cargo test` fails with "needs a process per test" and the advice to run `cargo nextest run`, which starts a process per test. Semantic snapshots and actions work under either.

## Two copies of the probe

Annotations travel as `icedwright_probe` types, so a test binary that links two versions of the probe sees nothing from the copy it does not share: annotated widgets look unannotated, with no error. The probe has its own 0.1 version line for this reason, and its annotation types change only with a minor version. Check your graph with:

```sh
cargo tree --duplicates --invert icedwright-probe
```

No output means one copy. A check at boot that names both versions is not built yet.
