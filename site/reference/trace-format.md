---
title: Trace format
description: The .iwtrace layout, Step schema and normalisation rules.
---

# Trace format

A trace is a `.iwtrace` file, a zip archive holding every step a test took, and two runs of the same test write the same bytes apart from one member, `real.json`. The format, `TraceWriter`, `TraceReader` and `compare` are in the `icedwright-trace` crate, which depends on nothing from iced's runtime, so studio, `cargo icedwright trace open` and the determinism check read traces without linking the harness. The current format is `FORMAT = 1`; a reader refuses a newer format with a message naming the icedwright version that wrote it.

Two things the design calls for are not built yet. The harness records no state diff (the `state_diff` field stays empty), and a step for an action leaves `resolved` empty. Expectations that are not about a widget, such as `ui.expect_messages()`, are recorded as action steps named after the call.

## When a trace is written

`ICEDWRIGHT_TRACE` takes `off`, `on-failure` (the default) or `always`, the three `TraceMode`s. In every mode the harness records the same way, so the mode never changes what the app does; it only decides whether the file is written. A test counts as failed when it is panicking or its last traced step returned an error. Files go to `<out>/traces/<package>/<module path>/<test>.iwtrace`, where `<out>` is `target/icedwright/` under the target directory the test binary was built into, or `ICEDWRIGHT_OUT_DIR`. A failure report prints the path and the command that opens it.

In code, `TraceConfig` sets the same things on a `HarnessConfig` through `.trace(..)`: `mode`, `out_dir`, `max_size` (a `ByteSize`, 64 MiB by default, also `ICEDWRIGHT_TRACE_MAX_MB`) and `frames`, a `FramePolicy` of `None`, `EveryStep` (the default) or `ActionsOnly`, which also keeps the frames of a failing step, so the size cap never drops what a failure saw. `TraceConfig::from_env` applies the environment over a configuration, reading it through a closure so it can be tested.

## Archive layout

```text
meta.json          format, test, crate, iced version, windows, theme, scale factor,
                   failure message, frames dropped
steps.jsonl        one Step per line
blobs/<hash>.yaml  semantic trees, each stored once
blobs/<hash>.png   frames, each stored once
source/<file>      the test source files that steps point at
attachments/<name> files the test attached, such as a failed expect's screenshot
real.json          real-clock timings, which comparisons skip
```

Members are written in that order, the blobs sorted by name, the sources by path and the attachments by name, each with the zip epoch timestamp (1980-01-01) and mode 0644. Text members are deflated at level 6 and PNGs are stored as they are. `TraceMeta` is `meta.json`, with a `WindowMeta` per window. A source path must be relative with no `.` or `..` parts, so a trace sent from CI shows the test's lines without a checkout.

Blobs are named by their blake3 `BlobHash`. A `BlobRef` is a reference to one, typed by its `Media`: `Yaml` for trees and `Png` for frames, so a tree reference cannot be read as a frame. A hash that is not valid hex of the right length is `BadBlobHash`. Trees are stored as the YAML text `yaml::write` produces, and readers that want a `SemanticTree` parse it with `yaml::read`.

## Steps

A `Step` is one call the test made on the harness: an action, an `expect`, a clock advance, a task release or a window change. Waiting inside an action belongs to that action's step, and each retry of an `expect` adds an `Attempt` to the same step, so a five-second wait does not become a thousand steps. Each step has:

| Field | What it holds |
|---|---|
| `index` | its `StepIndex` |
| `kind` | a `StepKind`: `Action`, `Expect`, `Advance`, `Task` or `Window`. An `Action` names the action, the locator it used, the `point` a mouse action pressed and, for a keyboard action, its `input`: the chord a `press` sent or the text a `fill` or `press_sequentially` typed. Traces written before `input` existed leave it out and still read |
| `location` | the `SourceLocation` (file, line, column) of the test's call |
| `virtual_start`, `virtual_end` | virtual time since boot |
| `events` | each `TraceEvent` delivered, with its window and whether a widget `Captured` it |
| `messages` | each `TraceMessage`, its `Debug` text cut to 4 KiB, its variant name when the type derives `Messages`, and its `TraceOrigin` (a widget event, a task or a subscription) |
| `tasks` | each `TraceTask` change: a `TraceTaskChange` of spawned, held, released, resolved, replaced, finished, failed or aborted |
| `attempts` | for an `expect`, the time, match count and detail of each attempt |
| `log` | the call log, each `LogLine` a time and a sentence: frames waited for actionability, scrolls, where an action pressed. Left out of the file when empty |
| `tree_before`, `tree_after` | blob references to the trees |
| `frame_before`, `frame_after` | blob references to the frames, or none when dropped |
| `outcome` | a `StepOutcome`: passed, failed with the error, or panicked |

A selector in a step is `SelectorText`, which can only be made from a type implementing `CanonicalSelector` (as `Locator` does), so every stored selector parses.

## Byte-identical between runs

The determinism check runs the suite twice with `ICEDWRIGHT_TRACE=always` and compares every member except `real.json`. The writer makes that possible:

- Instants are stored as offsets from boot. `Instant { .. }` patterns inside message text are rewritten as `@+<offset>`, against the `BootInstant` read from the boot instant's `Debug` text.
- Window, widget, task and subscription ids, which iced draws from process-wide counters, are renumbered per trace in order of first appearance. Each raw id type (`RawWindowId`, `RawWidgetId`, `RawTaskId`, `RawSubscriptionId`) implements `RawId` and maps to its own ordinal type (`WindowOrdinal`, `WidgetOrdinal`, `TaskOrdinal`, `SubscriptionOrdinal`), so a task ordinal cannot be used where a window ordinal is wanted.
- Real-clock timings live only in `real.json`, as a `RealTiming` per step in `RealTimings`.

What the writer cannot fix is `Debug` text that iterates a `HashMap`, whose order changes per process; a message or state that prints one makes its trace non-comparable from that message on.

## Size

When the encoded archive would pass its cap, frames are dropped in a fixed order until it fits: first frames of steps whose tree did not change, then every other remaining frame, pass after pass. The first and last steps, every failing step and the step before it keep their frames. Trees and steps are never dropped, the meta counts the dropped frames, and the choice depends only on sizes, so it is the same in every run.

## Reading and writing

`TraceReader::open` or `from_bytes` reads a file; `meta`, `written_by`, `frames_dropped`, `steps`, `step`, `tree`, `frame`, `real_timings`, `source`, `attachments`, `attachment`, `members` and `member` read its parts. A damaged file is reported precisely as a `TraceError`: bytes that are not a zip, a missing member, a bad line with its member and line number, or a blob that does not hash to its name.

`compare(a, b)` returns where two traces first differ, ignoring `real.json`: a `Difference` that is a `StepDifference` (the index and a `StepChange` of changed, only in the first or only in the second), the meta, or another member by name.

`TraceWriter` takes plain values. `TraceWriter::new` takes the meta, the config and a `TraceStart` (the boot tree, frame and instant); `begin_step` opens a `StepBuilder`, which records events, messages, tasks, attempts, `log` lines, trees and frames until `end`, which takes the outcome and a `RealSpan`. `attach` stores a file under `attachments/`, refusing a name that is not a plain file name as `check_attachment_name` does, and attachments are never dropped to fit the cap; tests attach through `Harness::attach`. `write` returns a `WriteSummary` of bytes, steps, trees, frames and frames dropped. The type system keeps the writer honest, and these cases are checked with trybuild:

```text
--8<-- "icedwright-trace/tests/compile_fail/tree_ref_read_as_frame.stderr"
```

```text
--8<-- "icedwright-trace/tests/compile_fail/record_after_end.stderr"
```

Studio reads these files; [Debugging a failure](../guides/debugging-a-failure.md) shows how to open one.
