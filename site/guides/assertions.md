---
title: Assertions
description: expect, retrying, not, during, timeouts, messages and custom matchers.
---

# Assertions

`expect(handle).to_be_visible()?` checks the widget, and while the check fails and the app could still change, it moves virtual time to the next thing that can happen and checks again, for up to 5 seconds of virtual time. A toast that shows for four seconds can be expected to appear and then to go, with no `advance` in the test:

```rust
--8<-- "motion/tests/assertions.rs:retry"
```

`expect` takes the handle by value and returns an `Expect`, which is `#[must_use]`: leaving off the `?` is a warning, and a workspace that denies warnings refuses to build. Each matcher returns `icedwright::Result`, so the failure report reaches the test runner as the test's error. The [Expect](../reference/expect.md) reference lists every matcher.

But an assertion can only read what the semantic tree reports. A plain iced button is a text node with no enabled state, so `to_be_disabled` on it does not pass or fail: it waits for a source that could report the state, and at the timeout fails with `StateUnknown`, which names the annotation that would answer it. Unknown is never read as false, so `not()` does not turn it into a pass either.

```rust
--8<-- "widget-zoo/tests/forms.rs:state-unknown"
```

## Retrying, idle and timeouts

Each attempt reads one settled tree. When an attempt fails, `expect` asks the harness to wait for the next frame, widget timer, task or timer, then tries again. If nothing is scheduled, nothing can change, so it jumps straight to its deadline and fails, and the report says from when the app was idle. A failure therefore costs no real time, and the number of attempts is the same on every run: one at the start and one after each of the hundred 10 ms frames below.

```rust
--8<-- "motion/tests/assertions.rs:attempts"
```

`.timeout(d)` sets the deadline for one expectation; `HarnessConfig::default_timeout` sets it for the harness. Timeouts are virtual time only. Real-time timeouts are not offered, because they would depend on load. The one real-time limit is the hang detector, which fails a step when nothing at all has progressed for 120 seconds.

When the app declares external sources (threads the harness does not own that feed it messages), a waiting `expect` still runs virtual time to its deadline, so the app's timers fire, and there blocks for the sources instead of failing, with a fixed real-time ceiling equal to the hang window. Its failure names the sources. [Tasks and side effects](tasks-and-side-effects.md) covers declaring them.

## not and during

`.not()` negates, and so does `!expect(..)`, since `Expect` implements `std::ops::Not`; the prelude imports the trait. A negated expectation passes as soon as the positive one fails, as in Playwright, so `expect(x).not().to_be_visible()` on something not yet shown passes at once.

`.during(d)` asks the opposite question: does this hold for the whole of the next `d`? It checks after every change in that window and fails at the first attempt that breaks it. `.not().during(VirtualDuration::from_millis(499))` is how a test proves a debounce has not fired too early. During and its negated form work on every expectation, including the ones below.

## Messages, tasks, the clipboard, windows and state

Expectations about things that are not widgets are methods on the harness, and they retry the same way.

```rust
--8<-- "widget-zoo/tests/matchers.rs:messages"
```

`h.expect_messages()` reads the message log, which keeps each message the app received. `to_contain(message)` needs `PartialEq`; `to_match(message!(Message::Opened(_)))` takes a pattern, with an optional guard, written by the `message!` macro as a `MessagePattern`; `to_match_count`, `to_match_in_order` and `to_be_empty` complete the set. `h.mark()` returns a `Mark`, and `.since(mark)` looks only at messages after it.

`h.expect_tasks()` checks the app's tasks: `to_be_idle()`, `to_have_pending::<SaveNote>()`, `to_have_held::<SaveNote>()` and `to_have_pending_count(n)`. A held task counts as idle, so `to_be_idle` passes while everything in flight is held.

```rust
--8<-- "motion/tests/tasks.rs:held-load"
```

`h.expect_clipboard()` has `to_have_text`, `to_have_primary_text` and `to_be_empty`, read from the harness's fake clipboard. `h.expect_windows()` has `to_have_count`, `to_have_title` and `to_have_theme_mode`. `h.expect_state(|app| app.undo_depth())` projects a value from the app state and checks it with `to_equal(2)` or `to_satisfy(|depth| *depth > 0)`.

## Soft expectations and messages

`.soft()` records a failure and carries on. The test sees `Ok`, and `h.finish()` returns every soft failure at the end, each with its full report. A harness dropped with soft failures still unreported prints them and fails the test. `.message("..")` adds a line of context to the report.

```rust
--8<-- "widget-zoo/tests/matchers.rs:soft"
```

## Custom matchers

A matcher for your own widget is a type implementing `NodeMatcher`: a `name` for the report and a `check` that reads a `NodeView` (the node, its text, its descendants, its window and the tree) and returns an `Outcome` of pass, expected and received. `to_satisfy` runs it in the retry loop, once per attempt, so `check` must not have side effects.

```rust
--8<-- "widget-zoo/tests/matchers.rs:custom-matcher"
```

## Reading a failure

A failing expectation's error is the whole report. Here `todo`'s test expected "Buy bread" after adding "Buy milk":

```text
--8<-- "todo/tests/snapshots/first_test__a_failing_expect_says_what_it_found.snap"
```

The report reads from the top. The first line is the expectation as Rust, then how long it waited, how many attempts it made and the test's own line. Expected and Received are the last attempt's verdict. "Resolved to" says what the locator found; when it found nothing, as here, it says which step of the locator lost the match. When a near miss scores at least 0.6 similarity it is listed under "Closest:", which is why "Buy bread" against "Buy milk" shows none. The call log lists each change of reading in virtual seconds from the start of the wait, and the idle line says when the app stopped being able to change anything. A report on a resolved node adds an "Around it" excerpt of the tree with the node marked.

The screenshot and trace are written only while the harness keeps a trace, which by default it does for a failing test, under `target/icedwright/traces/`. `ICEDWRIGHT_SCREENSHOTS=off` turns screenshots off. The trace opens in studio with the command on the last line, as [Debugging a failure](debugging-a-failure.md) shows.
