# AGENTS.md

Guidance for anyone, human or agent, changing this repository.

## Private notes

Read `PRIVATE.md` in the repository root before doing anything involving accounts, credentials, signing keys, external registrations or infrastructure. It is gitignored and holds details that must not appear in this repository. The pre-commit hook refuses any commit that tracks a `PRIVATE.md`. Never copy its contents into tracked files, commit messages, issues or pull requests. If it is missing, create it from the outline in the `new-repo-setup` skill and ask the owner for the details.

## What this is

icedwright is a test library for any iced 0.14 application: locators by role and name, actions that wait until a widget can take them, retrying assertions, a virtual clock, control over the app's tasks, snapshots, traces, audits, exploration, and tools for driving a running app. It is generic and is not shaped around any one consumer.

The design lives in `docs/plan/`. Start at `docs/plan/README.md`, which has the crate table, then read the file for the part you are changing. `docs/plan/review.md` holds rulings that settled disputes between files; where a ruling and a plan file disagree, the ruling wins and the file is out of date. If the code has to depart from the plan, update the plan in the same change and say why.

icedwright works on unmodified iced 0.14 from crates.io. Never add a `[patch.crates-io]` entry for any iced crate, and never depend on a fork. Changes icedwright would like in iced are proposals in `docs/plan/upstream.md`; until one ships upstream, the plan's interim behaviour (a deterministic workaround or a clear refusal) is what the code does.

Rules that hold across the workspace:

- The probe line (`icedwright-probe`, `icedwright-probe-macros`, `icedwright-types`, `icedwright-protocol`) is linked into users' apps and has its own 0.1 version, separate from the lockstep 0.0.x crates. The featureless probe's run-time dependencies are `iced_core` and `icedwright-types` only, plus its compile-time macro crate; the `probe-deps` check enforces it. A change to a probe-line crate needs a commit scoped to that crate (`feat(probe): ...`), and `cargo-semver-checks` fails a change whose bump is too small.
- Types more than one crate needs (roles, capability traits, units, virtual time, `Frame`, the chord grammar) live in `icedwright-types` and are never defined twice.
- The remote endpoint, which lets another process drive a running app, never reaches a release build of a user's app unless they turn its feature on explicitly.

## Commands

```sh
scripts/install-hooks.sh                                     # once per clone
cargo fmt --all
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo nextest run --workspace                                # unit, end-to-end and visual tests
cargo test --workspace --lib                                 # in-process leakage check; never visual tests
cargo test --workspace --doc                                 # doc tests (cargo will not mix --doc with --lib)
cargo test --workspace --test compile_fail                   # trybuild cases, pinned toolchain only
cargo nextest run --manifest-path examples/leaky/Cargo.toml  # the separate leaky workspace
cargo xtask lint-waits                                       # allowlisted clock exceptions
cargo xtask lint-seeds                                       # every proptest uses a fixed seed
cargo xtask lint-must-use                                    # #[must_use] placement
cargo xtask lint-tags                                        # every end-to-end test has its milestone tag
cargo xtask determinism                                      # runs the suite twice, compares traces
cargo bench -p icedwright-studio --bench actions             # times studio's common actions
cargo xtask docs-check                                       # docs coverage, snippets, navigation
cargo xtask gen-docs                                         # regenerates generated reference pages
cargo build --all-features -p examples-remote-demo           # display tests start this binary
cargo build --release --features remote -p examples-remote-demo  # and this one, which must refuse
scripts/with-display.sh wayland cargo nextest run --profile display --run-ignored only   # or x11
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps
uvx zensical serve                                           # docs site locally
uvx zensical build --strict
node --test scripts/*.test.mjs                               # release script tests
```

The workspace builds on the toolchain pinned in `rust-toolchain.toml`, which is also its `rust-version`. Never pass `+stable` or another toolchain in this repo. Moving the toolchain is its own `build:` commit that changes `channel` and `rust-version` together and reblesses every compile-fail `.stderr` with `TRYBUILD=overwrite`. Outside a toolchain move, a `.stderr` changes only alongside the guarantee it tests.

## Conventions

- UK English everywhere (behaviour, colour, organise). No emojis. No em or en dashes in code, comments or prose; the pre-commit hook rejects both. Avoid numbered lists unless order matters.
- Comments only where the code is not obvious. Describe current behaviour, never history or the conversation that produced it.
- Add crates with `cargo add` so the latest versions are used. Prefer native Rust crates, vendored where not, so everything can build statically.
- No `unwrap`, `expect`, `panic!` or `unreachable!` outside tests. Guard clauses (`let ... else`, early return) over nesting.
- Write idiomatic Rust and let the type system catch every mistake it can at compile time: role types with sealed capability traits, gated methods with method-level `where` clauses, typed test ids and task names, unit newtypes, compile-time checked `sel!` and `chord!` literals, `#[must_use]` on types and functions (never on impl blocks). A mistake that can only be found at run time returns a precise error value, never a panic. Every compile-time guarantee has a trybuild case in that crate's `tests/compile_fail/`.
- Constructor dependency injection where it makes code testable. Prefer `&impl Trait` over named generic parameters where either works.
- `cargo clippy` with `-D warnings` must pass. Fix warnings and remove unused code rather than silencing lints. The sanctioned exceptions are: `#[expect(clippy::disallowed_methods, reason = "...")]` on code that legitimately runs on the virtual clock, each listed in `xtask/allowed-waits.txt`; `#![allow(dead_code, reason = "...")]` on a `tests/common` module shared by several test binaries, since each binary uses a different subset; and `allow` attributes that icedwright's own macros emit into generated code, or that compile-fail cases need to isolate the error they test.
- Any network or IPC call (the remote transport, the MCP server, example apps' APIs) goes behind a trait annotated `#[cfg_attr(test, mockall::automock)]`. Orchestration around it is a pure function taking `&dyn Trait`, unit-tested with the mock for the happy path, the skipped path and each error. Tests that need a real socket or display are marked `#[ignore = "display: ..."]` and run through `scripts/with-display.sh`.
- Python, where any exists, uses uv and ruff; the pre-commit hook runs ruff on staged Python files.
- Conventional commits (`feat(locator): ...`, `fix(harness): ...`). The `commit-msg` hook checks the format and semantic-release reads it.

## Tests

A feature is done when it has all of these:

- Unit tests beside the code for every decision it makes.
- An end-to-end test that drives one of the apps in `examples/` through the public API, the way a user would, using only features of its milestone or earlier.
- A trybuild case for each compile-time guarantee it makes.
- A docs page, or a change to one, whose code samples are included from tested files rather than written inline.

Every test gives the same result on every run, on every machine and under any load.

- Never sleep or use fixed delays, in tests or in library code. Wait for a condition: a node appearing, a task finishing, a value changing. Waits run on virtual time; the only real-time limit is the hang detector, which fails a step only when nothing at all has progressed for its whole window.
- A flaky test is a bug to fix straight away. Never add retries, and never mark a timing-dependent test as an expected failure. Fix the race.
- Every proptest takes its seed from `seeded(..)`, so CI runs are fixed. Random seeds are opt-in locally and printed.
- Test code and test fixtures do not change production code. If a test needs a hook that does not exist, ask first.
- Visual snapshots render with tiny-skia and bundled fonts, and run one test per process under nextest; under plain `cargo test` they fail with a fixed error.

## Docs

- The docs site is Zensical; `docs/plan/docs-site.md` describes its source, navigation and checks. Each feature change ships its page in the same change, and a page appears in the navigation only once its milestone ships.
- Write docs prose in the style of the `doc-writing` skill: the answer first, specific facts, no hype, no stock closing sections. Keep the README short and plain, and leave out anything that goes stale fast, such as folder layouts or test counts.

## Git and pull requests

- Never push, create branches, open pull requests or create repositories unless the owner asked for it in this session and confirmed it.
- Never `git stash` or `git stash pop` unless told to. Use non-destructive ways to look at other states, such as `git show` or a worktree.
- Commits go out under the owner's identity. Never add a co-authored-by or generated-by trailer.
- A pull request description is written for someone who does not know the codebase, in this shape: a one-sentence overview; which issue it closes; a "What it does" section of up to five bullets, each a short heading and one sentence; a "Tests" section only if tests were added; and a "Breaking changes / assumptions" section of one-sentence bullets.
- At the end of a long task or a pull request, list the five things you assumed or were least sure of, and anything important the task overlooked.

## CI

CI runs on the owner's self-hosted runner pool only: `runs-on: [self-hosted, sophie]` for Linux and `[self-hosted, Windows, X64]` for Windows. Every matrix combination keeps `self-hosted`. Never use a GitHub-hosted runner for anything, including releases, docs and scheduled jobs; a lint script fails any workflow that does. If a job needs capacity the pool lacks, leave it disabled or queued and state why. Never dispatch or rerun an old revision that still selects hosted runners. Every job that can run on a pull request keeps the same-repository guard so forks never reach the runners. Actions are pinned by commit SHA.

## Agents

- Subagents run on the same model as the main session. Never pick a smaller model for them.
- The agent that wrote a change never reviews it. Start a separate reviewer with fresh context and give it the code and the plan, not your conclusions.
