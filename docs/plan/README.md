# icedwright plan

icedwright is a test library for iced 0.14 applications that gives Rust desktop apps what Playwright gives web apps: locators that find widgets by role and name, actions that wait until a widget can take them, assertions that retry, control over time and side effects, and traces you can scrub through when a test fails. It builds on `iced_runtime` and the `iced_test` simulator, but iced 0.14 has no accessibility tree, so the first thing icedwright adds is one.

This directory is the design. Each file covers one part and is the reference for whoever builds that part. Code that departs from it updates the plan in the same change.

## Why

`iced_test` 0.14 finds widgets by exact text, `widget::Id`, a point, focus, or a closure over a flat `Candidate` enum. A button reports itself as a plain container (`iced_widget` 0.14.2 `button.rs`, `operate` calls `operation.container`), so a test cannot ask for "the Restore button". The `Simulator` wraps a single `view()`: tasks never run, and every test that clicks something has to feed the resulting messages back into `update` by hand and rebuild the simulator. Its `.ice` scripts can only `expect` text.

Real suites built on it show the cost: hand-written click-and-update loops, drag points worked out from `visible_bounds()`, and absence checked with `.is_err()`, which cannot tell "not there yet" from "never there". icedwright is generic: it targets any iced 0.14 application, and no part of it is shaped around one consumer.

## Goals

- Locate by role, accessible name, label, text, placeholder, tooltip and test id, scoped and filtered, strict about ambiguity.
- Run the whole program: `update`, tasks, subscriptions and redraws, on a deterministic executor with a virtual clock.
- Act only when a widget is visible, unobscured, enabled and still, scrolling it into view first.
- Assert with retrying `expect`, measured in virtual time, with failure messages that show the nearest match.
- Hold, release, fail or reorder the app's tasks, and fake the clipboard, windows, dropped files, theme and IME.
- Semantic snapshots (the tree as YAML, reviewed with `insta`) and visual snapshots with perceptual diffs and masks.
- A trace of every step, a trace viewer, an inspector that suggests locators, a recorder that writes tests, and a headed mode.
- Beyond Playwright: accessibility audits, property-based exploration, widget and message coverage, driving a real running binary, an MCP server for agents, and component tests.

## Non-goals

- Supporting iced versions other than 0.14 until 0.14 support is complete. The iced version is pinned across the workspace.
- Web targets. icedwright tests native iced programs headlessly; the wasm build of an app is out of scope.
- Replacing unit tests of `update`. Pure logic should still be tested without a UI.

## Crates

One Cargo workspace. The split follows what each user links into which binary.

| Crate | Linked into | Holds |
|---|---|---|
| `icedwright-probe` | the app | semantic annotations (`semantic(...)`, `.test_id(...)`), named tasks, the optional remote endpoint. Its features are described below |
| `icedwright-semantics` | tests and tools | the semantic tree model, the operation that collects it from a live UI, inference from built-in widget operations, YAML serialisation |
| `icedwright-locator` | tests and tools | locator model, the query engine over a semantic tree, the selector string syntax and its parser, strictness, suggestions. Pure: tested against hand-built trees |
| `icedwright` | tests | the `Harness`, virtual time, actions and actionability, `expect`, task control, system fakes, snapshots, trace recording |
| `icedwright-macros` | tests | `#[icedwright::test]`, fixtures and the run matrix |
| `icedwright-audit` | tests | accessibility audits over the semantic tree and the rendered frame |
| `icedwright-explore` | tests | property-based and model-based exploration |
| `icedwright-remote` | tools | the wire protocol and client for driving a running app through `icedwright-probe`'s endpoint |
| `icedwright-mcp` | a binary | an MCP server over `icedwright-remote` |
| `icedwright-studio` | a binary | trace viewer, inspector and recorder, built with iced and iced-cube, and tested with icedwright |
| `icedwright-types` | everything, including the featureless probe | the role enum, role types and capability traits, units, geometry, virtual time types, `Frame`, the chord grammar and the `Messages` trait. On the probe's 0.1 version line |
| `icedwright-probe-macros` | the app, through the probe | `#[derive(TestId)]` and `#[derive(Messages)]`, on the probe's 0.1 version line. Task names use the probe's declarative `task_name!` |
| `icedwright-protocol` | the probe's `remote` feature and tools | wire types for the remote endpoint and client, including `RawTree` and `WindowInfo`, using the geometry types from `icedwright-types`. Depends on `icedwright-types` and serde |
| `icedwright-trace` | tests and tools | the trace format, `TraceWriter` and `TraceReader`, so studio reads traces without the harness |
| `icedwright-check` | tests and tools | pure actionability and assertion evaluation over a tree and a frame, shared by the harness and the remote client |
| `icedwright-insight` | tools | what a trace, a test run and a coverage file say, worked out once: step labels and titles, failure summaries, markers, the tree at a step, locator suggestions at a point and typed-locator matches, the nextest commands and their output, and coverage reports. Studio draws it and `cargo icedwright` prints it |
| `icedwright-cli` | a binary, `cargo icedwright` | merging coverage files, opening traces in studio, listing audit rules, and printing traces, test runs, pending snapshots and coverage for a terminal or an agent |
| `xtask` | nothing published | the docs check and release helpers |
| `examples/*` | nothing published | demo apps the end-to-end tests drive |

`icedwright-probe` has three features. Without any, `semantic(...)` and `probe::task(...)` are pass-through and the crate's run-time dependencies are `iced_core` and `icedwright-types`, plus its compile-time macros. `semantics` turns annotations on; apps enable it through their dev-dependencies, so Cargo's resolver leaves it out of release builds. `control` lets a harness see and hold named tasks, and may add `iced_runtime` when the controller needs it (it does not yet). `remote` adds the endpoint, its pure-Rust IPC dependencies and both other features, and refuses to start in a release profile unless allowed explicitly. `icedwright-semantics` depends on the probe's types, never the other way round.

## Decisions already made

- The semantic tree is built from three sources, in this order of precedence: explicit annotations from `icedwright-probe`, annotations that iced-cube components emit when built with its `icedwright` feature, and inference from what built-in widgets already report through `widget::Operation`. Inference is weak: in iced 0.14 a button reports a plain container, only `text_input` and `text_editor` report themselves as focusable, and radio, toggler, slider, pick list, canvas and image report nothing (see `semantics.md`). A plain iced button therefore has no button role until it is annotated. Upstream AccessKit support in iced is a later milestone; it would become a fourth source alongside these three.
- Annotations travel through `Operation::custom` with an ask-then-reply step, because `custom` takes `&mut dyn Any`. They need no change to iced.
- The harness API is synchronous. Each call blocks on the harness's own current-thread, paused-clock tokio runtime, so tests are plain `#[test]` functions and the test author never holds the clock. Every plan file uses `Harness`, `HarnessConfig`, `settle()`, `next_frame()` and `render(window) -> Frame` with these names.
- `Locator` is the pure description in `icedwright-locator`: built with `get_by_role(...)` and friends, printed and parsed as a selector string, resolved against a `SemanticTree`. The harness hands out `Handle<'h, P, R: RoleKind = AnyRole>`, a locator bound to `&mut Harness`, which carries the actions and `expect`. Actionability and assertion evaluation are pure functions over a tree and a frame so the remote client reuses them.
- Several iced 0.14 widgets read the real clock (`iced_core/src/mouse/click.rs:48` counts clicks with `Instant::now()`, and the caret blink, tooltip delay, scroll transactions and `combo_box` do the same). No test outcome may depend on real time, so icedwright neutralises each one deterministically where it can (separate single clicks are moved at least 6 px apart so iced never merges them), refuses with a clear error where it cannot, and proposes the upstream fix: a replaceable clock behind `iced_core::time::now()`. `upstream.md` lists every change icedwright asks of iced and what works before each lands.
- The harness drives `iced_runtime::UserInterface` itself, with its own executor, rather than through `iced_test::Emulator`, because it needs to own the clock and every spawned future.
- Virtual time is tokio's paused clock on a current-thread runtime, advanced only when every task is idle. Redraw events carry the virtual `Instant`. Timers that tokio does not own are detected and reported, never silently real.
- Every wait is bounded in virtual time and also by a real-time watchdog of 15 seconds, so a hang fails loudly instead of stalling CI.
- No sleeps anywhere: in icedwright, in its tests, or in the tests it encourages.
- Every network call in icedwright's own code (remote, MCP) goes behind a trait with `mockall` unit tests.
- Code samples in the docs site are included from compiled, tested files in `examples/`, never written inline.
- Licence MIT OR Apache-2.0. CI on the self-hosted runner pool only.
- Rulings from each review round are in [review.md](review.md) and override the plan files until those files are updated.

## Plan files

| File | Covers |
|---|---|
| [semantics.md](semantics.md) | the semantic tree, roles and states, annotations, inference, iced-cube integration, the upstream AccessKit path |
| [locators.md](locators.md) | locator API, matching rules, scoping, strictness, selector syntax, error messages |
| [harness.md](harness.md) | the runtime loop, executor, virtual time, windows, sizes, scale factors, themes |
| [effects.md](effects.md) | named tasks, holding and resolving them, system fakes |
| [actions.md](actions.md) | actionability checks, auto-scroll, mouse and keyboard input, text selection |
| [assertions.md](assertions.md) | `expect`, retry semantics, failure output |
| [snapshots.md](snapshots.md) | semantic and visual snapshots, fonts, masks, diffs |
| [tooling.md](tooling.md) | traces, the studio app, inspector, recorder, headed mode |
| [remote.md](remote.md) | driving a running binary, the wire protocol, MCP |
| [beyond.md](beyond.md) | audits, exploration, coverage, component tests, the test macro and run matrix |
| [testing.md](testing.md) | how icedwright itself is tested: unit, end-to-end, dogfooding, determinism rules |
| [docs-site.md](docs-site.md) | the Zensical site: structure, style, how pages are kept true |
| [ci-release.md](ci-release.md) | CI on self-hosted runners, releases, publishing |
| [upstream.md](upstream.md) | every change icedwright needs in iced or iced-cube, the interim behaviour, and the order to propose them |
| [roadmap.md](roadmap.md) | milestones and what each one must ship, including docs and tests |
| [review.md](review.md) | review rounds on this plan, the objections raised and how each was settled |
