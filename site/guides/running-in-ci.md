---
title: Running in CI
description: Headless runs and the determinism recipe; later milestones add sharding, artefacts and display tests.
---

# Running in CI

An icedwright suite needs no display server, GPU or system fonts in CI. The harness draws with tiny-skia on the CPU using its bundled Inter and JetBrains Mono, and every wait runs on a virtual clock, so a runner that can build your app can run its tests. Run them with cargo-nextest: visual snapshots need a process per test, which nextest gives by default, and under plain `cargo test` they fail with a fixed error rather than give pixels that depend on test order.

=== "Linux"

    ```sh
    cargo install cargo-nextest --locked
    cargo nextest run --workspace --profile ci
    ```

=== "Windows"

    ```powershell
    cargo install cargo-nextest --locked
    cargo nextest run --workspace --profile ci
    ```

The commands are the same on both. But icedwright's own CI tests Linux on every change and Windows only weekly and on `main`, and the remote endpoint does not exist on Windows yet; the [Status](../status.md) page has the table.

## No retries

Give nextest a profile that never retries, so a flaky test fails the first time and the race behind it gets fixed. `#[icedwright::test(retries = 2)]` is a compile error for the same reason.

```toml
# .config/nextest.toml
[profile.ci]
retries = 0
fail-fast = false
```

## Checking a suite is deterministic

A test gives the same trace on every run: traces store virtual instants relative to boot and renumbered ids, and keep real timings in a member that comparisons skip. So the recipe is to run the suite twice with every trace written, once under load, and compare the two output directories.

=== "Linux"

    ```sh
    ICEDWRIGHT_TRACE=always ICEDWRIGHT_OUT_DIR=target/icedwright/run-a \
      cargo nextest run --workspace --profile ci
    ICEDWRIGHT_TRACE=always ICEDWRIGHT_OUT_DIR=target/icedwright/run-b \
      cargo nextest run --workspace --profile ci --test-threads "$(( $(nproc) * 2 ))"
    diff -r target/icedwright/run-a/traces target/icedwright/run-b/traces
    ```

=== "Windows"

    ```powershell
    $env:ICEDWRIGHT_TRACE = "always"
    $env:ICEDWRIGHT_OUT_DIR = "target/icedwright/run-a"
    cargo nextest run --workspace --profile ci
    $env:ICEDWRIGHT_OUT_DIR = "target/icedwright/run-b"
    cargo nextest run --workspace --profile ci --test-threads ([Environment]::ProcessorCount * 2)
    git diff --no-index --stat target/icedwright/run-a/traces target/icedwright/run-b/traces
    ```

Check that both directories hold as many traces as you have end-to-end tests before comparing, so a run that wrote nothing cannot pass. When two traces differ, `icedwright_trace::compare` reports the first step that differs, and `cargo icedwright open` shows each trace in studio. A message whose `Debug` output iterates a `HashMap` makes its trace differ between runs; icedwright cannot vouch for the app's own types.

## Sharding

Every test is its own nextest test, including each combination of a `#[icedwright::test]` matrix, so nextest's partitioning spreads a large matrix evenly. Plain `cargo test` has no partitioning.

```sh
cargo nextest run --workspace --profile ci --partition hash:1/4
```

## What to keep from a failed run

Everything icedwright writes goes under `target/icedwright/`, or `ICEDWRIGHT_OUT_DIR`: `traces/` holds a `.iwtrace` per failed test, with a screenshot beside it when an expectation failed, `snapshots-failed/` holds the actual, expected and diff images of each visual snapshot that failed or had no baseline, and `coverage/` holds coverage files when `ICEDWRIGHT_COVERAGE=1`. Upload that directory as an artefact when the job fails. With `CI` set, `ICEDWRIGHT_UPDATE=always` is refused and nothing is written next to your sources, so a CI run never accepts its own baselines; review them locally with `cargo icedwright review`, from `cargo install icedwright-cli`. Coverage files from several shards merge with `cargo icedwright coverage merge`.

## Tests that need a display

Only tests that start a real binary need a display: driving an app through its remote endpoint, the MCP server against a live window, and studio's own launch test. icedwright marks those `#[ignore = "display: <reason>"]` so ordinary runs skip them, and runs them on Linux under a headless Wayland or X server with no GPU. [Driving a running app](driving-a-running-app.md) covers how to write them.

```sh
sudo apt-get install -y --no-install-recommends weston xvfb
xvfb-run -a cargo nextest run --run-ignored only
```

Weston works too, with `weston --backend=headless --renderer=pixman` on a private socket and `WAYLAND_DISPLAY` set; icedwright's own `scripts/with-display.sh` does exactly that. Display tests wait in real time for a condition, 30 seconds by default per action, set with `ICEDWRIGHT_REMOTE_TIMEOUT`.
