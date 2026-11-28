---
title: Studio
description: "icedwright-studio as a library: its state, services, models, step viewer and design tokens."
---

# Studio

`icedwright-studio` is an iced 0.14 app built from iced-cube 0.0.18 components, with a library target so its own tests drive it with icedwright. `program(services, start, appearance)` builds it; `Studio` is the state and `Message` its messages. The [Debugging a failure](../guides/debugging-a-failure.md) guide describes using it; this page lists what the library exposes.

Studio starts in a `StartMode` (`Empty`, `Trace`, `Attach`, `Headed`, `Review` or `Coverage`), in an `Appearance` (`Light` or `Dark`, read by `parse` from `ICEDWRIGHT_STUDIO_THEME` and flipped by `toggled`), and switches between the `Mode`s `Trace`, `Headed`, `Inspector`, `Recorder`, `Review` and `Coverage`, each with a `label` and a `purpose`. `Studio::new` takes the services, the start mode and the appearance; `title`, `theme`, `mode`, `appearance`, `shows_shortcuts` and `notice` read its state, where a `Notice` is the status bar's note about what just happened. `subscription` delivers key presses no widget took and the slow-motion clock.

Each mode's state has its own reader: `trace` gives a `TraceView` (its `steps` and a `Viewer`), `headed` a `HeadedView`, `inspector` an `InspectorView`, `recorder` a `RecorderView`, `review` a `ReviewView` (with `chosen`), and `coverage` a `CoverageView`. A `HeadedView` has one `HeadedTest` per connection; `shown` is the test on screen and `steps` its steps. A `HeadedTest` starts with `new` from what `hello` sent and keeps every step; `live_frame` and `live_tree` are what it shows now, `status` is a `HeadedStatus` (`Running`, `Paused`, `Passed` or `Failed`, each with a `label` and a `tone`), and `hold` is the slow-motion time unless Run to end turned it off. Frames are `FrameImage`s, whose `rgba` gives the pixels; errors are `StudioError`.

## Services

Everything outside the window goes through `Services`, injected at construction, so tests swap each one for a fake:

| Service | Real implementation | Does |
|---|---|---|
| `TraceSource` | `FsTraces` | reads trace files |
| `RemoteConnector` | `SocketConnector`, with `pick_socket` choosing among sockets | returns a `LiveHandle` over a `LiveApp`, which takes a `LiveSnapshot` or reports `Observed` input |
| `HeadedListener` | `SocketHeadedListener`, or `NoHeaded` when headed mode is off | accepts headed tests and sends replies |
| `PendingSnapshots` | `FsSnapshots`, from `new` or `from_env` | lists, accepts and rejects pending snapshots |
| `CoverageSource` | `FsCoverage` | reads coverage files |
| `Exports` | `FsExports::new`, rooted at `ICEDWRIGHT_OUT_DIR` | writes exports; `root` is where exports of headed tests go |

An export is `Contents`: `Bytes` written as they are, or a `Frame` encoded as PNG inside `write`'s own future, by `into_bytes`, so encoding never runs in `update`. The `args` module parses the command line into `Args` with `parse`, and `USAGE` is its help text.

## Models

The `model` module turns a `TraceReader` into a `TraceModel` (`load` from bytes, or `from_reader`) that parses every tree and decodes every frame once. Its `first_failure`, `failed` and `duration` describe the whole trace, and `attachments` holds an `Attachment` per attached file, decoded as an image or text with a `size_label`. Each step is a `StepModel`, built with `new` from its step, trees and frames; the headed listener builds the same type, so the trace viewer and headed mode share it. `title` gives a list row's verb and detail, `locator` the selector it used, `action_point` where it pressed, `acted_on` the outline, `duration` how long it took in virtual time, `failure` its error, `failed` whether it failed, and `location` its place in the test. Its `Category` picks the row's icon, and its `Source` holds the file's lines (shared through `lines_of`), with `current` for the step's line and `around` for the lines either side. `step_label`, `origin_label` and `task_change_label` print a step kind, a message origin and a task change.

The `inspect` module is the pure picking: `pick` at a point and `picked` for a node give a `Picked` with its `recommended` locator and each `Candidate` with its match count, part of an `Inspection`; `query` matches typed text and returns a `Query`.

The `review` module's `read_pending` reads everything waiting under an output directory into a `Pending`: one `ReviewEntry` per visual snapshot, with its baseline, render and diff decoded once, its row `label` and its diff `score`, and a count of semantic snapshots. The `coverage` module turns a `CoverageFile` into a `CoverageReport` (`load` from bytes, or `of` a parsed file), with a `VariantCoverage` per produced variant and a `NodeRow` per node, acted on or not, whose `label` is its path and actions.

## The step viewer

The `viewer` module is the state the trace viewer and the headed view share. A `Viewer` holds the selected step, the step the filmstrip previews, the `SnapshotTab` (`Action`, `Before`, `After` or `Compare`, each with a `label` and a `key`), the `DetailTab` (`Call`, `Log`, `Tasks`, `Messages`, `State`, `Tree`, `Locator`, `Source` or `Attachments`), the locator picker, the actions filter and, for narrow windows, the `NarrowPane` shown (`Actions`, `Snapshot` or `Details`). Its `update` applies a `ViewerMessage` over any slice of steps and is pure, so it is unit tested without a window. `select` clamps a selection, `shown_index` and `shown` give what the snapshot draws as a `Shown` (frames, tree, point and caption), `outlines` gives each `Outline` with its `Mark` (`Target`, `Hovered`, `Picked` or `Match`), `query` matches the typed locator, `visible` applies the filter, and `copy_text` is what Copy puts on the clipboard, written with `sel_code`.

The filmstrip and the image compare are studio's own widgets until iced-cube releases its timeline and image compare; they are drawn from iced-cube's tokens so the swap changes no colours.

## Keys and exports

The `keys` module holds one table, `BINDINGS`, of every `Binding` with its `Scope` (`Global`, `Steps` or `Headed`, each with a `label`), its keys and its action. `shortcut` resolves a key press in a mode to a `Shortcut`, and `hint` finds the keys printed beside a button by its action, so the hints and the keys cannot drift apart. A headed `Control` is `ResumeOrPause`, `StepOver`, `StepInto` or `RunToEnd`.

The `export` module is pure: `step_list` writes the steps as a Markdown table, `duration` prints a virtual duration, `png` encodes a shown frame, `beside_trace` and `for_headed` say where exports go, `file_stem` turns a test path into a file name, and `snapshot_name` names a saved snapshot.

## Headed link

The `headed` module holds the link's message set until it moves to `icedwright-protocol`. `HeadedMessage` is what a test sends: `hello` with the boot tree and, when `carries_frame` says so, the boot frame; `paused` with the next step's kind and depth; `step` with the tree when it changed and its frame; and `finished`. `HeadedReply` is studio's answer: `continue`, `step_into`, `run`, `ack` and `pause`. Messages are framed with `encode` and read back with `HeadedDecoder::push` into `Incoming` values (`bare` for one without a frame). `SocketHeadedListener::new` listens on `SOCKET`, and `events` turns each `ConnectionId`'s traffic into `HeadedEvent`s, building each step's `StepModel` off the UI thread with a `Connection` carrying the tree and frame before it, and each pause's `PausedAt`, whose `describe` is the banner's text.

## Design tokens

The `style` module is studio's design system on top of iced-cube's `Tokens`. `light` and `dark` build the two themes: iced-cube's, with an indigo primary on a faintly tinted page, and a deep blue-black in dark. The `space` module is the 4 px spacing scale (`XXS`, then `XS`, `SM`, `MD`, `LG` and `XL` at 4, 8, 12, 16 and 24), `size` the five type sizes (`CAPTION`, `CODE`, `BODY`, `TITLE` and `HEADING`, which stops at 20), and `metric` the fixed sizes: `HEADER`, `STATUS` and `ROW` for the page header, the status bar and a list row, `NARROW`, `STEPS_NARROW` and `NARROW_TOOLBAR`, the widths below which a page, the step viewer and a pane's toolbar change layout, and `MIN_WIDTH` and `MIN_HEIGHT`, the smallest window. `MONO` is the bundled JetBrains Mono. A `Tone` (`Success`, `Danger`, `Warning`, `Info` or `Neutral`) gives a `colour` and a faint `wash`, and the surfaces are `app`, `panel`, `well`, `header`, `status_bar`, `row`, `banner`, `kbd`, `tab_indicator` and `rule`, with `muted` and `toned` for text.

`cargo xtask studio-review [--out DIR]` renders every view and state, light and dark, at 1280 by 800 and 420 by 860, for design review.
