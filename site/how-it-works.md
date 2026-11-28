---
title: How it works
description: The semantic tree, the harness, the turn, virtual time and auto-waiting, in one page.
---

# How it works

icedwright runs your whole iced 0.14 program on the test thread, on a tokio runtime whose clock is paused and starts one virtual day ahead of the real one. It reads what is on screen as a semantic tree of roles, names and states, finds widgets in that tree, and blocks each call until the app has nothing left to do. Five ideas cover the rest of the documentation.

## The semantic tree

iced 0.14 has no accessibility tree, so icedwright builds one from three sources, highest precedence first: annotations your app makes with `icedwright-probe`, annotations a component library such as iced-cube emits, and inference from what built-in widgets already report through `widget::Operation`. The result is a `SemanticTree` with one window root per window, and every node has a role, an accessible name, states such as `checked` or `disabled`, its bounds and a stable path.

This is the annotated todo list, written out as YAML by a test in `examples/todo`:

```yaml
--8<-- "todo/tests/snapshots/tree__the_annotated_list_is_pinned_as_yaml.snap"
```

Inference is weak, and this is the caveat to know first. A text input, a text editor, text and a scrollable report enough to be found with no annotation. A plain iced `button` reports itself as a container, so it has no button role; a `checkbox` reports only its label, and radio, toggler, slider and pick list report nothing at all. Wrapping a widget in `semantic(..).role(role::Button)` fixes that with one line, and [Annotating your app](guides/annotating-your-app.md) shows how. [Roles and states](reference/roles-and-states.md) lists what inference sees.

## The harness

`Harness::new(program)` boots the program the way `iced_winit::run` does, opens its main window, starts the boot task and returns once the app has settled. It drives `iced_runtime::UserInterface` itself and renders on the CPU with tiny-skia and bundled fonts, so no window opens and the pixels are the same on every machine. The harness API is synchronous: tests are plain `#[test]` functions returning `icedwright::Result`, and the test never holds the runtime or the clock.

## The turn

The harness works in turns. One turn delivers queued input to the widgets, applies the messages that produced in order, runs `update` and spawns the tasks it returns, rebuilds every window's view, delivers any redraw that is due, and lets every ready task run once. `settle()` repeats turns until one does nothing: no input, no messages, no actions, no frame due, no task polled and no blocking work in flight. Every action and every query settles first, so a click has had its whole effect, including the task it started, by the time `click()?` returns.

## Virtual time

The clock moves only when the app is idle. `advance(duration)` settles, then lets tokio's paused clock jump straight to the next pending timer, settles again, and so on until the target, so every `sleep`, `interval` and `time::every` fires at its exact instant. A test of a half-second debounce takes a few milliseconds of real time and gives the same result on every run and under any load.

Some iced widgets read the real clock instead of the instant in `RedrawRequested`: click counting, tooltip delays, the caret blink and scroll transactions. icedwright neutralises each one where it can (separate clicks are moved at least 6 px apart so iced never merges them) and refuses with a fixed error where it cannot, such as a double click on a plain iced widget. App code that calls `Instant::now()` cannot be intercepted at all. [Time](guides/time.md) has the details and [Status](status.md) lists the iced changes that would remove these gaps.

## Auto-waiting

A locator is a description, not a widget. `h.get_by_role(role::Button).name("Save")` gives a `Handle`, a `Locator` bound to the harness, and nothing is looked up until it acts. Then the handle resolves against a fresh tree, strictly (exactly one node, or an error that lists every match), and waits until the node is visible, unobscured, enabled and still, scrolling it into view first. `expect` works the same way: it re-reads the tree after each settle and retries until the condition holds or its timeout, five virtual seconds by default, runs out. When it gives up, the error says what it expected, what it found, the nearest match and where the screenshot and trace were written. [Finding widgets](guides/finding-widgets.md), [Clicking and typing](guides/clicking-and-typing.md) and [Assertions](guides/assertions.md) cover each step.
