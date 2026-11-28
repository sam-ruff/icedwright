# Review round 1: testing, docs, CI, roadmap and the owner's rules

Reviewer lens: testing strategy, the docs site, CI and releases, the roadmap, and whether the plan and `AGENTS.md` carry the owner's rules. Every plan file, `_brief.md`, `README.md` and `AGENTS.md` were read, along with the hooks in `.githooks/`, outline-desktop's `tests/ui.rs`, and the runner template in the infrastructure repo (`ansible/roles/runner_template/defaults/main.yml`, `ansible/roles/github_runner/tasks/main.yml`). A grep for U+2013 and U+2014 over `docs/plan/*.md` and `AGENTS.md` found none.

Findings are grouped by severity. Each gives the file and section, the evidence and the fix.

## Blocker

### The determinism check compares empty directories

- File: `testing.md`, "Determinism checks"; `ci-release.md`, "The determinism job".
- Evidence: `cargo xtask determinism` sets only `ICEDWRIGHT_TRACE_DIR`. `tooling.md` line 208 makes `on-failure` the default for `ICEDWRIGHT_TRACE`, and "a passing test deletes any stale trace at its own path". A green suite therefore writes no traces in either run, and the byte comparison passes whatever the tests did. The plan's central determinism guarantee, and the Outline port exit criterion that rests on it, would be checked against nothing.
- Fix: the xtask sets `ICEDWRIGHT_TRACE=always` for both runs and fails if either directory holds fewer trace files than the number of end-to-end tests `cargo nextest list` reports. Add a unit test for the xtask that a run with no traces fails.

## Major

### Example apps do not contain what the tests aimed at them need

- File: `testing.md`, "Example apps" and the name-mapping table, against the Tests sections of `actions.md`, `assertions.md`, `effects.md`, `tooling.md`, `semantics.md` and `docs-site.md`.
- Evidence:
  - `todo` is "iced widgets with every control annotated through `icedwright-probe`" in `testing.md`. `semantics.md` lists it as "`todo` (plain iced)", `docs-site.md` picks it for the first guide "because it has plain iced widgets and no annotations", and `locators.md` expects "a plain iced button looked up by role fails" on it. These cannot all hold.
  - `assertions.md` needs `todo` to have a task named `todos.save` and a "Saved" toast that leaves after 3 s. `testing.md`'s `todo` has a store behind a trait, no named task and no toast.
  - `tooling.md` needs the trace-viewer app to have "a button that starts an async load, and a menu overlay", and the inspector test expects an Add button on `todo`. `testing.md`'s `todo` adds with Enter and has neither.
  - `actions.md`'s `forms` needs an iced-cube select, `scrolling` an iced-cube virtual list of 500 rows, and `clicks` an iced-cube `selectable_text` with the `icedwright` feature. All three map to `widget-zoo`, which `testing.md` describes as built-in iced widgets only.
  - `effects.md` requires `notes` to have a `Desktop` trait, a save button, "Copy link", a picker named `desktop.pick_image` and a custom window drag area. `testing.md`'s `notes` lists none of them. The landing page's `notes/tests/autosave.rs:landing` also finds a Save button that `testing.md` never gives `notes`.
  - `assertions.md`'s `multiwindow` needs a dark-mode switch; `windows` has none.
- Fix: make `testing.md`'s catalogue the single list of contents and reconcile each item above into it. Decide whether `todo` is plain or annotated (plain suits the first guide and the inference tests; the annotated cases fit `notes`). Either add a page with iced-cube controls to `widget-zoo`, or move the iced-cube parts of `forms`, `scrolling` and `clicks` to `cube` and update the mapping table. Each plan file's end-to-end list should then name only contents the catalogue has.

### Doc page names in the plan files do not match the nav

- File: `docs-site.md`, "Navigation", against every other file's Docs section.
- Evidence: `docs-check` fails on a page missing from `nav`, yet the parts ask for pages the nav does not have: "Locating widgets" and "Migrating from iced_test" (`locators.md`; the nav has "Finding widgets" and "Coming from iced_test"), "Concepts: The semantic tree" and "Concepts, The harness" (no Concepts group), "Troubleshooting" pages (`harness.md`, `effects.md`, `locators.md`), "Actions", "Actionability", "Keyboard, text and IME", "Clicks and the real clock" (`actions.md`), "Controlling tasks", "Faking system services", "Mocks, fakes and named tasks" (`effects.md`), "Semantic snapshots", "Visual snapshots", "Fonts and determinism" (`snapshots.md`), "Reading a failure", "Custom matchers" (`assertions.md`), "Traces", "Studio", "Picking locators", "Headed mode" (`tooling.md`), "Testing a running app", "Security of the remote endpoint" (`remote.md`), "Testing iced-cube apps" (`semantics.md`), and "Sizes, scale factors and themes" and "Multiple windows" (`harness.md`, also named in `roadmap.md`). `beyond.md` says "Your first test uses `#[icedwright::test]` from its first example", and `docs-site.md` says the first guide uses a plain `#[test]` and leaves the macro to the reference.
- Fix: make the nav table complete and authoritative, then rename every Docs entry in the parts to a nav title. A Troubleshooting page and a security page belong in the nav if the parts keep them. Settle the first-guide test form in one place.

### Generated reference pages have no generator or check

- File: `semantics.md` Docs ("Roles, generated from `Role::ALL`", "What iced widgets report ... cannot drift"), `actions.md` ("Key names ... generated from the parser's table"), `snapshots.md` ("Snapshot YAML ... generated from the serialiser's tables"), `beyond.md` (one page per audit rule "generated from the `Rule` data"), `assertions.md` ("Matchers: every matcher, generated from rustdoc"), `locators.md` ("every example on the page is parsed in CI").
- Evidence: `docs-site.md` has one generator, `cargo xtask status`, and rejects rustdoc-generated reference pages in its open questions. Nothing generates these pages or fails when they go stale. The selector examples are strings in Markdown, which `docs-check` never parses.
- Fix: add a `cargo xtask gen-docs` with one generator per table, writing between markers as `status` does, and a `docs-check` problem (`GeneratedOutOfDate { page }`) when a committed page differs from what the generator would write. Put selector examples in `examples/` as a test that parses each one, and include them by snippet. Drop "generated from rustdoc" from `assertions.md`.

### "Docs ship with the feature" has a hole

- File: `docs-site.md`, "The docs check" and "Writing docs as features land".
- Evidence: the mention check covers only modules listed in `site/coverage.toml`. A new public module that nobody adds to that file is never checked, and guide changes are left to reviewers. So the rule is enforced only for code that someone remembered to register.
- Fix: `docs-check` walks every published crate's public modules and fails on any that is neither listed in `coverage.toml` nor exempt with a reason. Add a test for it beside the other `xtask` tests.

### Upstream ids exist nowhere

- File: `roadmap.md`, "Interfaces"; `upstream.md`; `docs-site.md`, "The Status page and upstream changes".
- Evidence: `roadmap.md` "assumes `cube-feature`, `clock`, `track-caller`, `overlay-operate`, `role-reports`, `window-simulate`, `cube-keys`, `cube-timeline`, `button-focus` and `accesskit`". `upstream.md` uses headings and an Order column and gives no change an id, while `docs-check` is specified to fail "if an `id` in `upstream.md` has no entry in `upstream.toml`". The check has nothing to read, and the roadmap's references point at headings only.
- Fix: add an `id` column to `upstream.md`'s table with exactly those ten ids, and put the id after each heading, for example "Replaceable clock (id `clock`)". Have each milestone's Upstream line in `roadmap.md` cite ids, not prose.

### The multi-click rule contradicts itself and is timing-dependent in one version

- File: `upstream.md`, "Replaceable clock" and Open questions; `roadmap.md`, "Pictures and windows"; `docs-site.md`, the `upstream.toml` example.
- Evidence: `actions.md` line 217 refuses double and triple clicks on widgets that call `Click::new`, because "no batch can rule out a stall longer than 300 ms". `upstream.md` keeps the batch, admits the result "depends on the machine in principle", and recommends keeping it. `roadmap.md` follows `upstream.md` ("the multi-click batch follow[s] the interim behaviour"). The owner's rule forbids any test whose outcome depends on a race, and the determinism job's burner makes a 300 ms stall more likely, not less. The sample `before` text in `docs-site.md` ("Double clicks ... neutralised; combo_box timing is refused") also contradicts `upstream.md`, which says `combo_box` needs nothing.
- Fix: adopt `actions.md`'s refusal everywhere. Rewrite the `upstream.md` paragraph and open question to match, drop "one exception" from its opening, fix the roadmap line, and correct the sample `upstream.toml` text.

### The real-time watchdog can fire on a slow but healthy step

- File: `harness.md`, "The real-time watchdog"; `testing.md`, "Determinism checks".
- Evidence: every blocking call is bounded at 15 s of real time measured from the start of the call. A long `advance` over an animation, a matrix of renders at scale 2.0, or 64 exploration cases inside one call does real work proportional to virtual time. The determinism run b deliberately runs twice as many test threads as cores with every core burned. A step that takes 6 s alone can pass 15 s there, so the same test passes in run a and aborts in run b: flaky by construction.
- Fix: measure the livelock watchdog from the last completed turn, not from the start of the call (a turn that completes is progress; `NeverIdle` already bounds turns deterministically). Keep the "inside app code since" abort for single calls that never return. Add a unit test with `MockRealClock` where a call makes steady progress for 60 s of fake real time and does not trip.

### Property tests use random seeds on every run

- File: `testing.md` and `locators.md` (selector round trip, parser never panics), `snapshots.md` (template matcher property).
- Evidence: proptest picks a fresh seed per run unless configured. A property that fails on one seed in a thousand fails on one CI run in a thousand, which is the definition of a flaky test. Exploration is already fixed-seed in CI (`beyond.md` line 342); the unit-level properties are not.
- Fix: gating proptests run with a fixed seed (`PROPTEST_RNG_SEED` set in `.cargo/config.toml` or `ProptestConfig` with a fixed RNG) and checked-in regressions; fresh seeds move to the scheduled job with the fuzz target, which already exists for that purpose.

### Several tests the plan relies on are run by no CI job

- File: `ci-release.md`, "ci.yml" job table, against `testing.md`, `harness.md`, `effects.md`, `remote.md`, `beyond.md`.
- Evidence:
  - `examples/leaky` is its own Cargo workspace, so `cargo nextest run --workspace` never builds it. Its clock-leak, `NonTokioTimeBackend` and watchdog tests, which the Outline port lists as end-to-end tests, are never run.
  - `cargo xtask lint-waits` (`testing.md` line 201) is not in the lint job.
  - The `cargo tree -p icedwright-probe` dependency check (`testing.md` line 21) is "an xtask step" that no job calls.
  - `effects.md` runs `Named`'s pin projection under Miri; Miri needs nightly, and no job installs it.
  - `remote.md` line 335 checks a release build's symbol table for `icedwright_probe::remote`; no job does this.
  - `beyond.md` and `roadmap.md` have an xtask step running `cargo nextest list` on the matrix test, and `testing.md` an xtask step copying recorder output into `examples/recorded`; neither is in a job.
  - `upstream.md` and `roadmap.md` rely on "a scheduled CI job" that builds against pending-change branches through `[patch.crates-io]`. `scheduled.yml` in `ci-release.md` has no such step.
- Fix: add each to a named job. `leaky` gets a step in `test` (`cargo nextest run --manifest-path examples/leaky/Cargo.toml`); `lint-waits`, the probe tree check and the symbol check go in `lint` or `package`; Miri goes in `scheduled.yml` beside the fuzz target with the nightly install; the upstream-branches build is a `scheduled.yml` step. List them in `ci-release.md`'s Interfaces so the two files cannot drift.

### The Windows job cannot build the remote feature

- File: `ci-release.md`, "windows.yml" and "What Windows support means"; `remote.md`.
- Evidence: `windows.yml` runs `cargo test --locked --workspace --all-features` and `cargo hack check -p icedwright-probe --each-feature`. The `remote` feature opens a Unix socket under `$XDG_RUNTIME_DIR` through `rustix` (`remote.md` lines 3, 69, 332), and `remote-demo` gates `load` on a Unix socket. `ci-release.md` says `remote.md` "names the Windows transport"; it does not. The Windows job would fail to compile from the first run, and `cargo hack` is never installed on Windows because `install-tools.sh` is a bash script.
- Fix: decide in `remote.md` whether the endpoint is Unix-only. If so, gate `remote` on `cfg(unix)` with a `compile_error!` or empty module on Windows, exclude `remote-demo` and `icedwright-remote`'s socket transport there, and state it on the Status page. If not, name the transport (a named pipe) and its crate. Add a PowerShell tool installer or a `cargo binstall` step to `windows.yml`.

### iced-cube versions are coupled to every icedwright release

- File: `ci-release.md`, "Versions in lockstep" and "Publishing in dependency order"; `semantics.md` line 488; `upstream.md`, "The `icedwright` feature".
- Evidence: iced-cube's `icedwright` feature depends on `icedwright-probe` and `icedwright-locator` from crates.io. On 0.0.x a caret requirement is exact, and every `feat` commit cuts a patch release. After icedwright 0.0.6 ships, the `cube` example and the studio's tests in this workspace get the workspace's probe 0.0.6 plus iced-cube's probe 0.0.5. Annotations travel through `Operation::custom` and `Any`, so the other copy's annotations are invisible with no compile error (`effects.md` line 438 notes this case). Users of iced-cube hit the same thing until iced-cube re-releases. The `cargo deny` duplicate ban covers only iced crates.
- Fix: add `[patch.crates-io]` entries for `icedwright-probe` and `icedwright-locator` in the workspace root so in-repo iced-cube uses the path crates; extend the `cargo deny` ban to a second `icedwright-probe` or `icedwright-locator`; and either keep the probe's annotation types on a separate, rarely-bumped version (outside lockstep) or have the iced-cube release depend on a range that spans 0.0.x patches once the probe's types are frozen. State which in `ci-release.md`.

### The first milestone's docs depend on the third milestone

- File: `roadmap.md`, "Outline port", Docs pages; `docs-site.md`, "First guide outline".
- Evidence: "Your first test" ships in Outline port. Its outline has "Make it fail on purpose ... the path of the trace file" and "Open the trace ... one screenshot of the studio". Trace recording and the studio arrive in "Traces and studio". `docs-site.md` also gives `icedwright-studio <path>.iwtrace`, while `roadmap.md` uses `cargo icedwright trace open`.
- Fix: the Outline port version of the guide ends at the failure message with its nearest match; the trace steps are added by Traces and studio, listed in that milestone's Docs pages. Pick one command for opening a trace.

### The outline port changes outline-desktop's production code without saying so

- File: `roadmap.md`, "Outline port"; `remote.md` line 69.
- Evidence: the owner's rule is that test work does not change production code unless asked. The port needs, at least, `probe::task` around outline-desktop's `OutlineApi` calls to hold and fail them, and `remote.md` says outline-desktop "ships the probe as a normal dependency for its annotations". The roadmap does not list these changes, does not say how the ported tests keep the app's tasks off the real network (outline-desktop's `Session` makes real HTTP calls once tasks run), and the exit criterion's "no messages fed back into `update` by hand" does not separate seeding state with `dispatch` (which `tests/ui.rs` does in nearly every test) from replaying click results.
- Fix: add an "outline-desktop changes" list to the milestone (the dependency, which annotations or iced-cube feature, the task names) and mark it as needing the owner's agreement. Prefer injecting a fake `OutlineApi` through the app's constructor, or its existing `mock` feature, over `probe::task` for keeping tests off the network. Reword the exit criterion so seeding with `dispatch` is allowed and only feeding back messages produced by a click is ruled out. Say where the "extra workspace member in CI" comes from (a checkout of a second repository, or outline-desktop's own CI running `cargo xtask determinism`).

### Display tests use a 5 s real-time default

- File: `remote.md`, `RemoteConfig::timeout` (line 126); `testing.md`, "Display tests".
- Evidence: remote waits are real-time deadlines, default 5 s per action and expect. The display job launches a binary under a software compositor on a shared runner. The owner's rule asks for timeouts that hold under any load, 15 s given as the example; 5 s is below that, so a slow runner turns a working test red.
- Fix: the display suite builds its `RemoteConfig` with at least 15 s per step and 30 s for launch-to-accepting, and `testing.md` says so. Keep 5 s as the interactive default if wanted, but not for CI.

## Minor

- `ci-release.md`, "The display job": installing weston and Xvfb with apt is stated openly, fails loudly and never moves runners, so it is not a silent platform change. The infrastructure repo shows the runner user has `NOPASSWD` sudo (`ansible/roles/github_runner/tasks/main.yml` line 23) and the pool has an apt cache, which supports it. But the job gates releases from the first day while the owner has not confirmed it. Fix: keep `display` out of the `release` job's `needs` until the owner confirms, and recommend adding `weston` and `xvfb` to `runner_template_apt_packages` in the infrastructure repo.
- `ci-release.md`, workflows: `ci.yml`'s `release` job dispatches a workflow and needs `actions: write`; `pages` needs `pages: write` and `id-token: write`; `windows.yml` needs a `workflow_call` trigger to be called from `scheduled.yml`. None is stated.
- `ci-release.md`, "Publishing in dependency order": "this machine has 1.98.1" and "resolved on 2026-11-27" go stale; the order list is right for the graph as described (probe, semantics, locator and macros, icedwright, then audit, explore and remote, then the binaries), but it should note that `icedwright-studio` also depends on iced-cube from crates.io, so a studio release can need an iced-cube release first.
- `docs-site.md`, "The docs check": only fences tagged `rust` are checked. A ```` ```rs ```` or untagged block holding Rust escapes. Fix: treat `rs` and untagged fences as Rust unless the block is plainly shell output.
- `docs-site.md`, navigation: a new user has no page that lists the three Cargo pieces together (dev-dependency on `icedwright`, the probe as a normal dependency, its `semantics` feature from dev-dependencies). Add an Installation section to the Introduction or "Your first test".
- `docs-site.md`, "Writing docs as features land": "the uv cache on the build machine holds seven releases" describes one machine on one day.
- `testing.md`, "Determinism checks": with nextest each test is its own process, so "one thread" against "twice as many threads" varies load but never puts two tests on one thread. State that the comparison targets scheduling and load, and that thread-local leakage between tests is covered by running the suite once under `cargo test` as well.
- `testing.md`, "Display tests": the headed-mode test compares traces "frame hashes excepted". Say what else is excepted (real durations are already in the sidecar) so the comparison is exact otherwise.
- `README.md`, "Plan files": links `review.md`, which does not exist.
- `AGENTS.md`, "Commands": no `cargo nextest`, `cargo xtask docs-check`, `cargo xtask status`, `node --test scripts/*.test.mjs` or `scripts/with-display.sh`, although CI and the definition of done depend on them; `uvx zensical serve` is unpinned while CI pins `zensical@0.1.4`.
- `AGENTS.md`, "Conventions": the hook rejects em dashes only, not en dashes, and only in `.md`, `.rs` and `.toml` (`.githooks/pre-commit`), while the text says both are forbidden everywhere. Extend the hook to U+2013 and to `.yml`, `.mjs` and `.py`.
- `AGENTS.md`: the owner's rule says ruff runs from a pre-commit hook; `site/hooks/llms_preprocess.py` is checked only in CI. Add `uvx ruff check site/hooks` to the hook when a `.py` file is staged.
- `AGENTS.md`, "What this is": "`icedwright-probe` ... depends on `iced_core` and `futures` only" conflicts with the README ("`iced_core` alone" with no features) and with `remote` adding `iced_winit`, `serde` and `rustix`. Say "with no features".
- `AGENTS.md`, "Tests": the `#[ignore = "display: <reason>"]` convention, which `check-ignores.mjs` enforces, and the `#[expect(clippy::disallowed_methods)]` exception with `xtask/allowed-waits.txt` are not mentioned. An agent following "do not silence lints" would not know the one sanctioned exception.
- `remote.md`, unit tests: the owner's mockall rule asks for a skipped path per orchestration function. `act` and `expect_until` have none listed (an action whose guard already matches sends nothing extra; an `expect` already satisfied sends no long poll).
- `semantics.md` line 349 shows `icedwright = "0.1"` while releases are 0.0.x.
- Rust style in the plan: `beyond.md` line 216 `run<P: Program>(&self, harness: &mut Harness<P>)` and similar can be `&mut Harness<impl Program>` where the generic is not named elsewhere, per the owner's preference.

## Prose

No em or en dashes. The worst offenders against the doc-writing rules:

- Clipped "not X" tails where the negative half carries nothing: "Milestones are named, not numbered" (`roadmap.md` line 3), "so this list is a description, not configuration" (`ci-release.md` line 282), "would become a fourth source, not a rewrite" (`README.md` line 54), "not a stack overflow" (`beyond.md` line 181). About 55 ", not ..." constructions across the plan; most carry information, these four do not.
- One-line taglines that restate the heading: "Seeing what happened when a test failed.", "The features Playwright does not have.", "Driving a real binary, for people and for agents." (`roadmap.md` lines 55, 78, 102).
- "Determinism is not negotiable." (`AGENTS.md` line 51) is a staged one-line claim; the bullets after it already say it.
- Bold-label open questions in `ci-release.md` and `docs-site.md` (the "list of bold labels and colons" tell). The other files write them as plain bullets; match those.
- `effects.md` line 224 "the harness simply does not poll its stream": drop "simply".
- Stale specifics in prose: "this machine has 1.98.1", "the uv cache on the build machine".

Verdict: changes needed
