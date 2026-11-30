---
title: Contributing
description: Hooks, commands, testing icedwright, display tests, and how releases happen.
---

# Contributing

icedwright is one Cargo workspace of sixteen published crates, the example apps under `examples/` and an `xtask` crate of repository checks. It builds on the toolchain pinned in `rust-toolchain.toml`, which is also the workspace's `rust-version`, so plain `cargo` commands in the repository use it; never pass `+stable`. The design lives in `docs/plan/`, starting at `docs/plan/README.md`, and `AGENTS.md` at the root has the rules every change follows.

## Hooks

Run `scripts/install-hooks.sh` once per clone. It points git at `.githooks/`, whose `pre-commit` refuses a tracked `PRIVATE.md` and any em or en dash in staged Markdown, Rust, TOML, YAML, JavaScript, Python or `.stderr` files, then runs `cargo fmt --all -- --check` and clippy with `-D warnings` when Rust is staged and ruff when Python is. `commit-msg` checks the conventional-commit format (`feat(locator): ...`, `fix(harness): ...`), which the release tooling reads.

## Commands

```sh
cargo fmt --all
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo nextest run --workspace                                # unit, end-to-end and visual tests
cargo test --workspace --lib                                 # in-process leakage check; never visual tests
cargo test --workspace --doc                                 # doc tests
cargo test --workspace --test compile_fail                   # trybuild cases, pinned toolchain only
cargo nextest run --manifest-path examples/leaky/Cargo.toml  # the separate leaky workspace
cargo xtask lint-waits                                       # allowlisted clock exceptions
cargo xtask lint-seeds                                       # every proptest uses a fixed seed
cargo xtask lint-must-use                                    # #[must_use] placement
cargo xtask lint-tags                                        # every end-to-end test has its milestone tag
cargo xtask determinism                                      # runs the suite twice, compares traces
cargo bench -p icedwright-studio --bench actions             # times studio's common actions
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps
node --test scripts/*.test.mjs                               # release script tests
```

`cargo test` cannot mix `--doc` with `--lib`, so those are two calls. Visual snapshots run only under nextest, which gives each test its own process; under plain `cargo test` they fail with a fixed error.

## Testing icedwright

A feature is done when it has unit tests beside the code for every decision it makes, an end-to-end test that drives one of the apps in `examples/` through the public API, a trybuild case in that crate's `tests/compile_fail/` for each compile-time guarantee, and a docs page whose samples are included from those tested files. Each end-to-end test carries a `// milestone: <name>` comment naming the milestone of the latest feature it uses, which `cargo xtask lint-tags` checks against `site/milestones.toml`.

Every test gives the same result on every run and under any load. Nothing sleeps: waits are for a condition, on virtual time, and the only real-time limit is the hang detector, which fails a step only when nothing has progressed for its whole window. A flaky test is fixed, never retried. Every proptest takes its seed from `seeded(..)`. Network and IPC calls go behind a trait marked `#[cfg_attr(test, mockall::automock)]`, with the orchestration around them unit-tested against the mock.

`cargo xtask determinism` runs the end-to-end suite twice with `ICEDWRIGHT_TRACE=always`, the second time with twice as many test threads as cores and `cargo xtask burn` keeping every core busy, then fails if either run wrote fewer traces than there are end-to-end tests, or if any two traces differ, printing the first step that does.

The studio benchmark opens a small and a large trace in a harness and times stepping, switching snapshot tabs, scrubbing, filtering, the headed test list and review decisions in a release build, printing a table with the messages and screen turns each action took. Its times are for comparing two builds on one machine; nothing asserts on them.

Compile-fail `.stderr` files change only with the guarantee they test, or in a change that moves the pinned toolchain, which updates `channel` and `rust-version` together and reblesses every case with `TRYBUILD=overwrite`.

## Display tests

Tests that open a real window (the remote endpoint, the MCP server against a live app, studio's launch test) are marked `#[ignore = "display: <reason>"]`, and a lint fails any `#[ignore]` whose reason does not start with `display:`. Run them under a headless display server, with no GPU, through the same script CI uses:

```sh
scripts/with-display.sh wayland cargo nextest run --profile display --run-ignored only
scripts/with-display.sh x11 cargo nextest run --profile display --run-ignored only
```

`wayland` starts weston's headless backend with the pixman renderer on a private socket, and `x11` runs under `xvfb-run -a`. Both need `weston` and `xvfb` installed.

## The docs site

The site is Zensical, with pages in `site/` and its navigation in `site/nav.toml`. Every Rust sample is included from a section of an `examples/` test or a compile-fail case, never written inline, and `cargo xtask docs-check` fails on inline Rust, a missing or unused section, a page missing from the navigation, a public module `site/coverage.toml` does not map, or a public item its page never mentions. `cargo xtask gen-docs` rewrites the generated parts: the navigation in `zensical.toml`, the Status page's upstream table from `upstream.toml`, and the Compile errors page.

```sh
cargo xtask docs-check
cargo xtask gen-docs
uvx zensical serve
uvx zensical build --strict
```

## How releases happen

CI runs on the owner's self-hosted runners only. When CI passes on `main`, its `release` job dispatches `release.yml` with the tested commit, and semantic-release cuts a release from the conventional commits since the last one, so docs-only and test-only commits release nothing. The twelve lockstep crates share the 0.0.x version. The probe line (`icedwright-types`, `icedwright-probe-macros`, `icedwright-probe` and `icedwright-protocol`) has its own 0.1 version, bumped by `scripts/probe-line.mjs` from commits scoped to those crates: a breaking one moves the line to 0.2, any other `feat`, `fix`, `perf` or `refactor` is a patch. `cargo-semver-checks` fails a probe-line change whose bump is too small. `scripts/publish.mjs` then publishes every crate not already at its version, in dependency order, so a release that stopped part way can be resumed.
