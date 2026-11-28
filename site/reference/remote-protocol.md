---
title: Remote protocol
description: Every typed request, response, notification and error code.
---

# Remote protocol

`icedwright-protocol` is the wire format between the probe's remote endpoint in a running app and a client such as `icedwright-remote`, studio or `icedwright-mcp`. It is version `PROTOCOL = (1, 0)`, on the probe's 0.1 version line, and depends on `icedwright-types` and serde only. Both ends encode JSON with `serde_json`; values only the app can rebuild, such as a task's output, travel as JSON text. Documentation for every type is on [docs.rs](https://docs.rs/icedwright-protocol).

## Framing

A `WireFrame` is a header of `HEADER_LEN` (5) bytes, a 4-byte little-endian payload length and a 1-byte `FrameKind` (0 for JSON, 1 for binary), followed by the payload. A frame over `MAX_FRAME_BYTES` (64 MiB) is refused with `ProtocolError::FrameTooLarge`. `WireFrame::decode` returns `Ok(None)` for a buffer that holds only part of a frame, so a reader can wait for more bytes. A JSON reply that carries binary data says so with an `Attachment` (its byte count and media type, such as `image/x-rgba`), and the binary frame follows it at once.

## Envelopes

A request is a `Call` with a client-chosen `RequestId`, the method name and the request as `params`. The answer is a `Reply` with the same id and a `ReplyBody`, which is either `result` or `error`, the latter an `ErrorBody` of an `ErrorCode` and a message. Several requests may be in flight; input on one window is applied in the order it arrives.

Each request is its own type implementing the sealed `Request` trait, which ties it to one response type and one `METHOD` string, so a client cannot send one request and read another's answer:

```rust
--8<-- "icedwright-protocol/tests/compile_fail/wrong_response_type.rs"
```

```text
--8<-- "icedwright-protocol/tests/compile_fail/wrong_response_type.stderr"
```

Every request is listed once in the crate, which generates `METHODS`, `AnyRequest` (the probe's dispatch over any request, parsed from a method name and params) and `AnyResponse`, and a `const` assertion that no two requests share a method name.

## The handshake

The first request is `Hello`, carrying the client's protocol version, its name and `os_keyboard`. The probe answers `Welcome` with its own version, the app's name, its pid, the iced version, whether semantics are on, and its windows. Each side calls `accepts(peer)`; a different major version is a `VersionMismatch`, sent as `protocol_mismatch` naming both versions, and the connection closes. Minor versions only add optional fields, which readers default. `os_keyboard: true` is refused unless the app was built with the probe's `os-keyboard` feature, and always on Wayland, which has no unattended way to inject keys.

## Requests

| Type | Method | Answer | What it does |
|---|---|---|---|
| `Hello` | `hello` | `Welcome` | the handshake |
| `Snapshot` | `snapshot` | `SnapshotReply` | the raw tree; with `after` set, parked until the generation passes it |
| `Input` | `input` | `Delivered` | events for one window, with an optional `Guard` |
| `Screenshot` | `screenshot` | `ScreenshotHeader` | a window's pixels, as an RGBA attachment |
| `Windows` | `windows` | `WindowList` | every open window |
| `Focus` | `focus` | `Done` | asks for keyboard focus on a window |
| `Drive` | `drive` | `Done` | takes a window's input, optionally ignoring the real pointer |
| `Release` | `release` | `Done` | gives a window's input back |
| `Inspect` | `inspect` | `Done` | turns pick mode on or off for a window; picks arrive as `hovered` |
| `Record` | `record` | `Done` | turns recording of real input on or off; events arrive as `observed` |
| `HoldTask` | `hold_task` | `WireRuleId` | holds tasks of a name |
| `RemoveRule` | `remove_rule` | `Done` | removes a rule and lets go of every task no other rule holds |
| `NextTask` | `next_task` | `WireTaskId` | waits for the next task of a name |
| `ReleaseTask` | `release_task` | `Done` | lets a held task run |
| `ResolveTask` | `resolve_task` | `Done` | completes a task with a `TaskOutput`, `Value` or `Error` |
| `WaitIdle` | `wait_idle` | `Done` | answered once no named task is in flight and the probe has no input, collection or guarded request outstanding |
| `Bye` | `bye` | `Done` | ends the session, releasing every window and rule the client held |

`Done` serialises as `null`. `SnapshotReply` is `Tree` (the generation, the `FrameCount` and one `RawTree` holding every window) or `Unchanged`. `Delivered` lists each event's `WireStatus` (captured or ignored) and a `CursorReading` per layer, the cursor each overlay layer was handed, which the client's covered-target check reads. A `Guard` holds the generation the client decided on, the node's path and its bounds before scrolling; the probe applies guarded input at once when the generation is current, and otherwise only if the window still has a raw node with those bounds (within half a pixel), answering `stale` if not. A `TaskOutput::Error` is read as `{"Err": ..}` of the task's output, so failing a task needs no registration beyond the app's `resolvable::<N>()`. The probe parks a long-poll `snapshot` or `next_task` until something changes; the client gives up at its own deadline and the `wait` field, a `WireDuration`, is not read.

## Notifications

The probe pushes `Notification`s unasked, tagged with `event`: `generation` (a new `Generation` and `FrameCount`), `hovered` (the node under the real pointer in pick mode, as its raw path, and whether this was the picking click), `observed` (a real input event with its generation, for the recorder), `task` (a name, a `WireTaskId` and a `TaskChange`: started, held, released, resolved, finished or failed), `window_opened` and `window_closed`. `Generation` rises whenever `update` handles a message or the root delivers input; the frame count is an atomic each window root increments on every redraw, so counting frames cannot start a redraw loop.

## Ids and events

`Generation`, `FrameCount`, `WindowOrdinal`, `RequestId`, `WireRuleId` and `WireTaskId` are newtypes, so a generation cannot be passed as a frame count. Windows are numbered in order of first appearance, so remote trees and harness trees name them the same way.

`WireEvent` is a serde mirror of the parts of iced's `Event` the probe accepts: `CursorMoved`, `CursorEntered`, `CursorLeft`, `ButtonPressed` and `ButtonReleased` with a `WireButton`, `WheelScrolled` with a `WireScrollDelta`, `KeyPressed` and `KeyReleased` with a `WireKey`, an optional modified key, a `WirePhysicalKey`, a `WireLocation`, `WireModifiers` and text, and `ModifiersChanged`. Traces store input in the same form.

## The raw tree

The `raw` module holds what a live app records, which `icedwright_semantics::infer` turns into a semantic tree in the client; the probe itself has no inference. A `RawTree` is a list of `RawWindow`s, each with its `WindowId`, a `RawWindowInfo` (title, size and scale factor) once one is known, and a root `RawNode`. Every node has a `RawCall` (`Container`, `Scrollable`, `Focusable`, `TextInput`, `Text`, `Annotation`, `Group` or `Overlay`), an optional `WidgetId` (`Name` or `Unique`, read with `WidgetId::from_debug` until iced has `widget::Id::as_str`), its bounds and its children. `RawNode::new`, `with_children` and `with_id` build one. A `RawAnnotation` carries every field an annotation set: its `AnnotationSource` (`App` or `Component`, so stacked annotations know their precedence), role, name, description, tooltip, placeholder, test id, states, a `RawValue` (`Text`, or a `Number` with an optional minimum, maximum and step), and the `RawKey` (`Name` or `Unique`) other nodes use to name it in relations such as `labelled_by`. On the wire a node flattens its call: `{"call":"text","content":..,"bounds":..}`.

## Errors

`ProtocolError` is the crate's one error type: an oversized or malformed frame, a `VersionMismatch`, or an error reply. Its `ErrorCode` values are `protocol_mismatch`, `bad_request` (including a task name the app did not make resolvable), `no_such_window`, `stale`, `not_ready` (a minimised or zero-sized window, with the reason), `busy` (another client is driving the window), `refused` and `internal`. `icedwright-remote` folds it into `RemoteError`, as the [Driving a running app](../guides/driving-a-running-app.md) guide describes.
