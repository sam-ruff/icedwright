---
title: Agents and MCP
description: Let an agent drive and inspect your app through icedwright-mcp.
---

# Agents and MCP

`icedwright-mcp` is an MCP server that lets an AI agent drive a running iced app the way Playwright MCP drives a browser: it takes a snapshot of the semantic tree, reads element refs from it, and clicks, fills and checks by ref. It speaks JSON-RPC over stdio, one message per line, and MCP protocol versions 2025-06-18 and 2024-11-05; a client that asks for any other version is offered 2025-06-18. It drives apps through `icedwright-remote`, so the app needs the probe's `remote` feature exactly as [Driving a running app](driving-a-running-app.md) describes, and the same Unix-only limit and security rules apply. To debug a test that already failed, an agent needs no server: `cargo icedwright tests run` and `cargo icedwright trace` read its trace from the terminal, as [Debugging from a terminal or an agent](debugging-a-failure.md#debugging-from-a-terminal-or-an-agent) shows.

The server starts only programs you list. Each `--allow` names one binary that the `app_launch` tool may run:

```sh
cargo install icedwright-mcp
cargo build --features remote
icedwright-mcp --allow target/debug/my-app
```

An MCP client configuration that starts it:

```json
{ "mcpServers": { "my-app": { "command": "icedwright-mcp",
  "args": ["--allow", "target/debug/my-app"] } } }
```

`app_launch` always sets `ICEDWRIGHT_REMOTE`, so the endpoint opens without the agent touching the environment. `app_attach` connects to an app someone already started with `ICEDWRIGHT_REMOTE=1`, by socket path or by the app's name under `$XDG_RUNTIME_DIR/icedwright/`. A debug build is what you want here: a release build refuses to open the endpoint unless it was built with the probe's `remote-in-release` feature.

## Snapshots and refs

`snapshot` returns every window's tree as YAML, the same text a semantic snapshot shows, with `[ref=eN]` on each node an agent can act on. For the `remote-demo` example it has roughly this shape (the ref numbers follow the tree, and change with it):

```yaml
- window "Remote demo" [window=0]:
  - textbox "New item" [ref=e3]
  - button "Add" [ref=e4]
  - button "Clear" [ref=e5]
  - list "Items"
  - combobox "Sort" [ref=e7]: Oldest first
  - button "Load" [ref=e8]
```

Refs belong to one snapshot. An action on a ref sends guarded input, so a ref from an older snapshot either still points at the same node or fails with "the app changed, take a new snapshot". Every action returns the next snapshot, so an agent rarely needs to ask for one.

## What an agent can do

`click`, `fill`, `press`, `hover` and `drag` act; `screenshot` returns a PNG of a window or one element; `expect` retries a matcher such as `to_have_text` until it holds or 30 seconds pass, and its failure names the nearest match, as a test's would; `wait_for` waits for text to appear or go. `generate_test` writes the session so far as Rust, either against the in-process harness or against `icedwright-remote`, with the agent's description of each element as a comment above its action. Nothing in icedwright's suite compiles that output yet, so read it before you commit it. The [MCP tools](../reference/mcp-tools.md) reference lists every argument.

An agent's arguments are checked before anything reaches the app. A key goes through the chord parser, a selector through the locator parser, and an assertion that needs a capability (`to_be_checked`) is checked against the target's role. A failure is an MCP tool error whose message starts with the argument's JSON path, such as `press.key` or `click.modifiers[0]`, so the agent can correct the call.

## What stays real

The agent drives a real process on the real clock. Clipboard, file dialogs and the network are not faked, and the endpoint is the same one a test uses, so give an agent a build that works in throwaway data. One client at a time may send input to a window; a second client, such as studio watching the same app, can read trees and screenshots and gets `busy` if it tries to act. Keys that only a subscription reads, such as iced's `keyboard::listen`, reach the app only if it merges the probe's `synthetic_keys()` into that subscription ([Driving a running app](driving-a-running-app.md#keys-for-subscriptions) shows how), or through the OS keyboard on X11, until the `window-simulate` change lands in iced; the [Status](../status.md) page tracks it.
