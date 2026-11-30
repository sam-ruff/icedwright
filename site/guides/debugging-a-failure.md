---
title: Debugging a failure
description: Traces, studio's trace viewer and locator picker, headed mode and the inspector.
---

# Debugging a failure

A failing test leaves a trace file and prints the command that opens it in studio, icedwright's trace viewer, where every step the test took can be played back frame by frame. This is the report from the `todo` example's deliberately failing expectation, checked by a snapshot test so it cannot drift from what icedwright prints:

```text
--8<-- "todo/tests/snapshots/first_test__a_failing_expect_says_what_it_found.snap"
```

The report says what was expected, what was found, how the locator resolved step by step, every change in what the expectation saw, and whether the app was idle. The screenshot shows the window as the expectation last saw it, with the matched node outlined when there was one. The trace holds the rest.

Studio has six modes in its sidebar, in two groups: Trace and Headed for debugging, Inspector and Recorder for writing tests, and Review and Coverage for checking them. Ctrl+1 to Ctrl+6 switch between them, and `?` lists every keyboard shortcut.

## Traces

Traces are written on failure by default. `ICEDWRIGHT_TRACE=always` keeps one for every test and `off` turns them off. Recording is the same in every mode, frames included, so a trace written because a test failed has a frame before and after every step, and changing the mode never changes what the app does. Traces land under `target/icedwright/traces/`, or under `ICEDWRIGHT_OUT_DIR`, one file per test, capped at 64 MiB (`ICEDWRIGHT_TRACE_MAX_MB`) by dropping frames in a fixed order. In CI, upload `target/icedwright/` as an artefact when a job fails and open the trace locally: it carries the test's source, so no checkout is needed. The [Trace format](../reference/trace-format.md) reference describes what is inside.

Each step records its call log as well: how many frames an action waited for its target to become actionable, what it scrolled, where it pressed, and each attempt an `expect` made. Tasks started, held, released and finished during the step are recorded too. A test can add files of its own, which studio lists under Attachments; the screenshot of a failed `expect` is attached the same way:

```rust
--8<-- "todo/tests/trace_records.rs:attach"
```

## Opening a trace in studio

To see studio with a trace that has every kind of step in it, run the `todo` example's demo, which types an item and clicks Add with the mouse, types another and presses Enter, and ticks the first; with `TODO_RUN_STUDIO_DEMO=1` it also fails:

```sh
TODO_RUN_STUDIO_DEMO=1 cargo test -p examples-todo --test studio_demo
cargo icedwright trace open target/icedwright/traces/examples-todo/the_studio_demo.iwtrace
```

```sh
cargo install icedwright-studio icedwright-cli
cargo icedwright trace open target/icedwright/traces/examples-todo/a_failing_expect_says_what_it_found.iwtrace
```

`cargo icedwright trace open` starts `icedwright-studio trace <file>`, from `ICEDWRIGHT_STUDIO` if it is set and from `PATH` otherwise. Started with no arguments, studio lists the newest traces under `target/icedwright/traces`, or wherever `ICEDWRIGHT_TRACE_DIR`, `ICEDWRIGHT_OUT_DIR` or the workspace's target directory puts them, as `cargo icedwright` finds them; Open a trace (Ctrl+O) uses the desktop's own file dialog, a trace dropped on the window opens too, and a path can be typed. A file that is not a trace says so, with the reader's reason beneath. `ICEDWRIGHT_STUDIO_THEME=dark` opens it dark, and Ctrl+Shift+D switches theme while it runs.

The viewer opens at the first failing step. The failure runs across the top with its reason in one line, such as `Expected visible, received not attached; closest: listitem "Buy milk"`, and a button back to the step. Under that is a filmstrip of each step's frame in step order (an even sample, always with the selected step, when they do not all fit), over a timeline with a tick per step at the virtual time it began, red for a failure, each thumbnail sitting over its tick. A ruler under the timeline reads in the same units as the actions list, and a long idle wait, such as a test advancing the clock by minutes, is drawn short with a `//` break so the busy stretches stay readable. When no virtual time passes, the ticks are spaced evenly and the ruler numbers the steps. Click a thumbnail, or click or drag along the timeline, to move between steps, and hover a thumbnail or the timeline to preview a step without selecting it. Once the timeline has been pressed or reached with Tab, Shift with an arrow and Page Up or Page Down move ten steps at a time. The actions list on the left gives each step's call, the locator it used, how long it took and whether it failed; a long call ends in an ellipsis and shows in full on hover, and a filter narrows the list.

The snapshot fills the rest of the window at the app's own shape. It opens on After, the window each step left, so stepping through shows each step's effect; a step that changed nothing says "No visual change in this step". Action is the moment the step acted: the frame before it, with the node it acted on outlined in red, and its input marked by kind. A mouse action has a red dot and ring where it pressed, and `check` presses the box of a check box rather than the middle of its label; a key press shows its chord, such as `Key Enter`, under the focused node; a fill shows the text it typed; both badges stay inside the frame, and a key press is never drawn as a mouse dot. On a mouse step's Before and After, a small dark dot shows where the mouse was; steps that do not use the mouse show none. When a locator found nothing, the node the failure report names as closest is outlined in amber. Before is the frame before the step, and Compare shows both frames in one of three modes chosen beside the tabs: Slider puts before left of a divider you drag and after right of it, Side by side puts them next to each other, and Overlay blends before over after. Keys 1 to 4 pick the tabs, and the arrow keys keep stepping through the trace while the compare is shown. Fit to pane (0) and Actual size (=) set the zoom, Ctrl and the wheel zoom further, and the wheel pans a zoomed frame. The details beneath are a dock whose edge drags, and D folds it away to give the snapshot the whole height. Save PNG asks where to save, starting beside the trace, while the status bar says it is choosing; without a desktop portal it saves there without asking, closing the dialog says Not saved, and once saved the status bar offers to open the folder or copy the path.

The tabs under the snapshot are:

| Tab | What it shows |
|---|---|
| Call | the full failure report first, in monospace so its tree lines up, then the call, its locator with a copy button, when it started, how long it took and the point it pressed |
| Log | the call log and each attempt of an `expect`, with the virtual time of each line |
| Tasks | task activity during the step: spawned, held, released, resolved, finished, failed or aborted |
| Messages | the app's messages during the step, each with what produced it |
| State | the state diff, when the test recorded one |
| Tree | the semantic tree after the step, with added and changed nodes marked and removed ones listed |
| Locator | the locator picker |
| Source | the test's source around the call, with its line highlighted |
| Attachments | files the test attached, with a preview and a Save button |

Down and Up, or J and K, move between steps; Home and End go to the first and last, and F to the next failure. Export steps writes the step list as a Markdown table beside the trace, ready for a bug report. Below 760 pixels wide the sidebar becomes a drawer and the viewer shows the actions list, the snapshot or the details one at a time behind a switcher.

## Picking a locator

Press Pick locator, or P, and hover the snapshot: the bar above it shows the best locator for the node under the pointer. Click to pick it, and the Locator tab lists that locator and every alternative that finds exactly the same node, best first, each with a Copy button; Ctrl+C copies the best one. The ranking is the one failure reports use: a test id, then role and name, then label or placeholder, then unique text, then role and name scoped by a named ancestor, and last a positional `nth` with a warning. Clicking a row in the Tree tab picks that node too.

Type a selector string such as `role=button[name="Save"]` into the Locator tab and studio outlines every match in amber and counts them, or says why the text does not parse.

## Debugging from a terminal or an agent

Everything the trace viewer shows can be read without a window, which is how an agent in a terminal debugs a test. `cargo icedwright tests run` runs the tests headless and prints the trace each failing one wrote; `trace show` gives the failure and the step list; `trace step` gives one step's call, log, tasks, messages and source, `--tree` its semantic tree as YAML, and `--frame action --out step.png` the frame it acted on, outlined, as a PNG to look at. `trace locate --at x,y` and `trace query` do what the locator picker does. Add `--json` to any of them for a report with a versioned `schema` field:

```sh
TODO_RUN_STUDIO_DEMO=1 cargo test -p examples-todo --test studio_demo
cargo icedwright trace show target/icedwright/traces/examples-todo/the_studio_demo.iwtrace
cargo icedwright trace step target/icedwright/traces/examples-todo/the_studio_demo.iwtrace 6 --json
cargo icedwright trace step target/icedwright/traces/examples-todo/the_studio_demo.iwtrace 6 --frame action --out step6.png
cargo icedwright trace query target/icedwright/traces/examples-todo/the_studio_demo.iwtrace 6 'role=listitem'
```

The words are studio's own, from the same model, so `reason` reads `Expected visible, received not attached; closest: listitem "Water the beans"` in both. The [Command line](../reference/command-line.md) reference lists every field and exit code; `cargo icedwright review list` and `coverage show` do the same for pending snapshots and coverage.

## Headed mode

Headed mode shows a test in studio while it runs, with controls named after Playwright's inspector. Studio listens on `$XDG_RUNTIME_DIR/icedwright/studio.sock` from the moment the Headed view is first shown, or from launch with `icedwright-studio headed`. When the socket cannot open, for example because `XDG_RUNTIME_DIR` is longer than a Unix socket path allows, the view says why and offers Retry instead of waiting for tests that could never connect. Then run a test with `ICEDWRIGHT_HEADED`:

```sh
icedwright-studio headed &
ICEDWRIGHT_HEADED=step ICEDWRIGHT_SLOW_MO=400ms cargo nextest run -p examples-todo --test first_test
```

Or run it from studio, as Playwright's UI mode does: List tests runs `cargo nextest list` in the workspace studio was started in, a filter narrows the list, and each test's Run button, or Run all for every listed one, runs `cargo nextest run` headed with the command shown beneath the list. Each test shows whether it passed or failed in that run, and the footprints toggle makes runs pause before each test's first step.

`ICEDWRIGHT_HEADED=1` watches and `step` pauses before every step. While a test is paused, the step it waits before is the last row of the actions list, marked next and selected, the Call tab describes it, and the live frame outlines the node it will act on. Resume (F8) lets it run, Pause (F8 again) stops it before its next step, and Step over (F10) runs one step and pauses again. Step into (F11) pauses before steps nested inside the next one; icedwright's own actions, expectations and clock advances never nest, so the button is disabled, and says why, until a pause is already inside a step. Run to end (Shift+F8) stops pausing and drops the slow motion.

Every step stays in the actions list with its own frames, tree and call log once the test moves on or ends, so the same snapshot, tabs and picker work on a headed run as on a trace. Selecting an earlier step stops following the live frame; Back to live returns to it. Once a test ends, the header offers Copy locator, Export steps and Open as trace, which opens the run in the trace viewer.

`ICEDWRIGHT_SLOW_MO=250ms` asks studio to hold each frame that long before it acknowledges it. The test still runs headlessly on virtual time and only waits for studio's answers, never for a fixed delay, so a headed run writes the same trace as a headless one. With `CI` set, or nothing listening on the socket, the test runs headless and says so in one line. `HarnessConfig::headed`, `slow_mo`, `headed_socket` and `headed_link` set the same things in code, as the [Harness](../reference/harness.md) reference lists.

## The inspector

`icedwright-studio attach` connects to a running app's remote endpoint (see [Driving a running app](driving-a-running-app.md); the app needs the probe's `remote` feature and `ICEDWRIGHT_REMOTE=1`) and shows its tree and a frame. Without `--socket` it picks the only socket under `$XDG_RUNTIME_DIR/icedwright/`, other than studio's own, and when several apps are running it lists their sockets and asks for `--socket`. Hovering the frame shows the locators for the node under the pointer and clicking picks one, with the same ranking and typed-locator highlighting as the trace viewer's picker.

Studio's inspector picks in its own copy of the frame. The probe also has a pick mode that outlines the node under your real pointer inside the app's window, which a client turns on with `inspect`, but studio does not use it yet.

## Reviewing snapshots

`icedwright-studio review` lists the visual snapshots that failed or have no baseline under `target/icedwright/`, or under `--out-dir`, and shows each one's baseline beside the new render, with the changed pixels drawn over the render until the layers button turns them off. Accept writes the render as the new baseline and Reject drops it, through the same rules as `cargo icedwright review` in the terminal, which the [Command line](../reference/command-line.md) reference covers. Pending `insta` semantic snapshots are counted but left to `cargo insta review`.

## Coverage

`icedwright-studio coverage <file.json>` reads one test's coverage file or the report `cargo icedwright coverage merge` writes. It shows what share of message variants and interactive nodes the tests reached, lists the variants produced with counts and the ones never produced, and the nodes acted on with the actions used beside the interactive nodes no test touched. [Exploring and coverage](exploring-and-coverage.md) explains how the files are written.

When a test fails because a widget could not be found, [Finding widgets](finding-widgets.md) explains each part of the locator diagnosis, and [Recording a test](recording-a-test.md) uses the same studio window to write a test from a session. The [Studio](../reference/studio.md) reference describes studio as a library.
