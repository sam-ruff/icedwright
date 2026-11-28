---
title: Debugging a failure
description: Traces, studio, the inspector and headed mode.
---

# Debugging a failure

A failing test leaves a trace file and prints the command that opens it, so the first step is to read the failure report and the second is to open the trace in studio, icedwright's trace viewer. This is the report from the `todo` example's deliberately failing expectation, checked by a snapshot test so it cannot drift from what icedwright prints:

```text
--8<-- "todo/tests/snapshots/first_test__a_failing_expect_says_what_it_found.snap"
```

The report says what was expected, what was found, how the locator resolved step by step, every change in what the expectation saw, and whether the app was idle. The screenshot shows the window as the expectation last saw it, with the matched node outlined when there was one. The trace holds every step.

Studio has six modes, picked from its sidebar: the trace viewer, the inspector, the recorder, snapshot review, headed tests and coverage.

## Traces

Traces are written on failure by default. `ICEDWRIGHT_TRACE=always` keeps one for every test and `off` turns them off; recording is the same in every mode, so changing it never changes what the app does. They land under `target/icedwright/traces/`, or under `ICEDWRIGHT_OUT_DIR`, one file per test, capped at 64 MiB (`ICEDWRIGHT_TRACE_MAX_MB`) by dropping frames in a fixed order. In CI, upload `target/icedwright/` as an artefact when a job fails and open the trace locally. The [Trace format](../reference/trace-format.md) reference describes what is inside.

## Opening a trace in studio

```sh
cargo install icedwright-studio icedwright-cli
cargo icedwright trace open target/icedwright/traces/examples-todo/a_failing_expect_says_what_it_found.iwtrace
```

`cargo icedwright trace open` starts `icedwright-studio trace <file>`, from `ICEDWRIGHT_STUDIO` if it is set and from `PATH` otherwise. Studio's own command line is `trace <file>`, `attach [--socket <path>]`, `headed`, `review [--out-dir <dir>]`, `coverage <file.json>`, or nothing to start empty.

The trace viewer lists the steps on the left, each marked passed or failed, and opens at the first failure. A timeline across the top scrubs through them. The middle shows the frames before and after the selected step, split by a divider you can drag, with the acted-on node outlined. Tabs on the right show the semantic tree, the step's messages with what produced each one, task changes, the state, every attempt an `expect` made with its match count and detail, the test's source line (read from the trace, so a trace from CI needs no checkout) and locator suggestions for a picked node.

Trees in traces carry no bounds, because the harness writes them with default YAML options. Outlining therefore falls back to the action's point, and hovering a trace frame cannot pick a node. Only one trace is open at a time.

## The inspector

`icedwright-studio attach` connects to a running app's remote endpoint (see [Driving a running app](driving-a-running-app.md); the app needs the probe's `remote` feature and `ICEDWRIGHT_REMOTE=1`) and shows its tree and a frame. Without `--socket` it picks the only socket under `$XDG_RUNTIME_DIR/icedwright/`, other than studio's own, and when several apps are running it lists their sockets and asks for `--socket`. Hovering the frame picks the node under the pointer, skipping unnamed containers, and the inspector shows the recommended locator, the alternatives and how many nodes each matches. The recommendation comes from the same ranking failure reports use: a test id, then role and name, then label or placeholder, then unique text, then role and name scoped by a named ancestor, and last a positional `nth` with a warning. Typing a selector string such as `role=button[name="Save"]` highlights every match, or says why it does not parse.

Studio's inspector picks in its own copy of the frame. The probe also has a pick mode that outlines the node under your real pointer inside the app's window, which a client turns on with `inspect` ([Driving a running app](driving-a-running-app.md) describes it), but studio does not use it yet.

## Headed mode

Headed mode shows a test in studio while it runs. Start `icedwright-studio headed`, which listens on `$XDG_RUNTIME_DIR/icedwright/studio.sock`, then run the test with `ICEDWRIGHT_HEADED=1`:

```sh
icedwright-studio headed &
ICEDWRIGHT_HEADED=1 cargo nextest run -p examples-todo
```

Each test becomes a tab with its live frame and growing step list. `ICEDWRIGHT_HEADED=step` pauses before every step until you press Continue, or Run to stop pausing, and `ICEDWRIGHT_SLOW_MO=250ms` asks studio to hold each frame that long before it acknowledges it. The test still runs headlessly on virtual time and only waits for studio's answers, never for a fixed delay, so a headed run writes the same trace as a headless one. With `CI` set, or nothing listening on the socket, the test runs headless and says so in one line. `HarnessConfig::headed`, `slow_mo`, `headed_socket` and `headed_link` set the same things in code, as the [Harness](../reference/harness.md) reference lists.

## Reviewing snapshots

`icedwright-studio review` lists the visual snapshots that failed or have no baseline under `target/icedwright/`, or under `--out-dir`, and shows each one's baseline, the new render and the changed pixels side by side. Accept writes the render as the new baseline and Reject drops it, through the same rules as `cargo icedwright review` in the terminal, which the [Command line](../reference/command-line.md) reference covers. Pending `insta` semantic snapshots are counted but left to `cargo insta review`.

## Coverage

`icedwright-studio coverage <file.json>` reads one test's coverage file or the report `cargo icedwright coverage merge` writes. It lists the message variants the tests produced, with counts, the variants they never produced, the nodes they acted on with the actions used, and the interactive nodes no test acted on. [Exploring and coverage](exploring-and-coverage.md) explains how the files are written.

## Studio as a library

Studio is an iced 0.14 app with a library target, so its own tests drive it with icedwright. `program(services, start)` builds it; `Studio` is the state and `Message` its messages, starting in a `StartMode` (`Empty`, `Trace`, `Attach`, `Headed`, `Review` or `Coverage`) and switching between the `Mode`s `Trace`, `Inspector`, `Recorder`, `Review`, `Headed` and `Coverage`. The views are `TraceView`, `InspectorView`, `RecorderView`, `ReviewView`, `HeadedView` with one `HeadedTest` per connection, and `CoverageView`, and the trace viewer's tabs are `DetailTab`s. Frames are shown as `FrameImage`s. Errors are `StudioError`.

Everything outside the window goes through `Services`, injected at construction: a `TraceSource` (`FsTraces` reads files), a `RemoteConnector` (`SocketConnector` connects through `icedwright-remote`, with `pick_socket` choosing among sockets) returning a `LiveHandle` over a `LiveApp` that takes a `LiveSnapshot` or reports `Observed` input, a `HeadedListener` (`NoHeaded` when headed mode is off), the `PendingSnapshots` review mode lists, accepts and rejects (`FsSnapshots` on disk, built with `FsSnapshots::new` or `from_env`), and a `CoverageSource` (`FsCoverage` reads files). The `args` module parses the command line into `Args` with `parse`, and `USAGE` is its help text.

The `model` module turns a `TraceReader` into a `TraceModel` (`load` from bytes, or `from_reader`), with `first_failure` and a `StepModel` per step whose `failed` and `acted_on` drive the list and the outline; `step_label`, `origin_label` and `task_change_label` print a step kind, a message origin and a task change. The `inspect` module is the pure picking: `pick` at a point and `picked` for a node give a `Picked` with its `recommended` locator and each `Candidate` with its match count, part of an `Inspection`; `query` matches typed text and returns a `Query`.

The `review` module's `read_pending` reads everything waiting under an output directory into a `Pending`: one `ReviewEntry` per visual snapshot, with its baseline, render and diff decoded once, its row `label` and its diff `score`, and a count of semantic snapshots. The `coverage` module turns a `CoverageFile` into a `CoverageReport` (`load` from bytes, or `of` a parsed file), with a `VariantCoverage` per produced variant and a `NodeRow` per node, acted on or not, whose `label` is its path and actions.

The `headed` module holds the link's message set until it moves to `icedwright-protocol`: `HeadedMessage` (hello, paused, a step followed by a PNG frame, finished) from the test, `HeadedReply` (continue, run, ack) from studio, framed with `encode` and read back with `HeadedDecoder::push` into `Incoming` values. `SocketHeadedListener::new` listens on `SOCKET` and `events` turns each `ConnectionId`'s traffic into `HeadedEvent`s for the view.

When a test fails because a widget could not be found, [Finding widgets](finding-widgets.md) explains each part of the locator diagnosis, and [Recording a test](recording-a-test.md) uses the same studio window to write a test from a session.
