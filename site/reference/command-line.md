---
title: Command line
description: cargo icedwright subcommands, starting with review.
---

# Command line

`cargo icedwright` is the `cargo-icedwright` binary from the `icedwright-cli` crate. It has five commands: `review` for visual snapshots, `trace open` and its short form `open` for traces, `coverage merge`, and `audit rules`. Install it once per machine:

```sh
cargo install icedwright-cli
```

Every command that reads test output looks in `ICEDWRIGHT_OUT_DIR` when it is set and otherwise in `target/icedwright/`, the directory the harness writes to. `--out-dir` overrides both.

## `review`

```sh
cargo icedwright review [FILTER] [--accept-all | --reject-all] [--out-dir DIR]
```

Lists every visual snapshot that failed or had no baseline, with its test path, snapshot name, score and kind, then asks about each one: `[a]ccept`, `[r]eject`, `[s]kip`, `[A]ccept all` or `[q]uit`. `FILTER` keeps only snapshots whose test path contains it. `--accept-all` and `--reject-all` decide for every listed snapshot without asking.

A snapshot becomes pending when a test like this one has no baseline yet, or draws something else:

```rust
--8<-- "motion/tests/snapshots.rs:baseline"
```

The test fails and leaves `actual.png`, `expected.png`, `diff.png` and `pending.json` in `snapshots-failed/<crate>/<module path>/<test>/<name>@<variant>/`. Accepting copies `actual.png` to the baseline recorded in `pending.json` and removes the directory; rejecting removes the directory and leaves the baseline alone. Accepting is refused when `CI` is set, and when the baseline changed after the comparison that produced the entry, in which case rerun the test first. The command exits non-zero when any snapshot could not be reviewed. It also says how many `insta` `.snap.new` files are waiting, since semantic snapshots are reviewed with `cargo insta review`. `--studio` is refused: studio's review mode is not built.

The library side is `icedwright::snapshot::review`. `pending(&store, filter)` lists `PendingSnapshot` values sorted by test, each with its directory and the `PendingRecord` read from `pending.json`, and `actual()`, `expected()` and `diff()` give its image paths. `accept(&store, &entry, ci)` and `reject(&store, &entry)` apply a decision and fail with `ReviewError` (`Ci`, `BaselineChanged` or `Io`). `PendingStore` is the trait over where entries live, with `FsPendingStore::new(out_dir)` and `FsPendingStore::from_env()` as the file-system form, and `pending_insta(root)` counts `.snap.new` files.

## `trace open` and `open`

```sh
cargo icedwright trace open target/icedwright/traces/examples-todo/a_failing_expect_says_what_it_found.iwtrace
cargo icedwright open target/icedwright/traces/examples-todo/a_failing_expect_says_what_it_found.iwtrace
```

Starts studio's trace viewer on a `.iwtrace` file and waits for it to close. The studio binary is `ICEDWRIGHT_STUDIO` when set, otherwise `icedwright-studio` from `PATH`; when it cannot be started the error says so. A missing trace file is an error before studio starts. [Debugging a failure](../guides/debugging-a-failure.md) covers what the viewer shows.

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
