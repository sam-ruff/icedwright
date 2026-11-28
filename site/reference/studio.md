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
| `Desktop` | `PortalDesktop` | the desktop's file dialogs through the XDG portal (`pick_trace`, `save_as`) and `open_folder` |
| `TestRunner` | `NextestRunner`, in the workspace studio started in | `list`s the workspace's tests and `run`s a `RunRequest` headed, reporting each `RunEvent` |

`TraceSource::discover` lists the traces under the output directory, newest first, for the trace page. `HeadedListener::listen` reports `Listening` once its socket is open, or `Failed` with the reason, such as a socket path longer than `SOCKET_PATH_MAX` (`check_socket_path` says so); studio keeps that in `HeadedView::listener` as a `Listener` and starts listening when the Headed view is first shown. The `runner` module also holds the pure parts the real runner uses: `list_args`, `run_args` and `command_line` build the commands studio shows and runs, `parse_list` reads `cargo nextest list`'s JSON into `TestCase`s (whose `id` is the binary and name as nextest prints them, and whose `is` matches a headed test reporting its function name), and `parse_status` reads a test's outcome from a status line. `HeadedView::workspace` is the `WorkspaceTests` panel's state, with each test's `TestResult`.

An export is `Contents`: `Bytes` written as they are, or a `Frame` encoded as PNG inside `write`'s own future, by `into_bytes`, so encoding never runs in `update`. The `args` module parses the command line into `Args` with `parse`, and `USAGE` is its help text.

## Models

The `model` module turns a `TraceReader` into a `TraceModel` (`load` from bytes, or `from_reader`) that parses every tree and decodes every frame once. Its `first_failure`, `failed` and `duration` describe the whole trace, and `attachments` holds an `Attachment` per attached file, decoded as an image or text with a `size_label`. Each step is a `StepModel`, built with `new` from its step, trees and frames; the headed listener builds the same type, so the trace viewer and headed mode share it. `title` gives a list row's verb and detail, `locator` the selector it used, `action_point` where it pressed, `acted_on` the outline, `closest` the node a failed locator came nearest to, `duration` how long it took in virtual time, `failure` its error, `failed` whether it failed, and `location` its place in the test. `FailureSummary::parse` reads a failure report's headline, expected and received values and closest node (`closest_node` is its last path segment), and `reason` puts them in one line for the failure banner; `open_error` says why a file did not open as a trace. Its `Category` picks the row's icon, and its `Source` holds the file's lines (shared through `lines_of`), with `current` for the step's line and `around` for the lines either side. `step_label`, `origin_label` and `task_change_label` print a step kind, a message origin and a task change.

The `inspect` module is the pure picking: `pick` at a point and `picked` for a node give a `Picked` with its `recommended` locator and each `Candidate` with its match count, part of an `Inspection`; `query` matches typed text and returns a `Query`.

The `review` module's `read_pending` reads everything waiting under an output directory into a `Pending`: one `ReviewEntry` per visual snapshot, with its baseline, render and diff decoded once, its row `label` and its diff `score`, and a count of semantic snapshots. The `coverage` module turns a `CoverageFile` into a `CoverageReport` (`load` from bytes, or `of` a parsed file), with a `VariantCoverage` per produced variant and a `NodeRow` per node, acted on or not, whose `label` is its path and actions.

## The step viewer

The `viewer` module is the state the trace viewer and the headed view share. A `Viewer` holds the selected step, the step the filmstrip previews, the `SnapshotTab` (`Action`, `Before`, `After` or `Compare`, each with a `label` and a `key`), the `DetailTab` (`Call`, `Log`, `Tasks`, `Messages`, `State`, `Tree`, `Locator`, `Source` or `Attachments`), the locator picker, the actions filter and, for narrow windows, the `NarrowPane` shown (`Actions`, `Snapshot` or `Details`). Its `update` applies a `ViewerMessage` over any slice of steps and is pure, so it is unit tested without a window. `select` clamps a selection, `shown_index` and `shown` give what the snapshot draws as a `Shown` (frames, tree, point and caption), `outlines` gives each `Outline` with its `Mark` (`Target`, `Hovered`, `Picked`, `Match` or `Closest`), `query` matches the typed locator, `visible` applies the filter, and `copy_text` is what Copy puts on the clipboard, written with `sel_code`. The viewer also keeps whether the details dock is open and the snapshot's zoom, fitted or a scale within `ZOOM_RANGE`.

The filmstrip and the image compare are studio's own widgets until iced-cube releases its timeline and image compare; they are drawn from iced-cube's tokens so the swap changes no colours.

## Second and third review rounds

`TraceSource::discover` gives each recent trace as a `FoundTrace` (path, age and whether its test failed), at most `RECENT` of them. `Desktop::save_as` answers with a `SaveAnswer`: `Chosen`, `Cancelled`, or `NoDialog` when no desktop portal runs, when studio saves at the suggested path. Watch mode follows a `SourceWatcher`, the real one a `NotifyWatcher` over the workspace that reports changes `is_source` accepts: Rust sources and manifests outside `target`. The `runner` module's `OutputReader` reads each line nextest prints, giving it to the test whose `output_heading` came before it, so `RunEvent::Output` keeps each test's stdout and stderr and the run's own, compile errors included. `export::headed_trace` writes a `HeadedRun` as a trace file. The `highlight` module's `tokens` splits a line of Rust into tokens of each `Kind` for the code views, and `colour` gives each kind's colour. `OutputReader::read` turns one line of nextest's output into its events.

A step's `marker` says how its input is drawn: a `Marker::Pointer` at the point a mouse action pressed, `Marker::Keys` with the chord a key press sent, or `Marker::Typed` with the text a fill typed; `uses_pointer` tells mouse actions from keyboard ones, so a key press is never a mouse dot. `pointer_before` is where the mouse rested before a step. `visual_change` says whether a step's frames differ; when they do not the snapshot's caption adds `NO_CHANGE`. The viewer opens on the After tab, and `SnapshotTab::meaning` is the line beside the tabs saying what each shows. `viewer::positions` places steps along the filmstrip by virtual time, keeping steps at one instant apart, and `ruler_marks` gives the ruler's labelled marks.

## Keys and exports

The `keys` module holds one table, `BINDINGS`, of every `Binding` with its `Scope` (`Global`, `Steps` or `Headed`, each with a `label`), its keys and its action. `shortcut` resolves a key press in a mode to a `Shortcut`, and `hint` finds the keys printed beside a button by its action, so the hints and the keys cannot drift apart. A headed `Control` is `ResumeOrPause`, `StepOver`, `StepInto` or `RunToEnd`.

The `export` module is pure: `step_list` writes the steps as a Markdown table, `duration` prints a virtual duration, `count` a number with its noun in the right plural, `png` encodes a shown frame, `beside_trace` and `for_headed` say where exports go, `file_stem` turns a test path into a file name, and `snapshot_name` names a saved snapshot.

## Headed link

The `headed` module holds the link's message set until it moves to `icedwright-protocol`. `HeadedMessage` is what a test sends: `hello` with the boot tree and, when `carries_frame` says so, the boot frame; `paused` with the next step's kind and depth; `step` with the tree when it changed and its frame; and `finished`. `HeadedReply` is studio's answer: `continue`, `step_into`, `run`, `ack` and `pause`. Messages are framed with `encode` and read back with `HeadedDecoder::push` into `Incoming` values (`bare` for one without a frame). `SocketHeadedListener::new` listens on `SOCKET`, and `events` turns each `ConnectionId`'s traffic into `HeadedEvent`s, building each step's `StepModel` off the UI thread with a `Connection` carrying the tree and frame before it, and each pause's `PausedAt`, whose `describe` is the banner's text.

## Design tokens

The `style` module is studio's design system on top of iced-cube's `Tokens`. `light` and `dark` build the two themes: iced-cube's, with an indigo primary, and a deep blue-black in dark. Every page sits on one surface, with regions told apart by hairlines rather than boxes. The `space` module is the 4 px spacing scale (`XXS`, then `XS`, `SM`, `MD`, `LG` and `XL` at 4, 8, 12, 16 and 24), `size` the type sizes (`CAPTION`, `CODE`, `BODY`, `TITLE` and `HEADING`, from 12 to 16, as dense as a browser's devtools), and `metric` the fixed sizes: `HEADER`, `STATUS`, `ROW`, `STRIP` and `PROPERTY` for the page header, the status bar, a list row, a pane's strip of tabs and tools, and a property row, `NARROW`, `STEPS_NARROW` and `NARROW_TOOLBAR`, the widths below which a page, the step viewer and a pane's toolbar change layout, and `MIN_WIDTH` and `MIN_HEIGHT`, the smallest window. `MONO` is JetBrains Mono and `SANS` Inter, both bundled into the binary through `FONTS`, so a real window draws what the harness renders. A `Tone` (`Success`, `Danger`, `Warning`, `Info` or `Neutral`) gives a `colour`, moved towards the text colour until it reads at WCAG AA on every surface, and a faint `wash`; `muted_ink` is secondary text held to the same contrast. The surfaces are `app`, `panel`, `strip`, `canvas`, `well`, `header`, `status_bar`, `row`, `banner`, `kbd`, `tab_indicator` and `rule`, with `muted` and `toned` for text.

`cargo xtask studio-review [--out DIR]` renders every view and state, light and dark, at 1280 by 800 and 420 by 860, for design review.
