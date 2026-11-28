---
title: Coming from iced_test
description: find, click, point_at and .is_err() mapped to locators and expect.
---

# Coming from iced_test

An `iced_test` 0.14 test wraps one `view()` in a `Simulator`, clicks by text, collects the messages the click produced and feeds them back into `update` by hand. An icedwright test hands the harness the whole program instead: the click runs through the real `update`, the tasks it returns run on the harness's executor, and the next query sees the new view without rebuilding anything. This is iced's own counter, tested with icedwright:

```rust
--8<-- "counter/tests/counter.rs:click-twice"
```

The counter's buttons are wrapped in `semantic(..).role(role::Button)`, because a plain iced `button` reports itself as a container and has no role to find it by. If you leave your buttons plain, `h.get_by_text("Increment")` still finds and clicks the label, which is what `iced_test` does today.

## The calls you know

| iced_test 0.14 | icedwright |
|---|---|
| `simulator(view)` per step | `Harness::new(program)` once; it rebuilds the view after every turn |
| `ui.find("Save")` | `h.get_by_text("Save")`, or `h.get_by_role(role::Button).name("Save")` once annotated |
| `ui.find(widget::Id)` | `h.get_by_widget_id("save")`, or a typed `h.get_by_test_id(Ids::Save)` |
| `ui.click("Save")` | `h.get_by_text("Save").click()?`, which waits until the target is visible, enabled and still |
| `ui.point_at(point)` and a press | `handle.click()?`; for a fixed spot inside the node, `handle.click_with(Click::new().position(..))` |
| `ui.typewrite("text")` | `handle.fill("text")?` or `press_sequentially`, on an `Editable` role only |
| `ui.tap_key(key)` | `handle.press(chord!(Enter))?` or `h.keyboard().press(chord!(Ctrl + S))?` |
| `ui.into_messages()` then `update` | nothing: the harness applies messages; `h.messages()` is the log |
| `find(..).is_ok()` | `expect(handle).to_be_visible()?`, which retries in virtual time |
| `find(..).is_err()` for absence | `expect(handle).not().to_be_visible()?` or `to_have_count(0)` |
| `ui.snapshot(&theme)` | `h.to_match_image("name", &Screenshot::new())?` and semantic snapshots, on the [Snapshots](snapshots.md) page |
| `.ice` scripts that `expect` text | ordinary Rust tests |

An `.is_err()` check passes the moment a widget is missing, so it cannot tell "not there yet" from "never there". `expect(..).not()` waits until the widget is gone, and fails with a report if it never goes.

## Seeding state

Messages you used to feed into `update` to set up a test can still be sent, through `dispatch`, before the first action:

```rust
--8<-- "counter/tests/counter.rs:dispatch"
```

Prefer driving the app through its UI where you can, and for replies from a server, hold and answer the app's own named tasks rather than inventing the reply message; [Tasks and side effects](tasks-and-side-effects.md) shows how.

## Reading messages

The harness keeps every message with its value and where it came from, so a test can assert on what the app was told as well as what it shows:

```rust
--8<-- "counter/tests/counter.rs:message-log"
```

`MessageOrigin::Test` marks a dispatched message and `MessageOrigin::Input(window)` one a widget produced. Your message type needs `Clone + Debug`, which `TestProgram` requires.

## Pure logic stays where it is

Unit tests of `update` that never draw anything do not need icedwright, and the counter keeps three of them in its `lib.rs`. Use the harness for what needs the running program: finding, clicking, waiting and the tasks in between. [Your first test](../first-test.md) walks through a whole test, and [Finding widgets](finding-widgets.md) covers the locator API.
