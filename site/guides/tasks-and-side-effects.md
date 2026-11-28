---
title: Tasks and side effects
description: "`task_name!`, holds, routes, failures and your own network trait."
---

# Tasks and side effects

Every task an app starts runs on the harness's runtime, and a task started with a name, such as `SaveNote::task(api.save(note))`, can be held before its future is polled, answered with a value of its output type, failed with its error type or let through and changed on the way back. This test holds the `notes` example's save, checks the status line while it is out, then lets it run:

```rust
--8<-- "notes/tests/saving.rs:hold-release"
```

Two limits apply. A held or answered task never runs its future, but a task let through runs it for real, so a real HTTP client inside it makes a real request: tests stop that by handing the app a fake through its own trait, as below. And a task without a name can be held only by the message whose `update` returned it, because iced's `Task` constructors do not record where they were called (`track-caller` on the [Status](../status.md) page).

## Declaring names

A name is a type, declared in app code with `task_name!(pub SaveNote: Result<Note, ApiError>)` and started with `SaveNote::task(future)`. [Adopting icedwright in an existing app](adopting-icedwright-in-an-existing-app.md) shows both in `notes`. The type is what makes the test side checked: `resolve::<SaveNote>(..)` takes only a `Result<Note, ApiError>`, and `fail::<SaveNote>(..)` takes only an `ApiError`, because `SaveNote` is `Fallible`.

## Holding, answering and failing

`ui.tasks().rules().hold::<SaveNote>()` holds every later `SaveNote` until the test acts. Then `release::<SaveNote>()` lets the oldest held one run, `resolve::<SaveNote>(value)` answers it without running it, and `fail::<SaveNote>(error)` answers it with an error:

```rust
--8<-- "notes/tests/saving.rs:fail"
```

When several tasks of one name are in flight, `next_held::<SaveNote>()` waits for one the test has not seen yet and returns its `TaskId`, and the `_task` forms act on that one:

```rust
--8<-- "notes/tests/tasks.rs:next-held"
```

`replace::<SaveNote>(|output| ..)` runs the real future and maps what it returns:

```rust
--8<-- "notes/tests/tasks.rs:replace"
```

`hold_matching("notes::api::*")` holds every name under a module path, and the order the test then answers them in is the order the app sees, which is how `notes` checks that two replies arriving either way round end in the same page.

## Routes and rules set before boot

A route answers every task of a name from a closure, so its future never runs:

```rust
--8<-- "notes/tests/tasks.rs:route"
```

Rules can also be set on the builder, so they apply to tasks started during boot. A save held this way is held on its first poll, and `TaskInfo` records its state, poll count and the `detail` the app attached:

```rust
--8<-- "notes/tests/saving.rs:held-before-boot"
```

`deny_unrouted("notes::api::*")` turns any matching task that no hold or route catches into a failed step that names the task and the line that started it. It applies only when no hold, route or `hold_matching` rule matches; among those, the most recently added matching rule wins:

```rust
--8<-- "notes/tests/tasks.rs:deny-unrouted"
```

## Unnamed tasks

`hold_unnamed(|message| ..)` holds every unnamed task returned by the `update` for a matching message. `release_unnamed(id)` lets one run, `cancel(id)` drops it, and `replace_with_message(id, message)` drops it and queues a message as if the task had produced it:

```rust
--8<-- "notes/tests/tasks.rs:replace-with-message"
```

## Your own services

Anything the app reaches outside its own process (a server, the desktop, a file picker) is best behind a trait the app takes in `program(..)`, with a fake in tests. `icedwright::fake::Calls` records the requests a fake receives and answers them from a closure; `notes` builds its fake desktop from one:

```rust
--8<-- "notes/tests/common/mod.rs:fake-desktop"
```

The test keeps a clone and reads what the app asked for:

```rust
--8<-- "notes/tests/reader.rs:desktop-calls"
```

`Calls::call_async::<N>(..)` answers through a task named `N` instead, so a test can hold or fail a fake's reply like any named task. [Fakes](../reference/fakes.md) lists the clipboard, window, file, theme and input method fakes the harness has built in.

## Work from your own threads

A value sent from a thread the harness does not own is not an error: the harness records a `ForeignWake` diagnostic and carries on. But idle means idle. While nothing the harness owns can run, a waiting `expect` jumps to its deadline in virtual time and fails with "The app was idle", without waiting for the thread:

```rust
--8<-- "leaky/tests/external.rs:undeclared"
```

An app that does feed the UI from its own threads declares each source, with `.external()` on the named task a worker finishes or `HarnessConfig::external_source(ExternalSource::Subscriptions)` for subscriptions woken from outside. While a declared source is live, a waiting `expect` waits for its delivery, up to a fixed real-time ceiling equal to the hang window (120 seconds by default), and then fails naming the sources. What a subscription source sends is held until a wait blocks on it at its deadline, or until `wait_for_external()`, so it always lands at the same virtual instant however fast the thread is; virtual time runs to that deadline first, so the app's own timers fire on the way. A declared one-shot task keeps the clock still until it finishes. [Troubleshooting](troubleshooting.md) has the errors each of these produces, and [Tasks](../reference/tasks.md) every method.
