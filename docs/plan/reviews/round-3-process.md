# Review round 3: testing, docs, CI, roadmap and the owner's rules

Same lens as rounds one and two. I read the "Round two" rulings in `review.md` and re-read the plan files. AGENTS.md was skipped as asked, since the lead is rewriting it. A grep for U+2013 and U+2014 over `docs/plan/*.md` finds none. As the brief asked, a finding is a blocker or major only if it would break CI, a milestone or an owner rule.

## Round-two findings

| Round two | Status | Evidence |
|---|---|---|
| roadmap.md ignores upstream ids | fixed | `roadmap.md` uses only ids. Its Interfaces list names all thirteen, and every id in the `upstream.md` table appears in some milestone, including `widget-id-as-str` and `operation-transform`. They are proposed in Core with their interim behaviour and adopted in Upstream catch-up. |
| Milestones miss nav pages | partly fixed | Core now lists What the compiler checks, Compile errors, Adopting icedwright, Troubleshooting and the Examples pages. Tasks lists Multiple windows, and Snapshots lists Sizes, scale factors and themes and Command line. But the milestone tags in `docs-site.md` disagree with roadmap.md for three pages (major below). |
| Core tests use later features | partly fixed | Named-task holds and trace recording moved into Core. The twelfth-item test now uses `to_be_in_viewport`, and testing.md tags its per-app tests. But Core's determinism check needs the trace decoder, which ships in Traces, and the other files' end-to-end lists are untagged (majors below). |
| Compile-fail tier has three homes | fixed | `testing.md` line 51, `ci-release.md` line 140 and `docs-site.md` line 263 all use each crate's `tests/compile_fail/*.rs` with one `compile_fail` target per crate, run by one job with `cargo test --workspace --test compile_fail`. `gen-docs compile-fail` reads every `crates/*/tests/compile_fail/`, and `UncoveredGuarantee` fails a table row with no case file. |
| `lint-must-use` and `lint-seeds` in no job | fixed | Both are in the `lint` row of `ci-release.md` (line 65). |
| Toolchain, MSRV and `cargo add` | fixed | `ci-release.md` lines 131, 136 and 315 set `channel` and `rust-version` both to 1.98.1, there is no separate MSRV job, and a bump moves both together. With the MSRV-aware resolver, `cargo add` then takes the newest release that builds on the pin. |
| Probe line ships without a bump | fixed | `scripts/probe-line.mjs` bumps from scoped commits. `probe-line-check` in `deps` runs `cargo-semver-checks` against the last `probe-v*` release, fails when the files changed with no scoped releasing commit, and skips a crate with no published baseline. Lockstep crates take the probe line by caret at its current version. All of this is unit-tested (`probe-line.test.mjs`). |
| AGENTS.md behind the plan | not re-checked | Out of scope for this round. |

## Major

### Core's determinism check needs `TraceReader`, which ships in Traces

- File: `roadmap.md`, Core "Crates and features" and Traces and studio; `tooling.md` lines 183 and 495; `testing.md` line 139.
- Evidence: Core ships `icedwright-trace` with `TraceWriter` only. `TraceReader` and its `first_difference` are listed under Traces and studio. `tooling.md` says "the determinism xtask read[s] through `TraceReader`". Core's unit tests include the `xtask determinism` test that "names the first differing step", and Core's exit criterion needs the `determinism` job green. Without the reader, that test cannot pass in Core.
- Fix: move `TraceReader` and `first_difference` into Core (it is the same crate and has no UI), and leave studio and `cargo icedwright trace` in Traces and studio.

### Nav milestone tags disagree with roadmap.md, so Core's page list cannot build

- File: `docs-site.md`, "Navigation" and "Only shipped milestones are built"; `roadmap.md`, Core "Docs pages".
- Evidence:
  - roadmap.md Core lists "Tasks and side effects (named tasks and holds)", "reference Tasks (named tasks)" and "reference Trace format". docs-site.md tags all three as Tasks or Traces, so `gen-docs nav` puts them in `exclude_docs` while only Core has shipped. Core is then missing three of its own pages, and any Core page that links them (for example, the Time guide pointing to holds) fails `zensical build --strict` as a forward link.
  - docs-site.md still says "Core has no task control" (line 468) and that tasks are held "from the Tasks milestone" (line 436). It also adds the `resolve::<SaveNote>` compile-fail section in Tasks (line 257), while roadmap.md Core ships named-task holds and the named-task compile-fail rows.
  - The milestone names differ too: the docs-site tag is "Snapshots (Snapshots and the matrix)", but roadmap.md's heading is "Visual snapshots and the matrix", and docs-site.md line 539 requires them to match.
- Fix: tag "Tasks and side effects", reference "Tasks" and reference "Trace format" as Core. Their Tasks-milestone sections (routes, fakes) and Traces-milestone sections (reading traces in studio) are added later, as pages already grow per milestone. Update lines 257, 436 and 468 to match Core holds, and use roadmap.md's milestone names as the tags.

### End-to-end lists outside testing.md are untagged, and some need later milestones

- File: `testing.md`, "Tests against each app" ("Untagged tests are Core"); the Tests sections of `harness.md`, `assertions.md`, `effects.md`, `actions.md`, `locators.md` and `semantics.md`.
- Evidence: testing.md says the other files "add their own against the same apps", but only testing.md's lines carry milestone tags. Read by testing.md's rule, every line in those files is a Core test, and many cannot be:
  - `harness.md` line 775 tests `windows` with `set_scale_factor` and `set_system_theme`. roadmap.md ships these in Visual snapshots and the matrix, while the `windows` app runs in Tasks.
  - `effects.md` lists routes, `replace`, `hold_unnamed` and `deny_unrouted` on `notes`, which are Tasks features.
  - `assertions.md` puts the failing-report fixture on `faults`, an Audits app, although the report itself is a Core feature.
  - `actions.md`, `locators.md` and `semantics.md` test `cube`, which arrives in Tasks.
- So either Core's exit criterion is unreachable, or a later milestone runs a test whose feature arrives even later (Tasks using `set_scale_factor`).
- Fix: tag every end-to-end line in every plan file with its milestone, as testing.md does, and add a docs-check-style lint, or a rule in testing.md, saying an untagged line outside testing.md is an error. Move `set_scale_factor` and `set_system_theme` into Tasks with multiple windows, or tag the `windows` scale and theme test for Visual snapshots and the matrix. Move the failing-report fixture to a Core app such as `todo`.

### testing.md's leakage run would fail every visual snapshot test

- File: `testing.md` line 296; `ci-release.md`, `test` row; `snapshots.md` line 3.
- Evidence: testing.md says leakage between tests in one process "is covered by the `test` job's extra `cargo test --workspace` run". snapshots.md makes every visual snapshot fail with `NeedsProcessPerTest` under plain `cargo test`. The `ci-release.md` `test` job runs only `cargo test --doc`, so CI as specified does not break, but the leakage claim in testing.md is then false. An implementer who follows testing.md adds a run that turns every visual test red.
- Fix: pick one. Either drop the plain `cargo test` run and the leakage claim, or keep it with a nextest-style filter that excludes tests needing a process per test (a `#[cfg_attr]` marker or a name filter), and say so in both files.

## Minor

- The CI job is named `compile_fail` in `ci-release.md` and `compile-fail` in `testing.md` and `roadmap.md`. Use one name.
- `ci-release.md` line 117 says "a plain local `cargo test` still runs them", but `testing.md` line 51 declares the targets `test = false`, so plain `cargo test` skips them. The testing.md version is the one that keeps local runs fast.
- `snapshots.md` line 28: "the same test under plain `cargo test` fails with `NeedsProcessPerTest`" needs a mechanism, because CI never runs plain `cargo test` on it. Make it a unit test with the runner injected, which line 295 already describes, and drop the end-to-end claim.
- Doc tests run under `cargo test --doc`. A rustdoc example that takes a visual snapshot would fail with `NeedsProcessPerTest`, so say that doc examples never render snapshots.
- `rust-version = 1.98.1` means a user of iced-cube who enables its `icedwright` feature needs 1.98.1 too, and the "two weeks after a new stable" bump rule raises it about every six weeks. That is consistent with the owner's rule; state it on the Status page.
- roadmap.md Core's "Your first test (ending at the failure message with its nearest match and the trace path)" against docs-site.md line 454, "The guide stops at the report". The report naming the trace path is fine in Core, since recording ships there. Say so in docs-site.md so the two agree.
- The `display` job is still non-gating until the owner confirms apt installs, which is the right interim.

Verdict: changes needed

## Confirmation

I checked the round-three rulings in `review.md` against the plan files and the rewritten `AGENTS.md`. No em or en dashes remain in either.

| Round three | Status | Evidence |
|---|---|---|
| Core's determinism check needs `TraceReader` | fixed | `roadmap.md` line 15 ships the trace format, `TraceWriter` and `TraceReader` in Core. Studio stays in Traces and studio. |
| Nav tags disagree with roadmap.md | fixed | `docs-site.md` line 104 tags each page by its earliest feature. "Tasks and side effects", reference "Tasks" and reference "Trace format" are Core (lines 121 and 145). The tag names are roadmap.md's headings. |
| Other files' end-to-end tests untagged | fixed | `testing.md` line 212 has one table of milestone tags for every file's tests, and owning files carry the same tags. For example, `harness.md` line 782 tags the `windows` scale and theme test, and `roadmap.md` line 38 moves `set_scale_factor` and `set_system_theme` into Tasks. The `faults` report fixture is tagged Audits, which is consistent. |
| Plain `cargo test` run reaches visual snapshots | fixed | The `ci-release.md` `test` job runs `cargo test --workspace --lib` and then `--doc` as two calls (lines 68 and 98), and `windows.yml` does the same (line 276). Neither reaches a visual snapshot. |

### Major

- `AGENTS.md`, "Commands": `cargo test --workspace` runs every integration test in `examples/*/tests`, visual snapshots included. Those fail with `NeedsProcessPerTest` by design, as AGENTS.md's own Tests section says, so the documented command is red as soon as the Snapshots milestone lands, and an agent following it will try to "fix" passing tests. Fix: replace it with the two calls CI uses, `cargo test --workspace --lib` and `cargo test --workspace --doc`. On the same lines, `scripts/with-display.sh` needs its server argument (`scripts/with-display.sh wayland cargo nextest run --profile display --run-ignored only`), or the script fails on its first argument.

### Minor

- `cargo xtask lint-tags` is defined in `testing.md` line 212 as a `lint` check, but the `ci-release.md` `lint` row does not list it, and neither does AGENTS.md's Commands. Add it to both. Without it the milestone tags are checked only by review.
- `testing.md` line 347 still says `cargo test --workspace --lib --doc` as one call, which Cargo rejects. Match ci-release.md's two calls.
- `AGENTS.md` says the pre-commit hook rejects em and en dashes and runs ruff. Today's `.githooks/pre-commit` checks em dashes only and has no ruff step. Update the hook in the same change, or AGENTS.md describes a hook that does not exist.

Verdict: changes needed

Final: AGENTS.md now runs `--lib` and `--doc` as separate calls, lists `lint-tags`, and passes `with-display.sh` its server argument; `.githooks/pre-commit` blocks em and en dashes as byte escapes and runs ruff on staged Python; `lint-tags` joins CI's `lint` job when the workflows are written. Verdict: approve
