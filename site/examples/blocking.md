---
title: blocking
description: What the app demonstrates and which guides use it.
---

# blocking

`blocking` starts three file reads from one button: two `spawn_blocking` reads of different sizes (4 MiB and 16 bytes) and one `tokio::fs` read of 1 KiB, and lists each result as it arrives. On a real runtime the small read would usually finish first. Under a harness the order is the spawn order on every run, and all three are done by the time the click returns, without moving virtual time.

```rust
--8<-- "blocking/tests/reads.rs:click-returns"
```

The harness runs blocking work on one thread with no keep-alive, counts each job as pending work from the moment `spawn_blocking` returns, and starts a job only once the app code or runtime round that spawned it has finished, even when `update` calls `spawn_blocking` itself. So `settle` waits for every job, and they finish in the order they were spawned:

```rust
--8<-- "blocking/tests/reads.rs:spawn-order"
```

One thread has a cost. A blocking job that waits on an async task to make progress, or a long-lived worker parked on the blocking pool, holds that thread, and the step fails with `Hung` and `HangCause::BlockingWork` once nothing has progressed for the hang window. Run such a worker on the app's own thread and declare it as an external source, or put it behind the app's own trait and fake it in tests, as [Tasks and side effects](../guides/tasks-and-side-effects.md) and [Troubleshooting](../guides/troubleshooting.md) describe. A missing file shows as "failed" in its place, still in spawn order.

```sh
cargo nextest run -p examples-blocking
```
