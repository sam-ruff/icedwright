---
title: motion
description: What the app demonstrates and which guides use it.
---

# motion

`motion` is a dashboard that animates: a chart that grows in over 600 ms, a panel that slides in over 300 ms, a toast that stays for four seconds, a spinner, and a clock that ticks once a second. Every animation reads the instant `window::frames()` delivers and nothing else, so a harness on virtual time decides exactly where each one is. Twenty fresh harnesses that click the panel and advance 150 ms all draw the same frame.

Its suites run with 10 ms frames (`frame_interval`), so the instants they name, such as 3.99 s, fall on frame boundaries, and with `Draw::EveryFrame` so a widget that panics while drawing fails at once. The [Time](../guides/time.md) guide uses its clock, toast and spinner, and [Assertions](../guides/assertions.md) uses the toast to show `expect` moving time by itself and the spinner to show a failure's attempt count.

A click on the panel's button while the panel is still sliding waits for it to stop, because an action checks that its node has the same bounds in two consecutive trees:

```rust
--8<-- "motion/tests/actions.rs:stable"
```

The dashboard's figures load through a named task, declared in the app with `task_name!` as `LoadDashboard`. With the task held, the spinner stays up however far the test advances, and goes once the test releases it:

```rust
--8<-- "motion/tests/tasks.rs:held-load"
```

The visual snapshot suite masks the clock so its ticks never change the picture, and a child process with another accent colour fails the comparison and writes the review images, as [Snapshots](../guides/snapshots.md) shows.

```sh
cargo nextest run -p examples-motion
cargo run -p examples-motion
```
