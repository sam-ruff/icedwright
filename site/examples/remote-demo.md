---
title: remote-demo
description: What the app demonstrates and which guides use it.
---

# remote-demo

`remote-demo` is the app the remote client's end-to-end tests launch as a real binary: two windows ("Remote demo" and "Remote demo details"), a "New item" text box with Add and Clear buttons, an "Items" list, an iced-cube dropdown named "Sort", an iced-cube timeline named "Moments" whose six steps sit unevenly along the track by time, a Ctrl+K shortcut through iced-cube's `keys::subscription()`, and a Load button whose task waits on a Unix socket. It is built with the probe's `remote` feature, so it is the example for [Driving a running app](../guides/driving-a-running-app.md) and [Agents and MCP](../guides/agents-and-mcp.md).

Every control is wrapped in `semantic(..)` with a role, a name and a typed test id from its `Ids` enum, which derives `TestId`, so tests find "Add" by `role::Button` and the dropdown by `role::ComboBox`. The timeline needs no wrapper: iced-cube's `icedwright` feature makes it report itself as a slider named by its label, whose value is the picked step's index. Its messages derive `Messages`.

Its `main` opts in to the endpoint only when the `remote` feature is on, and registers its one named task as resolvable:

```rust
--8<-- "remote-demo/src/main.rs"
```

The `Load` task is declared next to the code that reads the socket:

```rust
--8<-- "remote-demo/src/gate.rs:load-task"
```

`REMOTE_DEMO_GATE` names the socket. A test binds it, clicks Load, sees "Loading" appear, accepts the app's connection and writes a line, and the line arrives in the list as an item; the wait is for the app to connect, which only happens after the click. Another test holds `Load` with `app.tasks().hold::<Load>()`, takes the task with `next_task`, and resolves it with a string, without any socket. The gate itself is the `Gate` trait, mocked with mockall in the app's unit tests.

The end-to-end tests live in `icedwright-remote`'s `tests/remote_demo.rs` rather than in this package, because they drive the binary from outside. They open real windows, so they are ignored by default:

```sh
cargo build -p examples-remote-demo --features remote
scripts/with-display.sh wayland cargo nextest run -p icedwright-remote --profile display --run-ignored only
```

They cover adding an item, picking "Newest first" in the dropdown overlay, `set_value` landing on a step of the "Moments" timeline that the evenly mapped click misses, through the window root and through the OS keyboard, the iced-cube shortcut through the OS keyboard and through the window root, which iced-cube's `icedwright-remote` feature passes on to `keys::subscription()`, loading through the socket, holding and resolving the task, a screenshot of the second window, and a second client that can read the tree but gets `busy` when it tries to drive.
