---
title: Expect
description: Every matcher, the subject it applies to, and what it reads.
---

# Expect

`icedwright::expect` holds the retrying expectations: `expect(handle)` for a widget, and the `expect_*` methods on `Harness` for messages, tasks, the clipboard, windows and app state. The matchers' pure evaluation is in `icedwright_check::assertion` and `icedwright_check::expectations`, shared with the remote client. The full API is on [docs.rs](https://docs.rs/icedwright). The [Assertions](../guides/assertions.md) guide explains how retrying works.

## Widget matchers

`expect(handle)` returns an `Expect`. Matchers marked with a capability exist only on handles whose role type has it, so `to_be_checked` on a button handle does not compile. The tables on this page are generated from the expect module's source by `cargo xtask gen-docs`, and each description is the matcher's doc comment.

<!-- generated:matchers:start -->
| Matcher | Capability | Passes when |
|---|---|---|
| `to_be_attached()` | any | The locator resolves to exactly one node. |
| `to_be_visible()` | any | The node is attached, not hidden, and has a visible part. |
| `to_be_hidden()` | any | Nothing matches, or nothing that matches has a visible part. |
| `to_be_enabled()` | any | A source reports the node enabled. |
| `to_be_disabled()` | any | A source reports the node disabled. |
| `to_be_focused()` | any | The node has keyboard focus. |
| `to_be_in_viewport()` | any | Some part of the node is inside the window and every enclosing viewport. |
| `to_be_in_viewport_ratio(ratio)` | any | At least `ratio` of the node's area is in view. |
| `to_have_text(text)` | any | The node's whole text matches. |
| `to_have_texts(texts)` | any | The matched nodes have these texts, in order. |
| `to_contain_text(text)` | any | The node's text contains this. |
| `to_have_count(count)` | any | The locator matches this many nodes. |
| `to_have_role(role)` | any | The node has this role. |
| `to_have_accessible_name(name)` | any | The node's accessible name matches. |
| `to_have_accessible_description(text)` | any | The node's description matches. |
| `to_be_checked()` | `Checkable` | The node is checked. |
| `to_be_checked_with(state)` | `Checkable` | The node's checked state is this one. |
| `to_be_pressed()` | `Pressable` | The toggle button is pressed. |
| `to_be_expanded()` | `Expandable` | The node is expanded. |
| `to_be_selected()` | `SelectableItem` | The item is selected. |
| `to_have_value(value)` | `HasValue` | The node's value matches, as text or as a number. |
| `to_have_level(level)` | `Leveled` | The node's nesting level is this. |
| `to_be_editable()` | `Editable` | The field is neither disabled nor read-only. |
| `to_satisfy(matcher)` | any | Passes when a custom matcher holds for the node. |
<!-- generated:matchers:end -->

Text matching normalises whitespace first. `to_be_checked_with` takes a `Checked`, so it can ask for mixed; `to_be_in_viewport_ratio` takes a `Ratio`, `to_have_role` a `Role` and `to_have_level` a `u16`. `to_satisfy` runs a custom `NodeMatcher`.

Text arguments take anything that converts to `TextMatch`: a `&str` is the whole text exactly, `TextMatch::contains(..)` a substring and `TextMatch::regex(..)` a pattern. `to_contain_text` turns a whole-text match into a substring match with the same flags. `to_have_value` takes a `ValueMatch`: text, a number, or `ValueMatch::within(value, tolerance)`.

`to_be_attached`, `to_be_visible`, `to_be_hidden`, `to_have_count` and `to_have_texts` take absence as an answer. The others need a node, and a state no source reports is unknown, which is retried and becomes `StateUnknown` at the deadline. Visual and semantic snapshots, `to_match_image` and `to_match_semantic`, are methods on the handle itself; the [Snapshots](snapshots.md) reference has them.

## Options

Every expectation, widget or not, takes `.timeout(d)` (virtual time; 5 seconds by default), `.during(d)` (hold for the whole window), `.message(text)` (a line of context in the report) and `.not()`, also written `!expect(..)`. `Expect::soft()` returns a `Soft`, which has the same matchers and records a failure instead of returning it; `MessagesExpect::soft()` returns `SoftMessages`. `Harness::finish` reports soft failures together.

## Harness expectations

<!-- generated:harness-matchers:start -->
| Method | Returns | Matcher | Passes when |
|---|---|---|---|
| `h.expect_messages()` | `MessagesExpect` | `to_contain(message)` | A message equal to this one arrived. |
| | | `to_match(pattern)` | A message matching the pattern arrived. |
| | | `to_match_count(pattern, count)` | Exactly `count` messages match the pattern. |
| | | `to_match_in_order(patterns)` | Messages matching each pattern arrived in this order. |
| | | `to_be_empty()` | No message arrived. |
| `h.expect_clipboard()` | `ClipboardExpect` | `to_have_text(text)` | The standard clipboard holds matching text. |
| | | `to_have_primary_text(text)` | The primary selection holds matching text. |
| | | `to_be_empty()` | The standard clipboard is empty. |
| `h.expect_tasks()` | `TasksExpect` | `to_be_idle()` | No task is running; held tasks count as idle. |
| | | `to_have_pending::<T>()` | A task with this name is in flight, held or not. |
| | | `to_have_held::<T>()` | A task with this name is held. |
| | | `to_have_pending_count(count)` | This many tasks are in flight. |
| `h.expect_windows()` | `WindowsExpect` | `to_have_count(count)` | This many windows are open. |
| | | `to_have_title(title)` | The window's title matches. |
| | | `to_have_theme_mode(mode)` | The window's theme resolves to this mode. |
| `h.expect_state(project)` | `StateExpect` | `to_equal(expected)` | The projected value equals `expected`. |
| | | `to_satisfy(check)` | The projected value satisfies `check`. |
<!-- generated:harness-matchers:end -->

`MessagesExpect::since(Mark)` starts the log after `h.mark()`, and `WindowsExpect::window(id)` narrows window matchers to one window. A `MessagePattern` comes from `message!(Message::Opened(_))` or `message!(Message::Opened(id) if *id == wanted)`, and prints as its source text in a report. A failing message expectation shows the last `SHOWN_MESSAGES` (20) messages. Task expectations count live tasks other than subscriptions: a named task by its name, an unnamed one only when it is not just carrying a named one.

## Errors

A failed expectation is `ExpectError`: `Failed { report, check, earlier }`, with the printed report, the `CheckError` behind it and any soft failures recorded before it, or `Soft(..)` for the list `finish` returns. `icedwright::Error::Expect` wraps it. The [Errors](errors.md) page has the report format.

## The pure half

`icedwright_check::assertion` has every built-in matcher as an `Assertion` value. `Assertion::evaluate(tree, locator)` returns an `Evaluation` for one attempt: its `Outcome` (`pass`, `expected`, `received`, built with `Outcome::new`, `Outcome::compare` or `.detail(..)`), the match count, the nearest near miss, the resolved path, the locator's diagnosis, and `blocked` when the attempt can count neither way, as `Blocked::NotAttached` or `Blocked::Unknown`. `Evaluation::wanted(negated)` says whether the attempt passes under `not()` or without it, and `Assertion::expected` prints what it wants. `STATE_REMEDY` is the hint printed when a state is unknown. `evaluate_matcher` does the same for a `NodeMatcher`, handing it a `NodeView` with `node()`, `text()`, `descendants()`, `window()`, `tree()` and `resolution()`.

`icedwright_check::expectations` holds the halves of the harness expectations as plain functions returning an `Outcome`. Messages go through the `Pattern` trait, which `MessagePattern` implements: `contains`, `matching`, `match_count`, `in_order` and `no_messages`. Tasks are given as `TaskView { name, held }` to `tasks_idle`, `task_pending`, `task_held` and `task_count`. The clipboard uses `clipboard_text` and `clipboard_empty`; windows, as `WindowView { title, theme_mode }`, use `window_count`, `window_title` and `window_theme`; state uses `state_equal` and `state_satisfies`.

`icedwright_check::retry` is the loop. `retry(driver, matcher, evaluate, policy)` and `retry_with`, which hands the closure the driver for expectations that read the message log, run over any `Driver`: a trait with `settle`, `tree`, `now`, `deadline`, `real_now`, `wait(deadline, began)` and `wait_external(began)`, which the loop calls at the deadline while declared sources are live and which by default reports none, and its own `Instant`, `Duration`, `RealInstant` and `Error` types. The harness and the remote client each implement it. `RetryPolicy::new(timeout)` holds the timeout, `during` and `negated`; a pass is `Passed { at, attempts }`, and each wait reports `Waited` with where it ended, when the app went idle, the external sources and whether the real-time ceiling was reached.
