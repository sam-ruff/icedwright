---
title: leaky
description: What the app demonstrates and which guides use it.
---

# leaky

`leaky` is an app with planted leaks of real time and real threads, and its tests check that icedwright refuses or neutralises each one the same way on every run. It has a Help button and five rows with Delete buttons, each inside an iced `tooltip` with a 500 ms delay, a ticker channel fed from a thread the harness does not own, and an `update` that blocks on a channel. It is its own Cargo workspace, outside the main one, so iced's `tokio` feature never unifies into the other examples.

Built as it ships, on iced's `smol` executor, the app has no clock the harness can move, and the harness refuses it before booting:

```rust
--8<-- "leaky/tests/backend.rs:smol"
```

Its suites therefore run twice:

```sh
cargo nextest run --manifest-path examples/leaky/Cargo.toml
cargo nextest run --manifest-path examples/leaky/Cargo.toml --features tokio
```

## Delayed tooltips

iced times a tooltip's delay on the real clock, so whether one opens would depend on the machine. The triggers are annotated with `.tooltip(..)`, because iced's own `tooltip` reports nothing to the tree and the harness only knows a trigger it can see. Hovering one is refused, and every test repeats its steps in twenty fresh harnesses to show the outcome never varies:

```rust
--8<-- "leaky/tests/tooltips.rs:hover-refused"
```

Clicking Help or a Delete button works, and the action's report says the pointer was moved off the trigger afterwards (`cursor_left`). When a row slides under the resting pointer after a delete, or a trigger moves under it, the harness sends `CursorLeft` after that settled turn and records a `TooltipLeft` diagnostic.

## Threads the harness does not own

A tick sent from another thread is not an error. The harness delivers it, notes a `ForeignWake` diagnostic and which task it woke:

```rust
--8<-- "leaky/tests/foreign.rs:foreign-wake"
```

Undeclared, idle still means idle: an `expect` on a tick nobody has sent reaches its deadline in one jump of virtual time and fails with "The app was idle", without waiting on the thread.

## What is not tested here

The three tests with a declared external source are left out, because the ticker is a boot task rather than a subscription, and so is the test of a process that hangs in `update`, because the watchdog aborts the whole process and a test cannot pass by ending its own process. The watchdog's report and timing are covered by its unit tests instead.

[Troubleshooting](../guides/troubleshooting.md) quotes the errors these tests check, and [Tasks and side effects](../guides/tasks-and-side-effects.md) uses the idle test.
