# CI and releases

Every job in this repository runs on the self-hosted pool: `[self-hosted, sophie]` for Linux and `[self-hosted, Windows, X64]` for Windows, with no GitHub-hosted runner anywhere, including matrix entries, scheduled jobs, the docs deploy and the release. A script in the lint job reads every workflow file and fails if a `runs-on` is anything else, so the rule holds after the plan is forgotten. Releases follow iced-cube's setup (`iced-cube/.github/workflows/release.yml` and `.releaserc.json`): semantic-release on `main`, conventional commits, crates.io trusted publishing. But icedwright publishes seventeen crates, not one. All of them go out in dependency order from a single `cargo publish --workspace`, with a resume path for a run that dies halfway. Thirteen share one 0.0.x version set by semantic-release. The other four, the probe line (`icedwright-probe`, `icedwright-probe-macros`, `icedwright-types` and `icedwright-protocol`), are linked into apps and iced-cube, so they share a separate 0.1 version that the release tooling bumps from conventional commits scoped to those crates, and `cargo-semver-checks` fails any change whose bump is too small. The workspace builds on one pinned Rust toolchain, which is also its `rust-version`, because the trybuild compile-fail tests compare the compiler's messages word for word.

## Rules for every workflow

- `runs-on` is a literal list containing `self-hosted` and either `sophie` or `Windows, X64`. No expressions in `runs-on`, so a matrix varies other things (the display server, the toolchain) and never the runner. If no runner of the right kind is free, the job waits in the queue. Nothing falls back.
- Every job that a `pull_request` event can start carries the same-repository guard from iced-cube's `ci.yml`, so a pull request from a fork never reaches the runners:

  ```yaml
  if: github.event_name != 'pull_request' || github.event.pull_request.head.repo.full_name == github.repository
  ```

  No workflow uses `pull_request_target`.
- Every third-party action is pinned to a full commit SHA with the version in a comment, looked up with `gh api repos/<owner>/<repo>/commits/<tag>`. Bumping one is a `ci:` commit that changes the SHA and the comment together. The versions the workflows start from:

  | Action | Version | SHA |
  |---|---|---|
  | `actions/checkout` | v7.0.1 | `3d3c42e5aac5ba805825da76410c181273ba90b1` |
  | `actions/setup-node` | v7.1.0 | `949feb2413d6458794dcd2491c4babbbce0c15c1` |
  | `actions/upload-artifact` | v7.0.2 | `cf430e030ddbb5b0abf93d22962f4752f3646cd9` |
  | `actions/upload-pages-artifact` | v5.0.0 | `fc324d3547104276b827a68afc52ff2a11cc49c9` |
  | `actions/configure-pages` | v6.0.0 | `45bfe0192ca1faeb007ade9deae92b16b8254a0d` |
  | `actions/deploy-pages` | v5.0.1 | `368f82528645a54fb793d4d04e342629a3f51346` |
  | `astral-sh/setup-uv` | v10.4.0 | `1db35dd8eee11c5894872e0b383ae6c406cf738d` |
  | `rust-lang/crates-io-auth-action` | v1.0.6 | `3268eb413133e2960fa4ae0e963ca76380c54cd9` |

  lychee comes from `scripts/ci/tools.toml` like the other prebuilt tools, checked against its SHA-256, rather than from `lycheeverse/lychee-action`, which downloads it unchecked. semantic-release 26 needs Node 26.13 or later, so the workflows set up Node 26.

- `permissions: contents: read` at the top of each workflow; a job that needs more asks for it, as listed below. `actions/checkout` always runs with `persist-credentials: false`.
- No Dependabot version updates and no hosted third-party CI integrations (coverage uploaders, bots that run their own jobs). Anything of that kind would need its own self-hosted job.
- The Linux runners are ephemeral VMs with Rust stable, Node and build tools. Nothing else is assumed to be installed; a job that needs a tool installs a pinned, checksummed copy.

`scripts/check-workflows.mjs` enforces the first three rules. It parses each file under `.github/workflows/` with a small reader for the block-style YAML subset the workflows use (`scripts/lib/yaml.mjs`, Node built-ins only, so the lint job needs no `npm ci`), which throws on anything outside that subset rather than misreading it, follows local reusable workflows (`uses: ./.github/workflows/x.yml`), and fails on a `runs-on` that is not a literal self-hosted list, a `uses:` that is not a 40-character SHA (local paths excepted), a missing guard on a job reachable from `pull_request`, or any `pull_request_target` trigger.

## Workflows

| File | Triggers | Gates a release |
|---|---|---|
| `ci.yml` | push to `main`, pull request, manual | yes |
| `windows.yml` | push to `main`, manual, `workflow_call` (so `scheduled.yml` can call it weekly) | no |
| `release.yml` | dispatched by `ci.yml`, or manual with a tag to resume publishing | it is the release |
| `scheduled.yml` | Mondays at 04:00 UTC, manual | no |

### ci.yml

```yaml
name: CI
on:
  push:
    branches: [main]
  pull_request:
  workflow_dispatch:
permissions:
  contents: read
concurrency:
  group: ci-${{ github.ref }}
  cancel-in-progress: ${{ github.ref != 'refs/heads/main' }}
env:
  CARGO_TERM_COLOR: always
  RUSTFLAGS: -D warnings
```

| Job | Runs |
|---|---|
| `lint` | `cargo fmt --all -- --check`; `cargo clippy --locked --workspace --all-targets --all-features -- -D warnings` (which also enforces the sleep ban through `clippy.toml`'s `disallowed-methods`); `cargo hack clippy --each-feature --no-dev-deps` per published crate; `RUSTDOCFLAGS="-D warnings" cargo doc --locked --workspace --no-deps --all-features`; `cargo deny check`; `cargo xtask lint-waits`; `cargo xtask lint-must-use` (every public `*Handle`, `*Builder`, `Expect*`, `*Report` and `*Config` type carries `#[must_use]`, which clippy only checks on functions); `cargo xtask lint-seeds` (every `proptest!` block is seeded from its test name, `testing.md`); `cargo xtask docs-check`; `uvx ruff check site/hooks`; `node --test scripts/*.test.mjs`; `node scripts/check-workflows.mjs`; `node scripts/check-ignores.mjs`; `node scripts/check-workspace.mjs` |
| `deps` | the probe-line checks below: the featureless probe's dependencies, one copy of each probe-line crate in every graph, no remote symbols in a release build, and `cargo-semver-checks` with the bump rule |
| `compile_fail` | every crate's `compile_fail` trybuild target on the pinned toolchain (below) |
| `test` | `cargo nextest run --locked --workspace --all-features`; the plain `cargo test` run, `cargo test --workspace --lib` then `cargo test --workspace --doc` (`review.md` asks for `cargo test --workspace --lib --doc`, but Cargo 1.98 refuses that with "can't mix --doc with other target selecting options", so it is two calls with the same reach), which never reaches a visual snapshot and covers doc tests nextest does not run; the `leaky` example's own workspace; the matrix-name and recorder-output checks (below). Uploads `target/icedwright/` on failure |
| `determinism` | `cargo xtask determinism` (below) |
| `display` | tests that need a real window, under a headless display server, as a matrix over Wayland and X11 (below) |
| `package` | `cargo package --locked` for each published crate, and a listing check |
| `site` | docs check, strict Zensical build, lychee offline, Playwright at desktop and mobile widths (`docs-site.md`) |
| `release` | push to `main` only, after the gating jobs, and only while the repository variable `RELEASES` is `on`: dispatches `release.yml` with the tested SHA. `permissions: actions: write` |
| `pages` | push to `main` only, after the gating jobs, and only while the repository variable `PAGES` is `on` (Pages must be enabled with GitHub Actions as its source): deploys the `site` artefact. `permissions: pages: write, id-token: write`, environment `github-pages` |

Both variables are unset until the owner turns them on, so a green `main` publishes nothing before the first crates are published by hand and Pages exists.

The gating jobs are `lint`, `deps`, `compile_fail`, `test`, `determinism`, `package` and `site`. There is no separate MSRV job: `rust-version` is the pinned toolchain, so every job above is the MSRV check. `display` joins them once the owner confirms the apt assumption below; until then it runs on every push and pull request but is left out of `release` and `pages`' `needs`.

A job reads, for example:

```yaml
  test:
    name: Test (Linux)
    if: github.event_name != 'pull_request' || github.event.pull_request.head.repo.full_name == github.repository
    runs-on: [self-hosted, sophie]
    timeout-minutes: 60
    steps:
      - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7.0.1
        with:
          persist-credentials: false
      - name: Toolchain
        run: rustup toolchain install
      - name: Tools
        run: scripts/ci/install-tools.sh cargo-nextest
      - name: Test
        run: cargo nextest run --locked --workspace --all-features
      - name: Doc tests
        run: |
          cargo test --locked --workspace --all-features --lib
          cargo test --locked --workspace --all-features --doc
      - name: Leaky example
        run: cargo nextest run --locked --manifest-path examples/leaky/Cargo.toml
      - name: Matrix names and recorder output
        run: cargo xtask check-generated-tests
      - name: Upload icedwright output
        if: failure()
        uses: actions/upload-artifact@cf430e030ddbb5b0abf93d22962f4752f3646cd9 # v7.0.2
        with:
          name: test-failures
          path: target/icedwright
          if-no-files-found: ignore
```

`rustup toolchain install` with no argument installs the toolchain named in the repo's `rust-toolchain.toml` (below), with the components listed there.

`examples/leaky` is its own Cargo workspace (`testing.md`), so `--workspace` never builds it; the step above runs its clock-leak, `NonTokioTimeBackend` and watchdog tests. The matrix-name and recorder-output step joins `ci.yml` with the milestones that ship the matrix and the recorder (Visual snapshots and the matrix, Traces and studio), since neither has an input before then. `cargo xtask check-generated-tests` runs `cargo nextest list` on the `notes` matrix test and asserts the generated names (`beyond.md`), and checks that `examples/recorded/tests/` matches the recorder's insta snapshot, so the compiled recorder output is the current output (`testing.md`).

Everything icedwright writes goes under `target/icedwright/` (`traces/`, `snapshots-failed/`, `coverage/`), so one upload step catches it all.

`.config/nextest.toml` defines the `default`, `display` and `determinism` profiles with `retries = 0` in all three (`determinism` only lengthens the hang bound for `cargo xtask determinism`'s overloaded run), so a flaky test fails the first time it flakes, and gives both `default-filter = "not binary(compile_fail)"`, so nextest never runs the trybuild targets; only the `compile_fail` job does, with `cargo test --test compile_fail`. The targets are declared `test = false` (`testing.md`), so a plain local `cargo test` skips them and stays fast. Visual snapshots run only under nextest, which gives each test its own process; the plain `cargo test --lib` and `--doc` runs never reach one, and no rustdoc example renders a snapshot. `.cargo/config.toml` sets the fixed proptest seed policy that `testing.md` owns, so CI never draws a fresh seed. `cargo nextest`, `cargo hack`, `cargo deny`, `cargo-semver-checks` and lychee come as prebuilt release binaries checked against a SHA-256 in `scripts/ci/tools.toml`, installed by `scripts/ci/install-tools.sh` on Linux and `scripts/ci/install-tools.ps1` on Windows. Building them with `cargo install` on every cold VM would add minutes to each run.

`cargo deny` checks licences (MIT, Apache-2.0 and the permissive set iced already pulls in), advisories, and bans a second version of `iced_core`, `iced_runtime`, `iced_widget` or any probe-line crate anywhere in the graph.

`.cargo/config.toml` also sets `ICED_TEST_BACKEND = "tiny-skia"` and `ICED_BACKEND = "tiny-skia"` (read by `iced_test-0.14.0/src/simulator.rs` line 77 and `iced_renderer-0.14.0/src/fallback.rs` line 278), so every job renders on the CPU and no job needs a GPU.

### The compile-fail job and the pinned toolchain

The API turns every mistake the type system can see into a compile error (`review.md`, "Idiomatic Rust and compile-time checking"), and each of those errors is tested with trybuild: a case is a file that must fail to compile, with the expected compiler output committed beside it as a `.stderr` file. trybuild fails when the output differs, and rustc's wording, spans and notes change between releases, so these tests only hold on one exact toolchain.

So the workspace pins one. `rust-toolchain.toml` at the repo root:

```toml
[toolchain]
channel = "1.98.1"
components = ["rustfmt", "clippy"]
profile = "minimal"
```

Every job, every contributor's checkout and the separate `leaky` workspace (which sits below the root) build with it, so a `.stderr` that passes locally passes in CI. The workspace's `rust-version` is the same `1.98.1` (`review.md`, round two). With Cargo's MSRV-aware resolver (edition 2024's default), a lower `rust-version` would make `cargo add` pick older crates, against the rule that it brings the latest; with the two equal it picks the newest release that builds on the pin, and the pinned toolchain is the MSRV check. Users on an older compiler are told so by Cargo.

Moving the toolchain is a deliberate change of its own: a `build:` commit that changes `channel` and `rust-version` together and reblesses every `.stderr` with `TRYBUILD=overwrite`, so a reviewer reads each message change. It is due when a dependency's newest release needs a newer compiler (Cargo then holds that dependency back, and the scheduled newest-stable run shows it) or when a new stable release is two weeks old and the scheduled run is green on it.

Compile-fail cases have one home (`testing.md` owns the layout): each crate's `tests/compile_fail/*.rs`, each with its `.stderr`, run by one test target per crate declared as `[[test]] name = "compile_fail", path = "tests/compile_fail.rs", test = false` (so only an explicit `--test compile_fail` runs it), whose body is `trybuild::TestCases::new().compile_fail("tests/compile_fail/*.rs")`. Cargo does not treat the `tests/compile_fail/` directory as a target of its own, because it has no `main.rs`. The docs site includes the cases from those paths (`docs-site.md`). The `test` job's nextest filter excludes `binary(compile_fail)`, so each case compiles once, in this job:

```yaml
  compile_fail:
    name: Compile-fail (pinned toolchain)
    if: github.event_name != 'pull_request' || github.event.pull_request.head.repo.full_name == github.repository
    runs-on: [self-hosted, sophie]
    timeout-minutes: 30
    steps:
      - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7.0.1
        with:
          persist-credentials: false
      - name: Toolchain
        run: rustup toolchain install
      - name: Check the pin
        run: test "$(rustc --version | cut -d' ' -f2)" = "$(sed -n 's/^channel = "\(.*\)"/\1/p' rust-toolchain.toml)"
      - name: Compile-fail tests
        run: cargo test --locked --workspace --all-features --test compile_fail
        env:
          TRYBUILD: ""
      - name: Upload actual compiler output
        if: failure()
        uses: actions/upload-artifact@cf430e030ddbb5b0abf93d22962f4752f3646cd9 # v7.0.2
        with:
          name: compile-fail
          path: target/tests/trybuild
          if-no-files-found: ignore
```

The pin check fails the job with both versions printed if anything overrides the toolchain (a stray `RUSTUP_TOOLCHAIN`, a `+stable` in a script), because the comparison would then be against a different compiler. `TRYBUILD` is set empty so an `overwrite` left in a runner's environment can never bless output in CI. `cargo test --workspace --test compile_fail` runs the target in every crate that has one, so a crate gains coverage by adding the target, with no change here. The Windows job does not run these: rustc's output on Windows differs in paths, and one platform's messages are enough to keep the docs true.

### The deps job

The probe line ships in apps' release builds and is shared with iced-cube, so four things about it are checked on every change:

- Dependencies. `cargo xtask probe-deps` reads `cargo tree -p icedwright-probe -e normal,build --no-default-features --depth 1` and fails unless the direct dependencies are exactly `iced_core`, `icedwright-types` and the proc-macro crate `icedwright-probe-macros` (`review.md`, round two). The derive crate compiles `syn` and `quote` on the host at build time and links nothing into the app. With `semantics` or `control` the tree may grow by the crates those features name, and must still contain no tokio (`testing.md`).
- One copy. `cargo tree --workspace -d -i <crate>` prints nothing for each of the four probe-line crates, and the same with `--manifest-path examples/leaky/Cargo.toml`. Two copies would give two `Annotation` types, and the second copy's annotations would vanish with no compile error (`semantics.md`). The workspace root's `[patch.crates-io]` entries for the four are what make in-repo iced-cube (in `examples/cube` and the studio) use the path copies; this check fails if a patch ever stops applying.
- No remote code by accident. `cargo xtask probe-symbols` builds `examples/notes` in release without the `remote` feature and fails if its symbol table contains any `icedwright_probe::remote` symbol (`remote.md`).
- The bump matches the change. `cargo xtask probe-line-check` runs `cargo semver-checks --package icedwright-probe --package icedwright-probe-macros --package icedwright-types --package icedwright-protocol --baseline-version <last probe-line release>` and reads the commits since the last `probe-v*` tag. It fails when semver-checks finds a breaking change and no commit scoped to a probe-line crate is marked breaking (`feat(types)!:`), and when a probe-line crate's `src/` or `Cargo.toml` changed since the tag but no releasing commit (`feat`, `fix`, `perf`, `refactor`) is scoped to one of them and no commit carries a `Probe-Line: defer` trailer, because the release tooling would then skip the probe line and the lockstep crates would publish against a crates.io probe that lacks the change. The decision is a pure function of the semver-checks verdict, the commit list and the changed paths, unit-tested with fakes; the commands are a thin shell around it.

### The determinism job

`testing.md` defines the check and this job runs it as written there: `cargo xtask determinism` runs the end-to-end suite under nextest, one process per test, twice with `ICEDWRIGHT_TRACE=always`, once quietly and once with twice as many test threads as cores and `cargo xtask burn` keeping every core busy, into `target/icedwright/determinism/a` and `b`. It first fails if either directory holds fewer trace files than `cargo nextest list` reports end-to-end tests, so a run that wrote nothing cannot pass. Tests that boot no harness and only run another test of their binary as a child process are listed in `CHILD_PROCESS_TESTS` and not counted, since the child is in the suite and writes its own trace. It then compares the traces byte for byte and prints the first differing step. Traces hold virtual instants relative to boot and per-harness ids, with real timings in a member the comparison skips (`tooling.md`).

```yaml
      - name: Determinism
        run: cargo xtask determinism
      - name: Upload both trace sets
        if: failure()
        uses: actions/upload-artifact@cf430e030ddbb5b0abf93d22962f4752f3646cd9 # v7.0.2
        with:
          name: determinism
          path: target/icedwright/determinism
```

It runs on every pull request and gates releases. The burner keeps the whole runner VM busy for the length of the suite, which is safe because each VM runs one job and is then thrown away.

### The display job

Most of icedwright never opens a window. The remote endpoint, the MCP server driving a real binary, headed mode and the studio's own launch test do, and those tests are marked `#[ignore = "display: <reason>"]`. Plain `cargo test` and the `test` job skip them. The `display` job runs exactly them with `cargo nextest run --profile display --run-ignored only`, and `scripts/check-ignores.mjs` fails the lint job if any `#[ignore]` in the workspace has a reason that does not start with `display:`, so `--run-ignored only` never sweeps in anything else.

Display tests wait in real time, because a real binary runs on the real clock. Every such wait is for a condition (the endpoint accepting, a node appearing) and defaults to 30 seconds (`review.md`, the watchdog ruling); the display suite never lowers it.

The runners have no display server installed, so the job installs one. It is a matrix over two servers on the same runner label:

```yaml
  display:
    name: Display (${{ matrix.server }})
    if: github.event_name != 'pull_request' || github.event.pull_request.head.repo.full_name == github.repository
    runs-on: [self-hosted, sophie]
    timeout-minutes: 45
    strategy:
      fail-fast: false
      matrix:
        server: [wayland, x11]
    steps:
      - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7.0.1
        with:
          persist-credentials: false
      - name: Display server
        run: |
          for _ in $(seq 120); do
            pgrep -x 'apt|apt-get|dpkg|unattended-upgr' >/dev/null || break
            sleep 5
          done
          if ! { sudo apt-get -o DPkg::Lock::Timeout=600 update -qq && sudo apt-get -o DPkg::Lock::Timeout=600 install -y --no-install-recommends weston xvfb xauth libxkbcommon0 libxkbcommon-x11-0 libwayland-client0; }; then
            echo "::error::display tests need weston and Xvfb; apt-get install failed on this runner, see ci-release.md"
            exit 1
          fi
      - name: Toolchain
        run: rustup toolchain install
      - name: Tools
        run: scripts/ci/install-tools.sh cargo-nextest
      - name: Display tests
        run: scripts/with-display.sh ${{ matrix.server }} cargo nextest run --locked --workspace --all-features --profile display --run-ignored only
```

`scripts/with-display.sh wayland` makes a private `XDG_RUNTIME_DIR`, starts `weston --backend=headless --renderer=pixman --socket=icedwright-$GITHUB_RUN_ID --idle-time=0`, waits for the socket file to appear (bounded at 30 seconds, after which it prints weston's log and exits 1), exports `WAYLAND_DISPLAY`, unsets `DISPLAY`, runs the command and stops weston. With `x11` it runs the command under `xvfb-run -a`, which picks a free display number, and unsets `WAYLAND_DISPLAY`. The Contributing page tells people to run the same script locally. iced 0.14's winit build has both backends on by default (`iced_winit-0.14.1/Cargo.toml`, `default = ["x11", "wayland"]`), so the matrix checks both paths a Linux user might take. The pixman renderer and `ICED_BACKEND=tiny-skia` keep it off the GPU.

The job uses the ordinary `[self-hosted, sophie]` label. `testing.md` suggested a separate label carried only by runners with a display server installed, but no such label exists in the pool, so a job asking for one would sit queued forever. Installing weston and Xvfb with apt at the start of the job avoids that, at the cost of one package install per run.

That rests on an assumption the owner must confirm: that every `sophie` runner lets a job run `sudo apt-get install` and reach a Debian mirror or cache. iced-cube's `demo.yml` installs packages the same way, and the first review found the runner user has passwordless sudo, but nobody has confirmed it as policy. Until the owner does, the job runs but does not gate releases. If the install fails, the step stops the job with the `::error::` message above and the job fails. It never retries on another kind of runner and never counts the tests as passed. If the owner says installs are not allowed, the job gets `if: false` and a comment stating that reason until the runner image carries weston and Xvfb. Recommended either way: add `weston` and `xvfb` to the Linux runner image's package list, which removes the install step and the assumption together.

### The package job

`cargo package --locked` for each crate whose `publish` is not `false`, listed by `scripts/publishable.mjs` from `cargo metadata`. Cargo packages the set together, resolving the not-yet-published local dependencies through a temporary local registry, so the job proves the whole set would build from crates.io as uploaded. A second step runs `cargo package --list` per crate and fails if a crate's file list lacks `LICENSE-MIT` and `LICENSE-APACHE`, or contains `PRIVATE.md`, `docs/plan/` or anything under `examples/`.

### windows.yml

```yaml
on:
  push:
    branches: [main]
  workflow_dispatch:
  workflow_call:

jobs:
  test:
    name: Test (Windows)
    runs-on: [self-hosted, Windows, X64]
    timeout-minutes: 60
    env:
      CARGO_PROFILE_DEV_DEBUG: 0
      CARGO_PROFILE_TEST_DEBUG: 0
    steps:
      - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7.0.1
        with:
          persist-credentials: false
      - name: Toolchain
        run: rustup toolchain install
      - name: Tools
        run: scripts/ci/install-tools.ps1 cargo-hack cargo-nextest
      - name: Probe without remote
        run: cargo hack check --locked -p icedwright-probe --each-feature --exclude-features remote
      - name: Test
        run: cargo nextest run --locked --workspace --exclude examples-remote-demo
      - name: Doc tests
        run: |
          cargo test --locked --workspace --exclude examples-remote-demo --lib
          cargo test --locked --workspace --exclude examples-remote-demo --doc
```

The `remote` feature is skipped on Windows, and the step name says so, because the endpoint's first transport is a Unix socket. The transport sits behind a trait (`remote.md`), with Windows named pipes planned for a later milestone; until then `remote` does not build on Windows and the Status page says so. `icedwright-remote` and `icedwright-mcp` still build and run their unit tests there against the mocked transport, with the Unix-socket implementation behind `cfg(unix)`. `remote-demo` needs the real socket and is excluded.

The job runs on pushes to `main`, by hand, and weekly. It does not run on pull requests and does not gate a release, as in iced-cube, because Windows runners take several minutes to come up and capacity is small. Display tests stay ignored there.

### scheduled.yml

Weekly, for the failures that do not come from a commit:

- The `test` job's commands on the newest stable Rust (`cargo +stable`), so a compiler release that breaks the build is seen before the pin is bumped. The compile-fail targets are left out here, because their messages are expected to change with the compiler; they are reblessed when the pin moves. Clippy runs there too, with `-D warnings`, so a new lint is fixed before the pin moves rather than in the same change.
- `cargo update` then the `test` job's commands, so a new iced 0.14.x patch or a dependency's semver-compatible release that breaks icedwright shows up before a user hits it. The updated `Cargo.lock` is uploaded as an artefact, not committed.
- `cargo deny check advisories` against the current advisory database.
- lychee with network access over `site-build/`, for external links. On pull requests these are skipped, because a third-party site being down is not a reason to fail a change. Loopback addresses, which only appear as example servers in code samples, and the theme's GitHub edit links, which redirect to sign-in whatever the path and draw GitHub's rate limit with one per page, are excluded.
- Exploration and the property tests with fresh seeds, and the fuzz target for a fixed number of iterations, as `testing.md` describes. Each seed is printed, and a failure uploads it with the shrunk case. This job, and the Miri step below, install a nightly toolchain; nowhere else uses one, so pull requests need stable alone.
- Miri over the `Named` pin projection tests (`effects.md`).
- The site built with the newest Zensical (`uvx zensical build --strict`), so a release that breaks the config is seen before anyone bumps the pin.
- A call to `windows.yml`.

A failed scheduled run notifies the owner by GitHub's normal workflow-failure email.

## Releases

semantic-release runs from `release.yml`, dispatched by `ci.yml`'s `release` job with the SHA CI tested. The dispatch exists because crates.io trusted publishing refuses `workflow_run` triggers (iced-cube's `release.yml` notes the same). The release job checks out `main`, stops quietly if `main` has moved past the tested SHA (a later CI run will release it), does a dry run to see whether anything is due, then gets a crates.io token from `rust-lang/crates-io-auth-action` and runs semantic-release, in the `crates-io` environment with `contents: write`, `issues: write`, `pull-requests: write` and `id-token: write`, as iced-cube's does.

### Versions

Twelve crates share the lockstep version. Four more form the probe line, with one shared version of their own:

- `icedwright-types`: the runtime `Role` enum, role marker types and capability traits, the pixel units, virtual time types, `Frame`, the chord grammar and the `Messages` trait. No dependencies beyond an optional `serde` feature (`review.md`, round two).
- `icedwright-probe-macros`: the proc macros apps use in production code, `#[derive(TestId)]` and `#[derive(Messages)]`. Task names are the probe's declarative `task_name!`, not a derive.
- `icedwright-probe`: annotations, `task_name!` and named tasks, the optional remote endpoint.
- `icedwright-protocol`: the wire types, which the probe's `remote` feature uses, so a lockstep pin there would force a probe release with every icedwright release.

The root `Cargo.toml` has:

```toml
[workspace.package]
version = "0.0.1"
edition = "2024"
rust-version = "1.98.1"
license = "MIT OR Apache-2.0"
repository = "https://github.com/sam-ruff/icedwright"

[workspace.dependencies]
icedwright-types = { path = "crates/icedwright-types", version = "0.1.0" }
icedwright-probe-macros = { path = "crates/icedwright-probe-macros", version = "=0.1.0" }
icedwright-probe = { path = "crates/icedwright-probe", version = "0.1.0" }
icedwright-protocol = { path = "crates/icedwright-protocol", version = "0.1.0" }
icedwright-semantics = { path = "crates/icedwright-semantics", version = "=0.0.1" }
# one line per lockstep crate
iced = "0.14"

[patch.crates-io]
icedwright-types = { path = "crates/icedwright-types" }
icedwright-probe-macros = { path = "crates/icedwright-probe-macros" }
icedwright-probe = { path = "crates/icedwright-probe" }
icedwright-protocol = { path = "crates/icedwright-protocol" }
```

`rust-version` equals the pinned toolchain (above). `iced` stays a caret requirement so users get 0.14.x patches; the `cargo deny` ban keeps the graph to one copy. Each lockstep crate sets `version.workspace = true` and takes its siblings with `icedwright-semantics.workspace = true`. The exact `=` requirement means a user can never resolve `icedwright` 0.0.5 against `icedwright-macros` 0.0.4, which matters because the macros generate code under `icedwright::__private`. The probe pins its derive crate exactly for the same reason.

The four probe-line crates set their own `version`, start at 0.1.0 and always share one number. The probe's annotation types travel through `Operation::custom` and are downcast by type, so every crate in an app's graph must see one probe. iced-cube depends on `icedwright-probe = "0.1"`, so an icedwright release never forces a second copy on an app. Inside the workspace, the lockstep crates require the probe line's current version as a caret (`"0.1.4"` means `>=0.1.4, <0.2`), so a lockstep release that uses a new probe API cannot resolve against an older probe from crates.io. A breaking probe-line change moves the line to 0.2, which needs an iced-cube release on the new line before `icedwright-studio` can publish, because the studio takes iced-cube from crates.io.

### How the probe line is bumped

semantic-release versions the lockstep crates. The probe line is bumped by `scripts/probe-line.mjs`, from conventional commits scoped to its crates: `types`, `probe-macros`, `probe` or `protocol` (the `commit-msg` hook accepts these scopes). It reads the commits since the last `probe-v*` tag:

| Commits since the tag, scoped to a probe-line crate | Bump |
|---|---|
| any marked breaking (`feat(types)!:` or a `BREAKING CHANGE:` footer) | minor, 0.1.4 to 0.2.0 |
| otherwise any `feat`, `fix`, `perf` or `refactor` | patch, 0.1.4 to 0.1.5 |
| none | no probe-line release |

On a bump it writes the new version into the four manifests, the `=` pin on `icedwright-probe-macros`, the caret requirements in `[workspace.dependencies]`, and `Cargo.lock`. A scoped `feat` or `fix` is also a releasing commit for semantic-release, so every probe-line release happens inside a lockstep release run, and the lockstep crates published in that run already require the new probe version. The `deps` job's `probe-line-check` makes sure the scopes are honest: a change to a probe-line crate's files with no scoped releasing commit, or a breaking change by `cargo-semver-checks` with no breaking commit, fails CI before merge. Until a probe-line crate has a first published version there is no baseline, and the semver check skips that crate by name.

`scripts/set-version.mjs <version>` rewrites `[workspace.package] version`, every `version = "=..."` on the line of a lockstep crate in `[workspace.dependencies]`, and the `version` of each lockstep member in `Cargo.lock`, without touching any other line; the probe-line crates are named in the script and skipped. It follows iced-cube's `set-version.mjs`, generalised from one crate to the workspace, and keeps its regex approach so it needs no network. `scripts/check-workspace.mjs` fails if a lockstep crate sets its own version, if a probe-line crate does not, if the four probe-line versions differ, if a lockstep crate's requirement on the probe line is below the line's version, if a sibling is taken by path without the workspace entry, or if a `[patch.crates-io]` entry for a probe-line crate is missing.

A crate whose milestone has not arrived sets `publish = false`. It joins the release in its milestone by removing that line, after the owner's hand first publish below.

### .releaserc.json

As iced-cube's, with the workspace in place of the single crate:

```json
{
  "branches": ["main"],
  "tagFormat": "v${version}",
  "plugins": [
    ["@semantic-release/commit-analyzer", {
      "preset": "conventionalcommits",
      "releaseRules": [
        { "breaking": true, "release": "patch" },
        { "type": "feat", "release": "patch" },
        { "type": "refactor", "release": "patch" },
        { "type": "perf", "release": "patch" }
      ]
    }],
    ["@semantic-release/release-notes-generator", { "preset": "conventionalcommits" }],
    ["@semantic-release/changelog", { "changelogFile": "CHANGELOG.md" }],
    ["@semantic-release/exec", {
      "prepareCmd": "node scripts/set-version.mjs ${nextRelease.version} && node scripts/probe-line.mjs bump",
      "publishCmd": "node scripts/publish.mjs",
      "successCmd": "node scripts/probe-line.mjs tag"
    }],
    ["@semantic-release/git", {
      "assets": ["CHANGELOG.md", "Cargo.toml", "Cargo.lock", "crates/icedwright-types/Cargo.toml", "crates/icedwright-probe-macros/Cargo.toml", "crates/icedwright-probe/Cargo.toml", "crates/icedwright-protocol/Cargo.toml"],
      "message": "chore(release): ${nextRelease.version} [skip ci]\n\n${nextRelease.notes}"
    }],
    ["@semantic-release/github", { "successComment": false, "failComment": false, "releasedLabels": false }]
  ]
}
```

While on 0.0.x every releasing commit, breaking ones included, releases a patch, as in iced-cube. The `commit-msg` hook already in `.githooks/` checks the conventional format. Moving to 0.1.0 is a deliberate edit to `releaseRules`. Release commits are authored by `github-actions[bot]`. `probe-line.mjs tag` pushes `probe-v<version>` on the release commit when the probe line moved, which needs the job's `contents: write`.

### Publishing in dependency order

`scripts/publish.mjs` reads `cargo metadata`, keeps the crates whose `publish` is not `false`, asks the crates.io sparse index (`https://index.crates.io/<prefix>/<name>`) which of them already have the version in their own manifest, and runs:

```sh
cargo publish --locked --workspace --exclude <each crate already at its version> --exclude <each unpublished member>
```

`cargo publish --workspace` (stable since Cargo 1.90) orders the crates by their dependencies and waits for each to appear in the index before uploading the next, so the script never lists an order by hand. The seventeen published crates are the README's crate table less `xtask` and `examples/*`. From the dependencies the README and `review.md` describe, Cargo's order is:

- `icedwright-types` (nothing but optional serde) and `icedwright-probe-macros` (a proc-macro crate: `syn`, `quote`, `proc-macro2`).
- `icedwright-protocol` (types and serde), then `icedwright-probe` (types, the derive crate, and the protocol under `remote`), then `icedwright-semantics`.
- `icedwright-locator` and `icedwright-trace`, then `icedwright-check` (semantics and locator).
- `icedwright-macros`, the proc-macro crate behind `#[icedwright::test]`, `sel!` and `chord!`. It runs the real chord grammar from `icedwright-types` and the selector grammar from `icedwright-locator` at expansion time, so it comes after both; neither depends back (`review.md`, round two). The declarative `sel!` and `chord!` wrappers in `icedwright` and `icedwright-remote` pass `$crate` in, so the emitted paths resolve from either.
- `icedwright`, which re-exports the macros.
- `icedwright-audit`, `icedwright-explore` and `icedwright-remote` (protocol and check, never the harness).
- `icedwright-insight` (the harness, locator and trace), which studio and the CLI share.
- The binaries: `icedwright-mcp`, `icedwright-studio` (which also needs iced-cube on crates.io) and `icedwright-cli` (installed as `cargo icedwright`).

Cargo recomputes this on every run, so a new dependency between crates needs no change here.

Excluding crates already at their version makes the script safe to run twice. That gives the resume path: if a release tags `v0.0.7` and dies after four crates (network, a crates.io outage, the 30-minute token running out), `release.yml` is started by hand with `resume_tag: v0.0.7`. That mode checks out the tag, gets a fresh token, runs `node scripts/publish.mjs` to upload whatever is missing, runs `node scripts/probe-line.mjs tag` if the probe line moved and its tag is missing, and creates the GitHub release through the API if semantic-release never got that far. It does not run semantic-release.

The index lookup is a network call in a script, so `publish.mjs` takes the fetch function and the command runner as parameters, and its tests pass fakes.

### Trusted publishing setup

crates.io can only trust a workflow for a crate that already exists. So each crate's first version is published once by hand by the owner, in the order above, and then given a trusted publisher of repository `sam-ruff/icedwright`, workflow `release.yml`, environment `crates-io`. That happens in each crate's own milestone, not all at once, so no placeholder crates are published. `publish.mjs` checks the index first and stops before uploading anything if a publishable crate does not exist on crates.io at all, with a message naming the crate and the two manual steps. Where the owner keeps the token for those hand publishes is in `PRIVATE.md`, and nothing about it goes in the repository.

## What Windows support means

icedwright is a test library, so the platform that matters is the one a test runs on, not the one the app ships to. The headless harness (semantic tree, locators, virtual time, actions, assertions, snapshots, traces, audits, exploration) runs the app's `UserInterface` with tiny-skia and bundled fonts. None of that touches a window system, so it should behave the same on Windows, and visual snapshots taken on Linux should match on Windows pixel for pixel. The Windows job is the proof of that, and of the things that do differ: path separators in trace and snapshot paths, and line endings in YAML snapshots.

There is a second reason the job earns its place. `icedwright-probe` is linked into apps, and those apps ship on Windows. With no features the probe is pass-through and depends on `iced_core`, `icedwright-types` and the derive crate (`review.md`, round two); it must compile that way and with `semantics` and `control`, or icedwright breaks a user's Windows build. The Windows job checks each feature except `remote`, for the reason given under `windows.yml`.

What Windows does not get yet: the remote endpoint and the display tests. Driving a real binary, headed mode and the MCP server against a live window need the Unix-socket transport and an interactive desktop session, which a runner service on a fresh Windows VM does not have. Those are Linux-only for now, and the Status page says so. macOS has no runner in the pool and is untested; the Status page says that too.

## Edge cases and failure modes

| What happens | What the user or owner sees |
|---|---|
| A pull request from a fork | Every job skipped by the guard. A maintainer who wants it tested pushes the branch to the repository. |
| No self-hosted runner free | The job waits in the queue. Nothing reroutes. |
| A workflow edit adds `runs-on: ubuntu-latest` | `check-workflows.mjs` fails the lint job naming the file and job. |
| `main` moves on during CI | `release.yml` prints that the tested commit is not `HEAD` and stops; the later CI run releases. |
| The token expires or the network fails mid-publish | Tag and release commit exist, some crates are missing. Resume with `resume_tag`. |
| A crate was made publishable before its hand first publish | `publish.mjs` stops before any upload, naming the crate. |
| A dependency starts pulling a second probe | The `deps` job prints both versions and the crates that require them. |
| A probe-line crate changes without a scoped commit, or breaks its API with a non-breaking commit | `probe-line-check` fails the `deps` job, naming the crate and the bump it needs. |
| A breaking probe-line bump before iced-cube follows | `cargo deny` and the `deps` job fail on two probes in the studio's graph; the change waits for the iced-cube release. |
| Docs build passes but deploy fails | The release has already gone out; `pages` can be rerun on its own because it only needs the uploaded artefact. |
| apt cannot install weston or Xvfb | The display job fails at its first step with the error above. Nothing moves to another runner. |
| weston fails to start | `with-display.sh` prints weston's log and exits 1 within 30 seconds; the job fails rather than hangs. |
| The determinism run wrote too few traces | `cargo xtask determinism` fails before comparing, naming the expected and actual counts. |
| Determinism traces differ | `cargo xtask determinism` prints the test and the first differing step; both trace sets are uploaded. |

## Tests

Unit tests, all run in the lint job with `node --test`:

- `set-version.test.mjs`: a fixture root manifest and lock with three lockstep members, the four probe-line crates at 0.1.3 with the `=0.1.3` pin on the derive crate, and an unrelated crate named `icedwright-like`; after setting `0.0.9`, every lockstep member and every lockstep `=` pin reads `0.0.9`, the probe line (pin and carets included) and the unrelated crate are untouched, and a manifest with no `[workspace.package] version` throws.
- `probe-line.test.mjs`, with a fake git log and a fake file system: no scoped commits leaves every file untouched and `tag` does nothing; a `fix(protocol):` gives 0.1.3 to 0.1.4 in all four manifests, the pin, the lockstep carets and the lock; a `feat(types)!:` or a `BREAKING CHANGE:` footer on a `probe`-scoped commit gives 0.2.0; an unscoped `feat:` touching only lockstep crates gives no probe bump; `tag` with a moved line creates `probe-v0.1.4` once and is a no-op when the tag exists.
- `publish.test.mjs`, with a fake fetch and a fake command runner: nothing published gives one `cargo publish --workspace` with only the unpublished members excluded; four already at their version adds them to `--exclude`; the probe at a version already on the index is excluded while the lockstep crates are not; all published runs nothing and exits 0; a crate absent from the index stops with its name before the runner is called; an index error stops without running cargo.
- `check-workflows.test.mjs`: fixtures with a hosted `runs-on`, a `runs-on` expression, a tag-pinned action, a missing guard on a pull-request job, a `pull_request_target` trigger and a reusable workflow that hides a hosted runner each fail with a message naming the job; the repository's real workflows pass.
- `check-ignores.test.mjs`: an `#[ignore]` with no reason and one with `reason = "slow"` fail; `#[ignore = "display: opens a window"]` passes.
- `check-workspace.test.mjs`: a lockstep crate with its own `version`, a probe-line crate without one, `icedwright-types` at 0.1.3 with the probe at 0.1.2, a lockstep requirement of `0.1.2` while the line is at 0.1.3, a sibling taken by path only, and a missing `[patch.crates-io]` entry each fail.
- `releaserc.test.mjs`: parses `.releaserc.json`, checks every plugin it names is in `package.json`'s devDependencies, and checks the `git` plugin's assets are exactly the files `set-version.mjs` writes plus `CHANGELOG.md`.

Unit tests in `xtask` for the steps this file calls: `probe-deps` passes on a featureless tree of exactly `iced_core`, `icedwright-types` and `icedwright-probe-macros`, and fails on a fourth direct dependency and on a tree with tokio under `semantics`; `probe-line-check`, against a fake semver verdict, commit list and changed paths, passes a breaking verdict with a `feat(types)!:` commit, fails it with only `feat(types):`, fails a change under `crates/icedwright-protocol/` with no scoped releasing commit, ignores changes under a probe-line crate's `tests/` and `benches/`, accepts a `src/` change with no releasing commit when the commit carries a `Probe-Line: defer` trailer (for a rustdoc-only fix that can wait for the next release), and skips a crate with no published baseline; `probe-symbols` fails on a fixture symbol list containing `icedwright_probe::remote::Endpoint`; `check-generated-tests` fails when a matrix name or the recorded test differs.

End-to-end checks, which are CI itself: the `package` job proves every crate packages and builds from its own tarball; the `determinism` job proves the suite is stable under scheduling and load; the `display` job runs the real-window tests on both display servers. The release path is exercised by the dry run at the start of every `release.yml` run, which fails before any tag if the config or plugins are broken. A semantic-release dry run on a pull request is not used: it verifies push access, which a pull request's token lacks.

## Docs

This part produces the "Running in CI" guide (running icedwright tests on the user's own CI: headless by default, the tiny-skia variables, `with-display.sh` for display tests, the determinism check as a recipe, uploading `target/icedwright/`) with Linux and Windows tabs, the release and hooks sections of "Contributing", and the platform table on "Status".

## Interfaces

- `testing.md`: `cargo xtask determinism` (with `ICEDWRIGHT_TRACE=always` and the trace-count check), `cargo xtask burn`, `cargo xtask lint-waits`, the probe dependency rule, the fixed-seed policy, the `leaky` workspace and the nextest profiles are defined there; this file runs each in the job named above. Display tests carry `#[ignore = "display: <reason>"]`; the separate runner label is replaced by the apt install.
- `harness.md` and `remote.md`: real-time waits in display tests are condition-based and default to 30 seconds; the watchdog fails only a step that made no progress.
- `remote.md`: the transport is a trait, Unix socket first, behind `cfg(unix)`; Windows named pipes come in a later milestone. `remote-demo` is excluded on Windows.
- `beyond.md` and `testing.md`: the matrix-name check and the recorder-output check run through `cargo xtask check-generated-tests`.
- `effects.md`: the Miri tests are named so the scheduled job can select them.
- `harness.md` and `upstream.md`: nothing in the workspace depends on an iced API that crates.io iced 0.14 lacks, so every `--all-features` build here compiles against unmodified iced. No job patches iced or builds against an unreleased branch.
- `semantics.md`: iced-cube depends on `icedwright-probe = "0.1"`; the workspace patches it to the path crate.
- `tooling.md` and `snapshots.md`: all output under `target/icedwright/`, overridable with `ICEDWRIGHT_OUT_DIR`.
- `docs-site.md`: the `site` job's steps and the `site-build/` artefact the `pages` job deploys.
- `roadmap.md`: each crate stays `publish = false` until its milestone, which also does its hand first publish; `display` gates releases only after the owner confirms the apt assumption.
- README "Crates": seventeen published crates, with `icedwright-types`, `icedwright-probe-macros`, `icedwright-probe` and `icedwright-protocol` on the probe line; `xtask` and `examples/*` set `publish = false`.
- `testing.md`: compile-fail cases live in each crate's `tests/compile_fail/*.rs` with `.stderr`, run by one `compile_fail` target per crate; this file runs them all in the `compile_fail` job, and `docs-site.md` includes them from there. testing.md's `icedwright-ui-tests` package and its separate `compile` check give way to that layout.
- `testing.md`: `lint-must-use` and `lint-seeds` are defined there and run in `lint`; the determinism output is `target/icedwright/determinism/`.
- `effects.md`: task names are the probe's `task_name!`; there is no derive, so `icedwright-probe-macros` holds `TestId` and `Messages` only.
- Every commit that changes a probe-line crate uses that crate's scope (`types`, `probe-macros`, `probe`, `protocol`), which the `commit-msg` hook accepts and `probe-line-check` enforces.

## Open questions

- Should Windows gate releases? It would stop a Windows-only break from shipping, at the cost of every release waiting for a Windows VM. Recommended: not before 1.0, matching iced-cube; revisit when the named-pipe transport lands.
- Prebuilt binaries for `icedwright-mcp`, `icedwright-studio` and `icedwright-cli`. iced-cube's `demo.yml` shows how to attach Linux and cross-built Windows binaries to a release. Recommended: `cargo install` only until the studio is stable, since anyone running icedwright already has cargo.
- Cross-platform trace comparison. The Windows job could write traces and compare them with Linux's from the same commit, proving that snapshots and frame hashes match across platforms instead of assuming it. Recommended: yes once snapshots land, as a step in `windows.yml` that downloads the Linux trace set from that commit's CI run.
- The display servers in the runner image. Recommended: ask the owner to add weston and Xvfb to the Linux image, which removes the install step and the assumption.
