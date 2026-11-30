---
title: Exploring and coverage
description: Property-based and model-based exploration, seeds, and which messages tests reached.
---

# Exploring and coverage

`icedwright-explore` drives your app with random sequences of actions chosen from what is on screen at each step, checks invariants after every step, and shrinks a failing sequence to a short one. The `faults` example panics when Undo is pressed twice after one change; exploration finds that in under a second and reports exactly three clicks:

```rust
--8<-- "faults/tests/explore.rs:explore"
```

`Explore::new` takes a function that builds a fresh harness, which it calls at the start of every case. It runs 64 cases of 1 to 30 steps unless `cases(..)` and `steps(..)` say otherwise. Every action goes through the typed handle a test would use, so exploration never fills a button or checks a text box. But it can only act on what the semantic tree shows: a plain iced button has no role and is never clicked, so an app without annotations ends most cases early, and `ExploreReport::ended_early` counts them.

## What it tries

Each step is a `Choice`: an `ActionKind` (click, toggle, fill, choose an option, set a value, expand, scroll, press a chord, advance the clock, release a held task), a target index and an argument. Choices are resolved against the tree at that step, among nodes that are enabled, visible and not inert, so a generated case stays meaningful as the screen changes; a whole sequence is a `Case`. The resolved step is an `Action` on a `Target`, a role and exact name with `nth` when the name repeats, and an `Advance` moves the clock to the next frame or by some milliseconds.

`avoid(&locator)` keeps exploration away from a node and everything inside it, which the example uses for a dialog that would block the rest of the window. `within(&locator)` limits it to part of the window, `keys([..])` gives it chords to press, `text(strategy)` the strings it fills fields with, and `release::<N>()` or `release_held_tasks(true)` let it release held tasks.

Every step checks the built-in invariants: no panic in `update`, `view` or a task, no hang, and no timer on real time. `invariant(name, |state, tree| ..)` adds your own, returning `Err(String)` when it breaks. A step whose action is refused, for example a press the harness will not put within 6 px of an earlier one, is skipped and listed in the report rather than failing.

## When it fails

`run` returns `ExploreError::Failed` holding an `ExploreFailure`: the invariant, its message, the seed, the shrunk steps written as selectors, and the case saved as a one-case `RegressionFile` under `target/icedwright/explore/`. Shrinking deletes steps until none can go, then moves each target and argument towards zero. Its `Display` ends with the command that replays it:

```text
replay with ICEDWRIGHT_SEED=0x9f3a51c2e07b4d18 cargo test finds_it
```

Copy the saved file into your test crate and pass it to `regressions(path)`, and the case runs before any new one on every later run. Each `SavedCase` keeps both its choices and its concrete actions; on replay the actions run by selector, and if a selector no longer matches, the choices run again against the new tree. The other `ExploreError` variants are a launch that failed, a malformed seed, a regressions file that could not be read, a run proptest aborted, and a test with no name to take its seed from.

## Seeds

The seed comes from the test's name through FNV-1a, so CI runs the same cases every time and a failure reproduces on any machine. `ICEDWRIGHT_SEED=0x..` (the `SEED_VARIABLE`) replays one seed and `ICEDWRIGHT_SEED=random` draws a fresh one, which is printed. `seed(..)` fixes the seed whatever the variable says, which is what a test like the one above wants: its point is that exploration finds a known fault, so it must not depend on which seed a run draws. `Seed` is the same type the test macro hands to a `Seed` parameter. `seeded(name)` gives any other proptest a config with that seed and failure persistence turned off, which the workspace's `lint-seeds` check requires of every proptest.

## Against a model

`Explore::new(launch).against(model, driver)` returns a `ModelExplore`, which generates actions from your own `Model` instead of from the tree. The model has an action type, a proptest strategy for the actions allowed in its current state, an optional precondition and an `apply` that updates it. A `ModelDriver` performs each action through typed handles and checks after every step that the app shows what the model says, usually with `expect`. Shrinking drops actions whose precondition no longer holds. A driver written for another model does not compile:

```rust
--8<-- "icedwright-explore/tests/compile_fail/driver_for_another_model.rs"
```

```text
--8<-- "icedwright-explore/tests/compile_fail/driver_for_another_model.stderr"
```

Model failures are reported with their seed but not saved, because the actions are your own types.

## Message and widget coverage

`h.coverage()` lists every variant of your message type with how often `update` received it, when the message derives `Messages` from `icedwright-probe`. Variants nobody sent are the ones no test reached:

```rust
--8<-- "cube/tests/tree.rs:coverage"
```

A `#[icedwright::test]` with an `app` writes one coverage file per test under `target/icedwright/coverage/` when `ICEDWRIGHT_COVERAGE` is `1`, `true` or `on`; a hand-written test calls `CoverageFile::of` and `write_to`. Each file lists the message variants seen and the nodes of the final tree by stable path. `cargo icedwright coverage merge` unions every file into `coverage-merged.json` and prints a Markdown summary of the variants no test produced. A message type without the derive still gets node coverage, with no message section. The `acted` list on each node stays empty for now, because actions do not yet record what they touched.

[Accessibility audits](accessibility-audits.md) run in the same milestone, and the [Command line](../reference/command-line.md) page has the merge command's flags.
