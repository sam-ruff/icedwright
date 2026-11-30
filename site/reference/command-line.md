---
title: Command line
description: cargo icedwright subcommands for traces, test runs, snapshot review, coverage and audit rules, with their JSON output and exit codes.
---

# Command line

`cargo icedwright` is the `cargo-icedwright` binary from the `icedwright-cli` crate. It reads traces (`trace show`, `trace step`, `trace locate`, `trace query`) and opens them in studio (`trace open`, or `open`), lists and runs the workspace's tests (`tests list`, `tests run`), reviews visual snapshots (`review`, `review list`), reads and merges coverage (`coverage show`, `coverage merge`) and lists audit rules (`audit rules`). Install it once per machine:

```sh
cargo install icedwright-cli
```

Every command that reads test output looks in `ICEDWRIGHT_OUT_DIR` when it is set and otherwise in `icedwright/` under the target directory, the directory the harness writes to. The target directory is `CARGO_TARGET_DIR`, else the one `cargo metadata` reports, which follows `build.target-dir`, else `target`; an empty variable counts as unset. `--out-dir` overrides all of them. `icedwright-studio` finds its defaults the same way.

The commands that read something print short plain text by default and a JSON report with `--json`, so a person and an agent get the same facts. The text and the JSON come from one report, built from the same `icedwright-insight` model studio draws, so neither says something the other does not. Each JSON report is one object whose `schema` field names it and its version, such as `"icedwright/trace-show/1"`; a field is only ever added within a version, and a change that removes or changes one bumps it. Times are virtual milliseconds from boot (`*_ms`), bounds are logical pixels as `{"x", "y", "width", "height"}`, and steps are numbered from 1, as studio numbers them.

## Exit codes

| Code | Meaning |
|---|---|
| 0 | The command did what it was asked. A trace of a failed test still exits 0 from `trace show`. |
| 1 | It could not: a missing or unreadable file, a file that is not a trace or coverage file, a step number outside the trace, a frame the step did not keep, cargo that would not start, `cargo nextest list` failing, a filter that matches no test, a run that failed with no test failing (such as a compile error), studio exiting with an error, or snapshots that could not be reviewed. |
| 2 | The command line is wrong, such as a missing argument or `--frame` without `--out`. clap prints the usage. |
| 3 | `tests run` finished and at least one test failed. |
| 4 | `trace query` was given a locator that does not parse. The report is still printed, with its `error` set. |

Errors are printed on stderr as one `error:` line; the report, when there is one, goes to stdout.

## `trace show`

```sh
cargo icedwright trace show target/icedwright/traces/examples-todo/the_studio_demo.iwtrace [--json]
```

Summarises a trace: its test, outcome, step count, how long it ran in virtual time, the failure (headline, expected, received, the node the locator came closest to, and the reason in one line) and one row per step with its verb, its locator or target, when it started, how long it took, its result and the line of the test that made the call.

`icedwright/trace-show/1` has `file`, `test`, `crate`, `written_by`, `outcome` (`passed` or `failed`), `step_count`, `duration_ms`, `frames_dropped`, `failure` and `steps`. `failure` is `null` or `{"step", "headline", "expected", "received", "closest", "reason"}`, where `step` is the first failing step or `null` when only the test's own message failed. Each of `steps` is `{"number", "category", "verb", "target", "label", "start_ms", "duration_ms", "outcome", "location"}`; `category` is `action`, `expect`, `advance`, `task`, `window` or `other`, `outcome` is `passed`, `failed` or `panicked`, and `location` is `file:line:column`.

## `trace step`

```sh
cargo icedwright trace step <TRACE> <N> [--json]
cargo icedwright trace step <TRACE> <N> --tree [--before] [--json]
cargo icedwright trace step <TRACE> <N> --frame before|action|after --out <PNG> [--json]
```

Without flags it prints step `N` in full, as studio's detail tabs show it: the call, its locator, the node it resolved to, the point and input it used, the target's bounds, how its input is marked, where the test made it, its timing and outcome, the whole failure report with its reason and the closest node's bounds, the call log, each attempt of an `expect`, task activity, messages, the state diff, the test's source six lines either side of the call, and the trace's attachments.

`icedwright/trace-step/1` has `file`, `step`, `step_count`, `label`, `category`, `verb`, `target`, `locator`, `resolved`, `point` (`{"x", "y"}` or `null`), `input`, `location` (`{"file", "line", "column"}`), `start_ms`, `end_ms`, `duration_ms`, `outcome`, `failure`, `target_bounds`, `closest_bounds`, `marker`, `log`, `attempts`, `tasks`, `messages`, `state_diff`, `tree_diff`, `source`, `frames` and `attachments`.

- `failure` is `null` or `{"report", "headline", "expected", "received", "closest", "reason"}`, with the harness's whole report in `report`.
- `marker` is `null`, `{"kind": "pointer", "x", "y"}`, `{"kind": "keys", "chord", "on"}` or `{"kind": "typed", "text", "on"}`, where `on` is the focused node's bounds or `null`, and an empty `text` is a clear.
- `log` is `[{"at_ms", "text"}]`, `attempts` is `[{"at_ms", "matched", "detail"}]`, `tasks` is `[{"at_ms", "task", "name", "change"}]` and `messages` is `[{"at_ms", "origin", "variant", "debug", "full_len"}]`.
- `tree_diff` is `{"added": [path], "changed": [{"path", "fields"}], "removed": [path]}`.
- `source` is `null` when the trace does not carry the file, or `{"file", "line", "lines": [{"number", "text"}]}`.
- `frames` is `{"before", "after"}`, whether each frame was kept, and `attachments` is `[{"name", "bytes"}]`.

`--tree` prints the semantic tree once the step settled as the YAML the trace stores, with bounds and ids, after a comment line with what changed; `--before` prints the tree before the step instead. `icedwright/trace-tree/1` is `{"file", "step", "moment", "diff", "yaml"}`, with `diff` shaped as `tree_diff` above.

`--frame` writes one frame as a PNG to `--out`, creating its directory, and prints the path, so an agent can look at the image. `before` and `after` are the frames as the trace keeps them; `action` is the frame before the step with what it acted on outlined in red (or, when its locator found nothing, the node the failure names as closest) and, for a mouse step, a red dot in a faint ripple where it pressed: studio's Action tab, drawn in the same style, without the key and text badges. A step that kept no frame of that kind exits 1. `icedwright/trace-frame/1` is `{"file", "step", "frame", "path", "width", "height", "scale", "outline", "point"}`, with the size in physical pixels.

## `trace locate`

```sh
cargo icedwright trace locate <TRACE> <N> --at 120,48 [--before] [--json]
```

What studio's locator picker suggests for the node at a point of step `N`'s frame, in logical pixels: the node, its bounds, the recommended locator as Rust, and every alternative that finds exactly that node with how many nodes it matches. It looks in the tree the step left, which the After tab shows; `--before` looks in the tree it started from, which the Action and Before tabs show. The ranking is the one failure reports use, so a test id comes first.

`icedwright/trace-locate/1` has `file`, `step`, `moment`, `at`, `node` (`null` when nothing a locator can name is there, or `{"path", "bounds"}`), `recommended`, and `candidates`, each `{"rust", "selector", "rule", "matches", "warning"}`. `rule` is `test-id`, `role-name`, `label`, `placeholder`, `tooltip`, `text`, `scoped` or `structural`; a structural locator carries a `warning`.

## `trace query`

```sh
cargo icedwright trace query <TRACE> <N> 'role=button[name="Delete"]' [--before] [--json]
```

What a typed selector matches in step `N`'s tree, as typing it into studio's Locator tab shows: the count and each match's path and bounds, in tree order. A selector that does not parse prints why and exits 4. `icedwright/trace-query/1` is `{"file", "step", "moment", "locator", "count", "matches": [{"path", "bounds"}], "error"}`, with `error` `null` unless the selector does not parse. The [Selectors](selectors.md) reference has the syntax.

## `trace open` and `open`

```sh
cargo icedwright trace open target/icedwright/traces/examples-todo/a_failing_expect_says_what_it_found.iwtrace
cargo icedwright open target/icedwright/traces/examples-todo/a_failing_expect_says_what_it_found.iwtrace
```

Starts studio's trace viewer on a `.iwtrace` file and waits for it to close. The studio binary is `ICEDWRIGHT_STUDIO` when set, otherwise `icedwright-studio` from `PATH`; when it cannot be started the error says so. A missing trace file is an error before studio starts. [Debugging a failure](../guides/debugging-a-failure.md) covers what the viewer shows.

## `tests list` and `tests run`

```sh
cargo icedwright tests list [FILTER] [--json]
cargo icedwright tests run [FILTER] [--trace off|on-failure|always] [--json]
```

Both go through `cargo nextest`, with the commands studio's test runner uses, so `cargo-nextest` must be installed. `tests list` prints every test nextest lists, ignored ones left out, as `binary name`. `FILTER` keeps the tests whose binary and name contain it.

`tests run` runs the tests headless with `cargo nextest run --workspace --no-fail-fast`, every test without a filter and the matching ones by name with one; a filter that matches nothing exits 1 before anything runs. It prints the command, then `PASS` or `FAIL` and the test as each one ends, with a `RETRY` line for each failed attempt when nextest's `retries` setting runs a test again, then each failing test's output and trace, the counts, and every trace the run wrote. `--trace` sets `ICEDWRIGHT_TRACE` for the run; without it the environment's value, or the harness's default of tracing failing tests, applies. Traces are looked for under `ICEDWRIGHT_TRACE_DIR`, or `traces` under the output directory, and a trace counts as written when it is new or changed during the run; a failing test's own `trace written to` line ties its trace to it wherever it went. With `--json` nothing is printed until the run ends. A retried test is one result, decided by its last attempt, so a flaky test that passes on a retry counts as passed and its failed attempts' output is dropped with the rest of a passing test's. A test that leaks handles passes unless nextest's `leak-timeout` is set to fail it. It exits 3 when a test failed, and 1 when nextest failed without any test failing, with cargo's output in the report.

`icedwright/tests-list/1` is `{"command", "count", "tests": [{"binary", "name", "id"}]}`. `icedwright/tests-run/1` is `{"command", "success", "exit_code", "passed", "failed", "tests", "traces", "run_output"}`, where each of `tests` is `{"binary", "name", "id", "passed", "trace", "output"}` in the order the tests ended, with `output` kept for failing tests only, `traces` lists every trace written, and `run_output` holds cargo's own lines only when the run failed with no test failing.

## `review`

```sh
cargo icedwright review [FILTER] [--accept-all | --reject-all] [--out-dir DIR]
cargo icedwright review --studio [--out-dir DIR]
cargo icedwright review list [FILTER] [--out-dir DIR] [--json]
```

Lists every visual snapshot that failed or had no baseline, with its test path, snapshot name, score and kind, then asks about each one: `[a]ccept`, `[r]eject`, `[s]kip`, `[A]ccept all` or `[q]uit`. `FILTER` keeps only snapshots whose test path contains it. `--accept-all` and `--reject-all` decide for every listed snapshot without asking. `review list` prints the same listing with the paths of each snapshot's actual, expected and diff images, and decides nothing, so an agent can look at the images first; a filter of `list` itself is read as the command.

A snapshot becomes pending when a test like this one has no baseline yet, or draws something else:

```rust
--8<-- "motion/tests/snapshots.rs:baseline"
```

The test fails and leaves `actual.png`, `expected.png`, `diff.png` and `pending.json` in `snapshots-failed/<crate>/<module path>/<test>/<name>@<variant>/`. Accepting copies `actual.png` to the baseline recorded in `pending.json` and removes the directory; rejecting removes the directory and leaves the baseline alone. Accepting is refused when `CI` is set, and when the baseline changed after the comparison that produced the entry, in which case rerun the test first. The command exits non-zero when any snapshot could not be reviewed. It also says how many `insta` `.snap.new` files are waiting, since semantic snapshots are reviewed with `cargo insta review`. `--studio` starts studio's review mode on the same output directory instead, with the same studio binary `trace open` uses, and waits for it to close; it lists every pending snapshot, so it takes no filter.

`icedwright/review-list/1` is `{"root", "count", "snapshots", "insta_pending"}`, each of `snapshots` being `{"test", "snapshot", "kind", "score", "max_diff_ratio", "changed_pixels", "baseline", "actual", "expected", "diff"}`, sorted by test. `score` is the changed share of the pixels, `null` for a snapshot with no baseline, whose `expected` and `diff` images do not exist.

The library side is `icedwright::snapshot::review`. `pending(&store, filter)` lists `PendingSnapshot` values sorted by test, each with its directory and the `PendingRecord` read from `pending.json`, and `actual()`, `expected()` and `diff()` give its image paths. `accept(&store, &entry, ci)` and `reject(&store, &entry)` apply a decision and fail with `ReviewError` (`Ci`, `BaselineChanged` or `Io`). `PendingStore` is the trait over where entries live, with `FsPendingStore::new(out_dir)` and `FsPendingStore::from_env()` as the file-system form, and `pending_insta(root)` counts `.snap.new` files.

## `coverage show`

```sh
cargo icedwright coverage show [FILE] [--out-dir DIR] [--json]
```

What one test's coverage file or a merged report says, as studio's coverage view reads it: the message variants produced, with counts, and the ones never produced, then the nodes seen, the nodes acted on with their actions, and the interactive nodes nothing touched. Without `FILE` it reads `<out>/coverage-merged.json`, which `coverage merge` writes. `icedwright/coverage-show/1` is `{"file", "test", "messages", "nodes"}`, where `messages` is `null` when the message type does not derive `Messages`, or `{"produced": [{"name", "count"}], "unproduced": [name]}`, and `nodes` is `{"seen", "acted": [{"path", "actions"}], "untouched": [path]}`.

## `coverage merge`

```sh
ICEDWRIGHT_COVERAGE=1 cargo nextest run
cargo icedwright coverage merge [FILES..] [--out-dir DIR] [--output FILE] [--summary FILE]
```

Unions coverage files into one report, `coverage-merged.json` under the output directory unless `--output` names another, and writes a Markdown summary of the message variants no test produced and the controls no test touched, printed unless `--summary` names a file. With no `FILES` it reads every `.json` under `<out>/coverage/`, and with none there it says to run the tests with `ICEDWRIGHT_COVERAGE=1`. [Exploring and coverage](../guides/exploring-and-coverage.md) says what each file holds.

## `audit rules`

```sh
cargo icedwright audit rules
```

Prints every audit rule id with its level, WCAG criteria and summary, the table in [Accessibility audits](../guides/accessibility-audits.md):

```text
unlabelled-control      error    4.1.2   an interactive node with an empty accessible name, such as an icon-only button
unannotated-control     warning  4.1.2   a node with no interactive role that sets a pointer cursor on hover, which is how a plain iced button looks to the audit
```

Those are the first two lines; the command prints one for each of the 13 rules.
