# Review round 2: testing, docs, CI, roadmap and the owner's rules

Same lens as round one. I re-read every plan file, the rulings in `review.md` (including "Idiomatic Rust and compile-time checking"), `AGENTS.md` and `.githooks/pre-commit`. A grep for U+2013 and U+2014 over `docs/plan/*.md` and `AGENTS.md` finds none. The only outline-desktop mentions left are in `_brief.md` line 10 and `review.md` line 65, and both say no plan file may target it. No plan file depends on it.

## Round-one findings

| Round one | Status | Evidence |
|---|---|---|
| Blocker: determinism compares empty directories | fixed | `testing.md` "Determinism checks" sets `ICEDWRIGHT_TRACE=always` and fails when either run has fewer traces than `cargo nextest list` reports. The `xtask` unit tests cover the no-traces case. The output paths still disagree (minor below). |
| Example apps lack what tests need | fixed | The `testing.md` catalogue is now the single list. `todo` is plain or annotated through a constructor flag and has an Add button, Sort `pick_list`, `todos.load`, `todos.save` and the toast. `notes` has `Desktop`, Save, Copy link, the drag area and the About window. `windows` has a dark-mode switch. The mapping table sends iced-cube parts to `cube`. |
| Docs page names do not match the nav | fixed | The `docs-site.md` nav has a "Named by" column, and every Docs section names a page that is in it. I checked all thirteen files. |
| Generated pages have no generator | fixed | The `docs-site.md` `gen-docs` table has one generator per page, plus `GeneratedOutOfDate`. Selector examples now come from `todo/tests/selectors.rs`. |
| Docs check misses new modules | fixed | `docs-site.md` "The docs check" walks every published crate's public modules, and each one must be mapped or excluded with a reason. |
| Upstream ids exist nowhere | partly fixed | `upstream.md` now has an Id column and ids in its headings. `roadmap.md` still names changes by heading and says upstream.md "does not yet give its changes stable ids" (major below). |
| Multi-click contradiction | fixed | `upstream.md` no longer has the batch exception. `actions.md` line 322 refuses multi-click on real-clock widgets. The sample `upstream.toml` text matches. |
| Watchdog trips on slow steps | fixed | `harness.md` line 509 makes it a progress-based hang detector (120 s with no progress, reset on each turn), with unit tests for steady progress. |
| Random proptest seeds | fixed | `testing.md` "Fixed seeds" seeds every proptest from its test name and adds `lint-seeds`, and `.cargo/config.toml` fixes the policy. But `lint-seeds` is not in any CI job (major below). |
| Tests no CI job runs | mostly fixed | `leaky`, `matrix-names` and `recorded-output` run in `test`. The probe checks have their own `deps` job, and Miri and pending upstream run in `scheduled.yml`. `lint-must-use` and `lint-seeds` are still missing (major below). |
| Windows cannot build `remote` | fixed | `windows.yml` runs `--exclude-features remote` and `--exclude examples-remote-demo`, says why in the step name, and installs tools through `install-tools.ps1`. |
| iced-cube coupled to every release | fixed | The probe line is versioned separately at 0.1, there is a `[patch.crates-io]`, and `deps` checks that there is one copy. But a new gap opens in how the probe line is released (major below). |
| First milestone docs need traces | fixed | The `roadmap.md` Core milestone ends "Your first test" at the failure message, and Traces and studio adds the trace steps. Another dependency remains (major below). |
| outline-desktop production changes | fixed | The milestone no longer targets outline-desktop. Adoption is a generic guide that says the production changes are the app owner's decision. |
| Display tests use a 5 s default | fixed | `remote.md` line 197 sets 30 s per call and 30 s for launch, and `testing.md` "Display tests" never lowers it. |

## Major

### roadmap.md ignores the upstream ids and misses two changes

- File: `roadmap.md`, opening paragraph, every "Upstream:" line, and Interfaces.
- Evidence: line 5 says "upstream.md does not yet give its changes stable ids, so this file names each change by its heading". That is no longer true, and it breaks the ruling that "roadmap.md uses only those ids". No milestone, including Upstream catch-up, mentions `widget-id-as-str` or `operation-transform`. `cube-click-clock` appears only as "a review.md ruling that upstream.md is adding".
- Fix: replace each heading reference with its id (`clock`, `track-caller`, `overlay-operate`, `role-reports`, `window-simulate`, `button-focus`, `accesskit`, `cube-feature`, `cube-click-clock`, `cube-keys`, `cube-timeline`). Add `widget-id-as-str` and `operation-transform` to Upstream catch-up, along with the workarounds they remove (parsing `Id`'s `Debug` form, and the scale bound on nudges inside scaled `float`s). Delete line 5 and the matching Interfaces sentence.

### Milestones do not list every nav page their features need

- File: `roadmap.md`, Docs pages lines, against the `docs-site.md` nav.
- Evidence:
  - Core ships the compile-time tier (`icedwright-ui-tests`, the compile-time test rows) but not the guide "What the compiler checks" or the generated reference "Compile errors".
  - "Your first test" ends with links to "What the compiler checks" and "Adopting icedwright in an existing app" (`docs-site.md` line 444), and the Introduction links the adoption guide (line 431). Neither is in Core, so `zensical build --strict` fails on missing pages in Core.
  - `roadmap.md` folds adoption into "Coming from iced_test" "unless docs-site.md adds a separate page", but docs-site.md has added that page.
  - No milestone lists "Multiple windows" (its feature lands in Tasks, fakes and iced-cube), "Sizes, scale factors and themes" (the matrix lands in Snapshots), "Troubleshooting" (clock leaks are in Core), "Command line" (the CLI first ships in Snapshots), or the Examples pages.
- Fix: Core gets "What the compiler checks", "Compile errors", "Adopting icedwright in an existing app", "Troubleshooting" (the clock-leak rows) and the Examples pages for its apps. Tasks, fakes and iced-cube gets "Multiple windows". Snapshots and the matrix gets "Sizes, scale factors and themes" and "Command line". Remove the "unless docs-site.md adds" clause.

### Core's end-to-end list uses features from later milestones

- File: `roadmap.md`, Core, "End-to-end tests" and "Exit criterion".
- Evidence: Core has no task holds, which arrive in the second milestone. Yet it lists the `notes` debounce test, which `testing.md` line 216 writes as "hold `api.save`, advance 499 ms". It lists the `motion` spinner test, "visible while its task is held" (line 240). It lists `todo`, whose twelfth-item test asserts "the trace shows the scroll step" (line 208), although traces arrive in the fourth milestone. As written, Core's exit criterion cannot pass.
- Fix: either write those Core tests without holds or traces (assert the request count through the fake, the spinner while the fake has not answered, the scroll through `to_be_in_viewport`), or move them to the milestones that ship holds and traces. Name in each milestone which tests from `testing.md` it runs.

### The compile-time tier has three homes and two jobs

- File: `testing.md` "Compile-time guarantees" and "CI checks"; `ci-release.md` "The compile-fail job"; `docs-site.md` "What the compiler checks".
- Evidence: `testing.md` puts every case in `icedwright-ui-tests` under `tests/compile-fail/<area>/`, runs it with `cargo test -p icedwright-ui-tests`, and places the check in the `test` job. `ci-release.md` and `docs-site.md` put the cases in `examples/compile-fail/ui/` plus each macro crate's `tests/ui/`, run only targets named `compile_fail` in a separate `compile-fail` job, and exclude `binary(compile_fail)` from nextest. The `ci-release.md` list of user-facing areas leaves out roles, messages, named-task registration, component tests and remote, which are all rows in `testing.md`'s table. `gen-docs compile-fail` reads only `examples/compile-fail/ui/`, yet the "Compile errors" page claims to list every case. So whether a given guarantee is ever compiled in CI depends on which file the implementer reads.
- Fix: pick one layout. The simplest is `examples/compile-fail/ui/` for user-facing cases and `crates/*/tests/ui/` for macro internals, every target named `compile_fail`, all run in the `compile-fail` job. Drop `icedwright-ui-tests`, or make it the single package and point docs-site and ci-release at it. Make `gen-docs compile-fail` read every location, and add a `docs-check` problem when a row in `testing.md`'s table has no case file. Add the chosen package to the README crate table.

### `lint-must-use` and `lint-seeds` run in no job

- File: `ci-release.md`, the `lint` row; `testing.md`, "CI checks".
- Evidence: `testing.md` assigns both to `lint`, but the `ci-release.md` `lint` row lists `lint-waits` only. `lint-must-use` is the only check that enforces `#[must_use]` on types (clippy covers functions), and `lint-seeds` is the only check that every proptest is seeded. Without them, two of the rulings are not enforced.
- Fix: add `cargo xtask lint-must-use` and `cargo xtask lint-seeds` to the `lint` row, and list them in the `ci-release.md` Interfaces.

### The pinned toolchain, the MSRV job and `cargo add` pull in different directions

- File: `ci-release.md`, "The compile-fail job and the pinned toolchain" and the `msrv` row.
- Evidence: the workspace is edition 2024, so Cargo's default resolver is version 3, which is MSRV-aware. With `rust-version = "1.88"`, `cargo add` then picks the newest version compatible with 1.88, not the latest release. That conflicts with the owner's rule that `cargo add` brings the latest versions. If the resolver is told to ignore `rust-version`, the latest crates soon need a newer rustc than 1.88, and `cargo +1.88 check --locked --workspace --all-features` fails. That check also covers tool-only members (studio, the trybuild packages, xtask) that users never build at 1.88. Pinning 1.98.1 itself fits the clippy rules, because clippy is fixed with the compiler and lints stay stable between bumps. But once a dependency needs a rustc newer than 1.98.1, CI fails until the pin moves, and the scheduled newest-stable run warns before that happens.
- Fix: say which wins. Recommended: set `incompatible-rust-versions = "allow"` in `.cargo/config.toml` so `cargo add` takes the latest release, and limit the `msrv` job to the crates users link (`icedwright-probe`, `icedwright-probe-macros`, `icedwright-protocol`, `icedwright-semantics`, `icedwright-locator`, `icedwright-check`, `icedwright`, `icedwright-macros`), checked with `cargo +1.88 check -p ...` against a lockfile resolved for that run with `--config resolver.incompatible-rust-versions="fallback"`. Raise `rust-version` when a direct dependency's MSRV passes it, and state how the pin is bumped when a dependency needs a newer compiler.

### Probe-line changes can ship without a version bump

- File: `ci-release.md`, "Versions in lockstep" line 333.
- Evidence: probe-line versions are bumped by hand, and `publish.mjs` publishes a probe-line crate only when its manifest version is missing from crates.io. Suppose a change adds a probe API that the lockstep crates use, and the probe version is not bumped. Then the probe is skipped, and `icedwright` publishes depending on `icedwright-probe = "0.1"`. `cargo publish --workspace` verifies against its local temporary registry, so the build passes, but users resolve the crates.io probe without the new API and get compile errors. The `package` job has the same blind spot.
- Fix: add a `deps` check that packages each probe-line crate and compares it with the published tarball of its current version (`cargo package --list` plus a content hash against the crates.io download). It fails when the contents differ and the version is unchanged. Unit-test the decision function with fakes, as `publish.test.mjs` does.

### AGENTS.md is behind the plan

- File: `AGENTS.md`, "What this is", "Commands", "Conventions", "Tests".
- Evidence:
  - It still says the probe "depends on `iced_core` and `futures` only". The README says `iced_core` alone with no features, and the probe also takes `icedwright-probe-macros` and, under `semantics`, `icedwright-protocol`.
  - Commands lists plain `cargo test --workspace` and unpinned `uvx zensical`. It omits `cargo nextest`, `cargo xtask docs-check`, `gen-docs`, `determinism`, `lint-waits`, `lint-seeds`, `lint-must-use`, `scripts/with-display.sh`, `node --test scripts/*.test.mjs` and the trybuild rebless (`TRYBUILD=overwrite`, only on a toolchain bump).
  - It says nothing about the pinned toolchain or never using `+stable` in the repo.
  - It does not mention the sanctioned `#[expect(clippy::disallowed_methods)]` exception with `xtask/allowed-waits.txt`, the `#[ignore = "display: ..."]` convention, fixed seeds, or the trybuild case required for each compile-time guarantee. An agent following AGENTS.md alone would break the compile-fail job or the lint job.
  - "the pre-commit hook rejects em dashes" is true, but en dashes pass the hook.
- Fix: update those sections from `testing.md` "CI checks" and the `ci-release.md` toolchain section. Add a line that compile-fail `.stderr` files change only in a toolchain bump or alongside the guarantee they test. Extend the hook to U+2013 and to `.yml`, `.mjs` and `.py`, and run `uvx ruff check` from it when a `.py` file is staged (the owner's ruff rule).

## Minor

- Determinism output paths: `testing.md` line 266 writes to `target/icedwright/determinism/a` and `b`. The `ci-release.md` job text and its upload step use `target/determinism`, so a failure would upload nothing. Use one path.
- `testing.md`, "remote" row: "a protocol version mismatch between `icedwright-protocol` constants used on both sides" cannot be a compile-time error. Both sides compile against one crate, and the cross-process mismatch is checked in the handshake at run time. Keep the run-time handshake test and drop the compile-fail case, or describe it precisely (for example, a typed response read against another protocol version's request type).
- The README crate table says `icedwright-remote` "holds the wire protocol", which is now `icedwright-protocol`. The README puts `#[derive(Messages)]` in `icedwright-probe-macros`, while `testing.md` and `roadmap.md` put it in `icedwright-macros`.
- The `notes` example uses a reqwest implementation. Say `rustls`, since reqwest's default `native-tls` links OpenSSL and breaks the owner's static-build rule.
- The watchdog unit test durations differ: 600 s in `testing.md` line 106 and 60 s in `harness.md` line 652. Pick one.
- The display job is still in the matrix of non-gating jobs until the owner confirms apt installs. That is the right interim. The recommendation to add `weston` and `xvfb` to the runner image stands.

## Prose

No em or en dashes. The remaining tells:

- "Determinism is not negotiable." (`AGENTS.md` line 52): the staged one-line claim is still there.
- "would become a fourth source, not a rewrite" (`README.md` line 58): the clipped "not X" tail is still there.
- "it simply never matches" (`locators.md` line 396): drop "simply".
- Bold-label paragraphs survive in `actions.md` (line 322, "**Double and triple clicks.**") and one other place. Plain sentences read better.

Verdict: changes needed
