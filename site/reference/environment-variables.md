---
title: Environment variables
description: Every ICEDWRIGHT_* variable and its values.
---

# Environment variables

None of the `ICEDWRIGHT_*` variables is needed for an ordinary run: each switches on an output, a tool or an override for one run. The harness parses its own once per process, through `EnvOverrides::from_env`, into the same typed values `HarnessConfig` holds, so a malformed value fails the first harness with a `ConfigError` naming the variable and what it accepts:

```text
ICEDWRIGHT_TRACE="yes" is not valid: off, on-failure or always
```

An `ICEDWRIGHT_` variable the harness does not know is ignored and recorded as an `UnknownVariable` diagnostic, so a misspelling such as `ICEDWRIGHT_TRACES` shows up in `Harness::diagnostics()`.

## Every variable

`cargo xtask gen-docs env` writes this table. It finds each variable and the crates that read it by scanning their source, and takes the values, default and description from `site/env.toml`, so a variable added in code fails the docs check until it is described.

<!-- generated:env:start -->
| Variable | Values | Default | Read by | What it does |
|---|---|---|---|---|
| `ICEDWRIGHT_OUT_DIR` | a directory path | `icedwright` under the target directory | `icedwright`, `icedwright-insight`, `icedwright-trace` | Everything icedwright writes goes under it, in `traces/`, `snapshots-failed/` and `coverage/`. Empty counts as unset. A relative path under `target/` follows `CARGO_TARGET_DIR`. |
| `ICEDWRIGHT_TRACE` | `off`, `on-failure`, `always` | `on-failure` | `icedwright`, `icedwright-cli`, `icedwright-trace` | When a test writes its `.iwtrace` file. |
| `ICEDWRIGHT_TRACE_DIR` | a directory path | `<out>/traces` | `icedwright`, `icedwright-insight` | Where trace files go instead, one directory per module path. |
| `ICEDWRIGHT_TRACE_MAX_MB` | a whole number of MiB above zero | `64` | `icedwright`, `icedwright-trace` | The largest a trace may be; frames are dropped to fit. |
| `ICEDWRIGHT_WATCHDOG` | a duration such as `500ms`, `120s` or `2m`, or `off` | `120s` | `icedwright` | How long nothing may progress, in real time, before a step fails as hung. `off` is for debugger sessions. |
| `ICEDWRIGHT_SCREENSHOTS` | `off` | on | `icedwright` | `off` stops the screenshot a failing expectation writes beside its trace. |
| `ICEDWRIGHT_UPDATE` | `always`, `no` | `no` | `icedwright` | `always` makes visual snapshots write new and changed baselines next to the test and pass. It is refused when `CI` is set. |
| `ICEDWRIGHT_SEED` | `0x` and up to sixteen hex digits, or `random` | a hash of the test path | `icedwright`, `icedwright-explore` | The seed of the `Seed` fixture and of exploration: replays a seed, or draws a fresh one and prints it. |
| `ICEDWRIGHT_COVERAGE` | `1`, `true` or `on`; `0`, `false`, `off` or empty | off | `icedwright` | Makes `#[icedwright::test]` with an `app` write the test's coverage file. |
| `ICEDWRIGHT_HEADED` | `1`, `on` or `true` to watch; `step` to pause before every step; `0`, `off` or `false` | off | `icedwright`, `icedwright-insight` | Streams every step and its frame to `icedwright-studio headed`. With `CI` set, or nothing listening, the test runs headless and says so. |
| `ICEDWRIGHT_SLOW_MO` | a duration such as `250ms` | unset | `icedwright` | How long studio holds each headed frame before it acknowledges it. Virtual time is unaffected. |
| `ICEDWRIGHT_STUDIO_THEME` | `light` or `dark` | light | `icedwright-studio` | The theme `icedwright-studio` opens in. Ctrl+Shift+D switches it while studio runs. |
| `ICEDWRIGHT_REMOTE` | `1`, or a socket path | unset, so no endpoint | `icedwright`, `icedwright-probe`, `icedwright-remote` | Read by the probe's `remote` feature in the app: `1` opens a socket at `$XDG_RUNTIME_DIR/icedwright/<app>-<pid>.sock`, and a path opens one there. The probe never falls back to `/tmp`, and a release build refuses unless the app enabled `remote-in-release`. |
| `ICEDWRIGHT_REMOTE_EXIT_ON_BYE` | `1` | unset | `icedwright-probe`, `icedwright-remote` | The app exits once its last client says `bye`. `RemoteApp::launch` sets it. |
| `ICEDWRIGHT_REMOTE_TIMEOUT` | milliseconds | `30000` | `icedwright-remote` | How long each remote action and `expect` waits for its condition. |
| `ICEDWRIGHT_STUDIO` | a path to the studio binary | `icedwright-studio` on `PATH` | `icedwright`, `icedwright-cli` | The studio that `cargo icedwright open` and `review --studio` start. |
<!-- generated:env:end -->

[Driving a running app](../guides/driving-a-running-app.md) explains the remote endpoint and its security checks.

## Other variables icedwright reads

`CI`, when set to anything but empty, `0` or `false`, makes visual snapshots write nothing next to the source and makes `cargo icedwright review` refuse to accept baselines. `NEXTEST=1` with `NEXTEST_EXECUTION_MODE=process-per-test`, which cargo-nextest sets in its default mode, is how a visual snapshot knows it has a process to itself; [Running in CI](../guides/running-in-ci.md) says why that matters. `CARGO_TARGET_DIR` decides where `target/icedwright` resolves to. When it is unset or empty, tests write under the target directory their binary was built into, and `cargo icedwright` and `icedwright-studio` ask `cargo metadata` for it, falling back to `target` when cargo cannot say, so a `build.target-dir` in `.cargo/config.toml` is followed by all three. Studio asks once, when it starts.
