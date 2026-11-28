---
title: MCP tools
description: Every tool icedwright-mcp offers.
---

# MCP tools

Each tool's argument struct in `icedwright-mcp` derives its JSON schema, so the list an agent receives and the arguments the server parses come from one definition. That list is pinned by an insta snapshot in the crate, and `cargo xtask gen-docs mcp` writes the tables below from the same snapshot, so they show exactly what an agent is sent. Unknown arguments are refused. Every tool except `app_launch` and `app_attach` takes an optional `app`, the app id, which defaults to the app launched or attached most recently. The [Agents and MCP](../guides/agents-and-mcp.md) guide shows how they fit together.

Every action returns the next snapshot, so an agent rarely needs to ask for one. `element` is a description of the target in words, kept in the session log and written as a comment above the action by `generate_test`. `app_launch` only starts programs on the server's `--allow` list, and `press` parses its chord with the run-time chord parser.

## Every tool

<!-- generated:mcp:start -->
| Tool | What it does |
|---|---|
| `app_launch` | Start an app from the server's allowlist with the remote endpoint on. |
| `app_attach` | Connect to an app already listening, by socket path or app name. |
| `app_close` | Close an app; a launched app exits. |
| `snapshot` | The app's semantic tree as YAML. Nodes an agent can act on carry [ref=eN]. |
| `click` | Click an element by its ref from the latest snapshot. Returns the next snapshot. |
| `fill` | Replace a text box's text. Returns the next snapshot. |
| `press` | Press a key chord such as Control+S. Returns the next snapshot. |
| `hover` | Move the pointer over an element. Returns the next snapshot. |
| `drag` | Drag one element onto another. Returns the next snapshot. |
| `screenshot` | A PNG of the window, or cropped to one element. |
| `expect` | Retry an assertion until it holds; the failure names the nearest match. |
| `wait_for` | Wait for text to appear or go, or a locator to reach a state. Returns the snapshot. |
| `generate_test` | Rust code that replays the session so far. |

### `app_launch`

Start an app from the server's allowlist with the remote endpoint on.

| Argument | Type | Required | Description |
|---|---|---|---|
| `command` | string | yes | The program, which must be on the server's allowlist. |
| `args` | list of string | | Its arguments. |
| `env` | map of string | | Extra environment variables. |

### `app_attach`

Connect to an app already listening, by socket path or app name.

| Argument | Type | Required | Description |
|---|---|---|---|
| `app` | string | | Or the app's name, looked up in `$XDG_RUNTIME_DIR/icedwright/`. |
| `socket` | string | | The socket path. |

### `app_close`

Close an app; a launched app exits.

| Argument | Type | Required | Description |
|---|---|---|---|
| `app` | integer | | The app id, or the latest app. |

### `snapshot`

The app's semantic tree as YAML. Nodes an agent can act on carry [ref=eN].

| Argument | Type | Required | Description |
|---|---|---|---|
| `app` | integer | | The app id, or the latest app. |
| `window` | integer | | Only this window. |

### `click`

Click an element by its ref from the latest snapshot. Returns the next snapshot.

| Argument | Type | Required | Description |
|---|---|---|---|
| `element` | string | yes | What the element is, in words, for the session log. |
| `ref` | string | yes | The element's ref from the latest snapshot, such as `e5`. |
| `app` | integer | | The app id, or the latest app. |
| `button` | `left`, `right` or `middle` | | The button, left by default. |
| `modifiers` | list of string | | Modifiers held, such as `Control`. |

### `fill`

Replace a text box's text. Returns the next snapshot.

| Argument | Type | Required | Description |
|---|---|---|---|
| `element` | string | yes | What the element is, in words. |
| `ref` | string | yes | The element's ref. |
| `text` | string | yes | The new text. |
| `app` | integer | | The app id, or the latest app. |
| `submit` | boolean | | Press Enter afterwards. |

### `press`

Press a key chord such as Control+S. Returns the next snapshot.

| Argument | Type | Required | Description |
|---|---|---|---|
| `key` | string | yes | A chord such as `Control+S` or `Enter`. |
| `app` | integer | | The app id, or the latest app. |

### `hover`

Move the pointer over an element. Returns the next snapshot.

| Argument | Type | Required | Description |
|---|---|---|---|
| `element` | string | yes | What the element is, in words. |
| `ref` | string | yes | The element's ref. |
| `app` | integer | | The app id, or the latest app. |

### `drag`

Drag one element onto another. Returns the next snapshot.

| Argument | Type | Required | Description |
|---|---|---|---|
| `element` | string | yes | What the element is, in words. |
| `ref` | string | yes | The dragged element's ref. |
| `target_ref` | string | yes | The ref of the element it is dropped on. |
| `app` | integer | | The app id, or the latest app. |

### `screenshot`

A PNG of the window, or cropped to one element.

| Argument | Type | Required | Description |
|---|---|---|---|
| `app` | integer | | The app id, or the latest app. |
| `ref` | string | | Crop to this element. |

### `expect`

Retry an assertion until it holds; the failure names the nearest match.

| Argument | Type | Required | Description |
|---|---|---|---|
| `assertion` | string | yes | A matcher name, such as `to_be_visible` or `to_have_text`. |
| `app` | integer | | The app id, or the latest app. |
| `locator` | string | | A selector, such as `role=button[name="Save"]`. |
| `not` | boolean | | Reverse the matcher. |
| `ref` | string | | Or an element's ref. |
| `timeout_ms` | integer | | How long to retry, 30 seconds by default. |
| `value` | any JSON value | | The matcher's value, for those that take one. |

### `wait_for`

Wait for text to appear or go, or a locator to reach a state. Returns the snapshot.

| Argument | Type | Required | Description |
|---|---|---|---|
| `app` | integer | | The app id, or the latest app. |
| `locator` | string | | A selector, with `state`. |
| `state` | string | | `visible`, `hidden`, `attached` or `detached`. |
| `text` | string | | Text that should appear. |
| `text_gone` | string | | Text that should go. |
| `timeout_ms` | integer | | How long to wait, 30 seconds by default. |

### `generate_test`

Rust code that replays the session so far.

| Argument | Type | Required | Description |
|---|---|---|---|
| `style` | `harness` or `remote` | yes | Which kind of test. |
| `app` | integer | | The app id, or the latest app. |
<!-- generated:mcp:end -->

## Locators and refs

`locator` is a selector string such as `role=button[name="Save"]`. An `expect` on a `ref` becomes a locator of that node's role and exact name, so the node must have a name. A matcher that needs a capability, such as `to_be_checked`, is checked against the ref's role, or the locator's last `role=` step, before anything is sent to the app. The failure of an `expect` names the nearest match.

`generate_test` writes its code from the recorded steps, but nothing yet compiles it as part of icedwright's own suite, so treat it as a draft to read before committing.

## Errors

A bad argument is a tool error with `isError: true` whose message starts with the argument's JSON path, such as `click.ref`, `press.key` or `click.modifiers[0]`. A ref from an older snapshot that no longer points at the same node fails with "the app changed, take a new snapshot".
