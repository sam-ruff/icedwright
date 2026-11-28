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

```sh
cargo install icedwright-studio icedwright-cli
cargo icedwright trace open target/icedwright/traces/examples-todo/a_failing_expect_says_what_it_found.iwtrace
```

`cargo icedwright trace open` starts `icedwright-studio trace <file>`, from `ICEDWRIGHT_STUDIO` if it is set and from `PATH` otherwise. Started with no arguments, studio shows a field to type a trace's path into. `ICEDWRIGHT_STUDIO_THEME=dark` opens it dark, and Ctrl+Shift+D switches theme while it runs.

The viewer opens at the first failing step, with the failure across the top and a button that goes back to it. Under that is a filmstrip: a thumbnail of each step's frame over a track with a tick per step, red for a failure. Click or drag along it to move between steps, and hover it to preview a step in the snapshot without selecting it. The actions list on the left gives each step's call, the locator it used, how long it took in virtual time and whether it passed, and a filter narrows the list to matching steps.

The snapshot shows the selected step four ways. Action is the frame before the step with the node it acted on outlined in red and a dot where it pressed, as Playwright's action snapshot does. Before and After are the frames either side, and Compare puts before left of a divider you can drag and after right of it. Keys 1 to 4 pick them. Save PNG writes the shown frame beside the trace, in a directory named after it.

The tabs under the snapshot are:

| Tab | What it shows |
|---|---|
| Call | the call, its locator with a copy button, when it started, how long it took, the point it pressed, and the full failure message |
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

## Headed mode

Headed mode shows a test in studio while it runs, with controls named after Playwright's inspector. Start `icedwright-studio headed`, which listens on `$XDG_RUNTIME_DIR/icedwright/studio.sock`, then run the test with `ICEDWRIGHT_HEADED`:

```sh
icedwright-studio headed &
ICEDWRIGHT_HEADED=step ICEDWRIGHT_SLOW_MO=400ms cargo nextest run -p examples-todo --test first_test
```

`ICEDWRIGHT_HEADED=1` watches and `step` pauses before every step. While a test is paused, a banner names the step it waits before and where in the test it is, and the live frame outlines the node that step will act on. Resume (F8) lets it run, Pause (F8 again) stops it before its next step, and Step over (F10) runs one step and pauses again. Step into (F11) also pauses before steps nested inside the next one, but icedwright's actions, expectations and clock advances do not call each other, so for most tests it behaves as Step over. Run to end (Shift+F8) stops pausing and drops the slow motion.

Every step stays in the actions list with its own frames, tree and call log once the test moves on or ends, so the same snapshot, tabs and picker work on a headed run as on a trace. Selecting an earlier step stops following the live frame; Back to live returns to it. With several tests connected, a list on the left switches between them.

`ICEDWRIGHT_SLOW_MO=250ms` asks studio to hold each frame that long before it acknowledges it. The test still runs headlessly on virtual time and only waits for studio's answers, never for a fixed delay, so a headed run writes the same trace as a headless one. With `CI` set, or nothing listening on the socket, the test runs headless and says so in one line. `HarnessConfig::headed`, `slow_mo`, `headed_socket` and `headed_link` set the same things in code, as the [Harness](../reference/harness.md) reference lists.

## The inspector

`icedwright-studio attach` connects to a running app's remote endpoint (see [Driving a running app](driving-a-running-app.md); the app needs the probe's `remote` feature and `ICEDWRIGHT_REMOTE=1`) and shows its tree and a frame. Without `--socket` it picks the only socket under `$XDG_RUNTIME_DIR/icedwright/`, other than studio's own, and when several apps are running it lists their sockets and asks for `--socket`. Hovering the frame shows the locators for the node under the pointer and clicking picks one, with the same ranking and typed-locator highlighting as the trace viewer's picker.

Studio's inspector picks in its own copy of the frame. The probe also has a pick mode that outlines the node under your real pointer inside the app's window, which a client turns on with `inspect`, but studio does not use it yet.

## Reviewing snapshots

`icedwright-studio review` lists the visual snapshots that failed or have no baseline under `target/icedwright/`, or under `--out-dir`, and shows each one's baseline, the new render and the changed pixels side by side. Accept writes the render as the new baseline and Reject drops it, through the same rules as `cargo icedwright review` in the terminal, which the [Command line](../reference/command-line.md) reference covers. Pending `insta` semantic snapshots are counted but left to `cargo insta review`.

## Coverage

`icedwright-studio coverage <file.json>` reads one test's coverage file or the report `cargo icedwright coverage merge` writes. It shows what share of message variants and interactive nodes the tests reached, lists the variants produced with counts and the ones never produced, and the nodes acted on with the actions used beside the interactive nodes no test touched. [Exploring and coverage](exploring-and-coverage.md) explains how the files are written.

When a test fails because a widget could not be found, [Finding widgets](finding-widgets.md) explains each part of the locator diagnosis, and [Recording a test](recording-a-test.md) uses the same studio window to write a test from a session. The [Studio](../reference/studio.md) reference describes studio as a library.
