---
title: Tasks
description: "`task_name!` and the `SaveNote::task(future)` it generates, `TaskName`, `Fallible`, `external`, `Named`, the `control` feature, `Tasks`, `TaskRules`, `TaskInfo`."
---

# Tasks

Task names are declared in the app with `icedwright-probe` and controlled from tests with `icedwright`'s `Tasks`, so the probe's half is the only part a release build links. [Tasks and side effects](../guides/tasks-and-side-effects.md) walks through them with examples; this page lists every item. The probe's API is also on [docs.rs](https://docs.rs/icedwright-probe), the harness's on [docs.rs](https://docs.rs/icedwright).

## In the app

`task_name!(pub SaveNote: Result<Note, ApiError>)` declares a unit struct implementing `TaskName`, and the block form declares several at once:

```rust
--8<-- "notes/src/api.rs:task-names"
```

`TaskName` has an associated `Output`, a `NAME` constant equal to the type's module path (`notes::api::SaveNote`), and `task(future)`, which requires the future's output to be `Output` and is the one way to start a named task. Never implement it by hand: the macro's name is unique by construction, so no duplicate check exists.

`Fallible` is implemented for every name whose output is a `Result<T, E>`, with `Ok = T`, `Err = E`, `from_ok` and `from_err`. Asking to fail any other name does not compile.

`task` returns an opaque `impl NamedTask<Output = N::Output>`. `NamedTask`, which needs to be in scope, adds two methods. `.detail(|| id)` adds text shown in traces and matched by tests, computed only under a harness. `.external()` marks the task as finished by a thread the harness does not own, so a harness waits for it instead of calling the app idle.

Without the probe's `control` feature `task` returns the future unchanged, so a named task costs nothing, and both methods do nothing. With the feature on (the harness turns it on in tests), `task` returns a `Named<N, F>`, which reports to a controller that can hold it, answer it without polling, or change its output.

## Rules

`TaskRules<P>` is reached as `ui.tasks().rules()` or set before boot with `HarnessConfig::tasks(|rules| ..)`. Each method returns a `RuleId` for `remove(rule)`.

| Method | Effect |
|---|---|
| `hold::<N>()` | holds every task named `N` until the test acts |
| `route::<N>(reply)` | answers every task named `N` with the closure's value, given its `TaskInfo`; its future never runs |
| `route_err::<N>(error)` | fails every task named `N` with the closure's error |
| `hold_matching(pattern)` | holds every named task whose name matches, `*` matching anything |
| `deny_unrouted(pattern)` | fails the step when a matching task starts with no hold or route |
| `hold_unnamed(origin)` | holds unnamed tasks returned by the `update` for a message the closure accepts |

`deny_unrouted` applies only when no hold, route or `hold_matching` rule matches, and among those the most recently added matching rule wins. A pattern that matched no task is reported as an `UnusedPattern` diagnostic. Tasks started by `fake::Calls::call_async` are exempt from `deny_unrouted`.

## Acting on tasks

`Tasks<'h, P>` comes from `ui.tasks()`. Every action settles the app before returning.

| Method | Effect |
|---|---|
| `release::<N>()` | lets the oldest held `N` run |
| `resolve::<N>(output)` | answers the oldest held `N` without running it |
| `fail::<N>(error)` | answers it with an error; `N: Fallible` |
| `replace::<N>(map)` | runs it and maps the real output through the closure |
| `release_task`, `resolve_task`, `fail_task`, `replace_task` | the same for one `TaskId<N>` |
| `next_held::<N>()` | waits up to the default timeout for a held `N` not returned before, oldest first |
| `next_held_within::<N>(timeout)` | the same with its own timeout |
| `release_unnamed(id)` | lets an unnamed task held by `hold_unnamed` run |
| `cancel(id)` | drops a task; a named task goes with the unnamed task it runs in |
| `replace_with_message(id, message)` | drops an unnamed task's stream and queues `message` in its place |
| `pending()`, `held()`, `all()` | iterate `TaskInfo` |
| `info(id)` | one task's `TaskInfo` |

`TaskId<N>` is typed by its name and converts into `UntypedTaskId`, which is what unnamed tasks and diagnostics carry; `untyped()` does the same. A held task still pending when the harness finishes fails the test with "held tasks were still pending at the end of the test".

## What a task records

`TaskInfo` has `id()`, `name()`, `is::<N>()`, `detail()`, `location()` (the line that started a named task), `spawn()`, `parent()`, `spawned_at()`, `state()`, `is_external()`, `polls()`, `produced()` (the messages it produced, as `Debug` text) and `foreign_wakes()`.

`TaskState` is `Pending`, `Held`, `Resolved` (answered by the test or a route), `Finished`, `Failed` (failed by the test, or it panicked) or `Aborted` (dropped or cancelled). `Spawn` is `Boot`, `Update { message }` or `Subscription`.

`ExternalSource` declares work from threads the harness does not own: `Named(pattern)` for named tasks a thread of the app finishes, the same as `Named::external` for each match, and `Subscriptions` for any subscription woken from a foreign thread. Pass it to `HarnessConfig::external_source`.

## Expectations about tasks

`ui.expect_tasks()` retries like `expect` and has `to_be_idle()` (passes while every task in flight is held), `to_have_pending::<N>()`, `to_have_held::<N>()` and `to_have_pending_count(count)`, with `.not()`, `.during(..)` and `.timeout(..)`. It counts live tasks other than subscriptions. [Expect](expect.md) has the rest.

## Message variants

Message coverage and typed message patterns read `icedwright_types::messages`. `Messages` has `variants()`, every variant in declaration order, `variant()` for a value and `variant_index()` for dense tables; `#[derive(Messages)]` implements it. `VariantPath` is a variant's path: `VariantPath::new` from a static name, `VariantPath::nested(outer, inner)` for a variant of a nested enum (`Editor::Bold`), `as_str()` for the joined text and `segments()` from the outermost inwards.
