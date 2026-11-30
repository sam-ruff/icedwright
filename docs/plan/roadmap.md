# Roadmap

icedwright ships in eight milestones. The first, Core, is the smallest library any iced 0.14 app can use: the semantic tree, locators, the harness with virtual time and named-task holds, actions and `expect`, with their docs. It ends when the Core-tagged end-to-end tests in [testing.md](testing.md) pass using only the public API, with no messages fed back by hand and no computed coordinates. Each milestone below lists the crates and features it ships, the upstream changes it proposes or adopts by their ids in [upstream.md](upstream.md), its unit, compile-fail and end-to-end tests, its docs pages, and the test that says it is finished. They run in the order given, except that Remote and MCP does not depend on Audits and exploration, so the two can overlap. No milestone waits on an upstream release: every change has an interim behaviour, so changes are proposed along the way and adopted in Upstream catch-up once they ship.

Every milestone follows the definition of done in [testing.md](testing.md), updates the Status page, and moves the state of any upstream change it touches in `upstream.toml` ([docs-site.md](docs-site.md)). Its tests use only what it or an earlier milestone ships: testing.md tags each end-to-end test with the milestone that runs it, and an untagged test is Core. Its docs pages are written in the same changes as its features and are tagged with it in docs-site.md's navigation, so the built site never links forward. A milestone with a missing page is not finished.

## Core

Crates and features:

- The probe line at 0.1.0: `icedwright-types` (the `Role` enum, role types and sealed capability traits, `Logical`, `Physical`, `ScaleFactor`, geometry, `VirtualInstant` and `VirtualDuration`, `Frame`, the chord grammar, the `Messages` trait), `icedwright-probe-macros` (`#[derive(TestId)]` and `#[derive(Messages)]`), `icedwright-probe` with no features and with `semantics` and `control` (`semantic(...)`, `.test_id(...)`, `task_name!` and the `SaveNote::task(..)` form it generates), and `icedwright-protocol` (the raw tree types the probe reports through).
- `icedwright-semantics`: the tree, the three sources and their precedence, inference from built-in widgets, stable paths, YAML ([semantics.md](semantics.md)).
- `icedwright-locator`: `Locator<R>`, the `get_by_*` queries with typed test ids, scoping, filters, strictness, the selector grammar with `Display` and `FromStr`, and suggestions ([locators.md](locators.md)).
- `icedwright-check`: actionability, assertion evaluation and the retry policy as pure functions over a tree and a frame, behind the `Driver` trait.
- `icedwright-trace`: the trace format, `TraceWriter` and `TraceReader`, so the determinism check can write traces and read them back to name the first differing step from the first milestone ([tooling.md](tooling.md)).
- `icedwright-macros`: the proc-macro internals of `sel!` and `chord!`, checking literal selectors and chords at compile time with the same grammars as run-time strings.
- `icedwright`: `TestProgram`, `icedwright::Error` with `From` for each crate's error, and `icedwright::Result`; the synchronous `Harness` with one window, `HarnessConfig<P>`, `settle`, `advance`, `next_frame`, `render`, virtual time, blocking work counted from `spawn_blocking`, the progress-based hang detector and clock-leak diagnostics ([harness.md](harness.md)); `Handle<'h, P, R>` with click, hover, type, fill, check, select, set_value, expand, press, scroll and drag, each gated on the capability table, `into_role` on `AnyRole`, actionability with auto-scroll, geometric click separation and the multi-click refusal ([actions.md](actions.md)); `expect` with the locator matchers on their capable roles, `expect_state`, and `expect_messages` taking values and `message!` patterns ([assertions.md](assertions.md)); named tasks with `ui.tasks()` `hold`, `release`, `resolve` and `fail`, and `HarnessConfig::tasks` holding a task before boot ([effects.md](effects.md)); the declarative `sel!` and `chord!`; `TempDir::for_test()`; trace recording with `ICEDWRIGHT_TRACE`.
- CI from [ci-release.md](ci-release.md): `lint` (with `lint-must-use`, `lint-seeds`, `lint-waits`, `lint-tags`, `probe-deps`, the duplicate probe check), `msrv`, `compile-fail`, `test` (including `leaky`), `determinism`, `package`, `site`, `release` and `pages` on the self-hosted pool, `cargo-semver-checks` on the probe line, and the first hand publish of the crates listed above.

Upstream: proposes `clock` to iced as an issue with a failing test, since it removes the most workarounds; proposes `widget-id-as-str`, whose interim (parsing the id's `Debug` form, pinned by a unit test) Core ships; proposes `operation-transform`, whose interim (the click nudge scaled by `HarnessConfig::max_widget_scale`) Core ships.

Example apps: `counter`, `widget-zoo`, `todo` (plain and annotated builds), `notes` without its iced-cube-dependent and fake-dependent parts, `motion`, `blocking`, `leaky`.

Unit tests: testing.md's lists for `icedwright-types`, `icedwright-probe`, `icedwright-probe-macros`, `icedwright-semantics`, `icedwright-locator`, `icedwright-check` and the harness, including the same-instant timer order pinning test, the blocking-work test, the mocked hang detector and the `task_name!` naming test; the expansion tests for `sel!` and `chord!`; trace encoding and decoding against checked-in bytes and the first-difference decoder; the `xtask` tests for `determinism`, `lint-must-use`, `lint-seeds`, `lint-waits` and `lint-tags`.

Compile-fail tests: testing.md's rows for role capabilities, roles in annotations, roles, test ids, named tasks, selectors, chords, messages, the `Messages` derive (except `cover_messages`), units, remote's typed response (the protocol crate ships here), `#[must_use]` for the types above, and the probe-features compile-pass case.

End-to-end tests: every row tagged Core in testing.md's tag table, across all plan files. Each later milestone likewise runs the rows tagged with its name.

Docs pages: Introduction, How it works, Your first test (ending at the failure message with its nearest match and the trace path), Finding widgets, Clicking and typing, Assertions, Time, Tasks and side effects (named tasks and holds), Annotating your app (the probe), Adopting icedwright in an existing app, What the compiler checks, Running in CI (headless runs, the hang detector and the determinism recipe), Troubleshooting (clock leaks and blocking work), Coming from iced_test; reference Harness, Locator, Selectors, Roles and states, Expect, Tasks (named tasks), Trace format, Environment variables, Errors and Compile errors; the Examples pages for the apps above; Status, Changelog and Contributing.

Exit criterion: every end-to-end test the tag table marks Core passes using only public API, with `dispatch` only to seed state before the first action, no message produced by an action fed back by hand, and no click point computed from bounds; the `compile-fail` and `determinism` jobs are green; and "Your first test" uses nothing outside this milestone.

## Tasks, fakes and iced-cube

Crates and features:

- `icedwright`: routes, `route_err`, `deny_unrouted`, unnamed holds, `replace` and `next` on named tasks; external sources; the clipboard, dropped-file, IME, theme and window fakes and `fake::Calls` ([effects.md](effects.md)); multiple windows, `WindowRef`, `wait_for_window`, `set_scale_factor` and `set_system_theme` ([harness.md](harness.md)).
- `icedwright-macros`: `#[icedwright::test]` and `#[icedwright::suite]` with `app`, `config` and fixtures, each parameter checked against `Fixture` at compile time and `Deps` declared as types, without the matrix ([beyond.md](beyond.md)).
- Semantics from iced-cube components through its `icedwright` feature, with typed handles for its components.

Upstream: `cube-feature` lands in iced-cube, which has the same owner, inside this milestone. `cube-click-clock` is proposed and may land here too; until it is released, double clicks on iced-cube selectable text get the fixed refusal. `track-caller` is proposed to iced, since unnamed holds need task locations; its interim is a location-free `TaskInfo`.

Example apps: `windows` and `cube`; `notes` gains its `Desktop` picker, clipboard, file drop, IME, About window, drag area and reader tests.

Unit tests: routes, unnamed holds and the system fakes from testing.md; macro expansion snapshots for the attributes; the fixture context; a boot task held through `config`.

Compile-fail tests: the test-macro rows for fixtures, `retries`, `async fn` and a missing `app`; the fixtures row.

End-to-end tests: the tests tagged [Tasks, fakes and iced-cube] for `notes`, `windows` and `cube`.

Docs pages: Tasks and side effects (routes, fakes and the app's own network trait), Multiple windows, Annotating your app (iced-cube's feature); reference Tasks (the rest), Fakes and Test macro; the Examples pages for `windows` and `cube`.

Exit criterion: the tagged `notes`, `windows` and `cube` tests pass using only public API, and a `notes` boot task is routed through `config` before its first poll.

## Visual snapshots and the matrix

Crates and features:

- `icedwright`: visual snapshots with masks, element screenshots and perceptual diffs, the semantic snapshot matchers, and the font policy from [snapshots.md](snapshots.md).
- `icedwright-macros`: the run matrix with its axes as `matrix::{Size, Theme, Locale}` and `units::ScaleFactor`, each value validated at compile time, `exclude`, `pairwise` and `icedwright::matrix!`.
- `icedwright-cli`: `cargo icedwright review` for changed snapshots.
- CI: the `matrix-names` check, and the cross-machine snapshot comparison on the Linux and Windows runners.

Upstream: proposes `overlay-operate`, so pick list options and tooltips become visible to the tree; until it ships, semantics.md's interim applies. The caret stays hidden in snapshots until `clock` ships.

Example apps: `motion` gains its dashboard cards and accent-colour test; `notes` gains visual snapshots.

Unit tests: pixel diff, masks and anti-aliasing detection against checked-in images; pairwise generation and matrix naming; each axis-validation error and span; `Environment::apply`; `Locale::parse` in `const` context.

Compile-fail tests: the test-macro rows for axis keys and values, scales, locales, duplicate names and named matrices.

End-to-end tests: the tests tagged [Visual snapshots and the matrix], and snapshots.md's list against `notes`, `motion` and `todo`.

Docs pages: Snapshots, Sizes, scale factors and themes, Running in CI (sharding with nextest); reference Snapshots, Test macro (the matrix) and Command line.

Exit criterion: the `notes` and `motion` visual snapshots match the same baselines on the Linux and Windows runners with the tolerances measured in this milestone and written into snapshots.md's defaults.

## Traces and studio

Crates and features:

- `icedwright-studio`: trace viewer on `TraceReader`, inspector with locator suggestions, recorder, review mode, headed mode.
- `icedwright-remote` with only its `harness` feature, the in-process `HarnessConnection` the inspector and recorder drive; sockets and the probe's endpoint wait for Remote and MCP.
- `icedwright-cli`: `cargo icedwright trace`.
- CI: the `display` job with weston and Xvfb from apt on `[self-hosted, sophie]`, and the `recorded-output` check.

Upstream: `cube-timeline` lands in iced-cube. Until it is released the studio uses its private stand-ins; since iced-cube 0.0.20 it uses the released components, and since 0.0.23 the timeline places steps by virtual time with a ruler and hover previews.

Example apps: `examples/recorded`.

Unit tests: inspector ranking against fixed trees; `HarnessConnection` request handling over a harness.

End-to-end tests: the studio's own suite in testing.md except the coverage view; the display tests for headed mode and the studio launch.

Docs pages: Debugging a failure, Recording a test; Your first test gains its last step (opening the trace with `cargo icedwright trace`); reference Command line (`trace`); Running in CI gains trace artefacts and display tests.

Exit criterion: a deliberately failing test in CI uploads a trace that `cargo icedwright trace` opens at the failing step with its frame and tree, and recorder output for a session on `todo` compiles and passes in `examples/recorded`.

## Audits and exploration

Crates and features:

- `icedwright-audit`: the `Rule` enum and every rule in [beyond.md](beyond.md), `CustomRule`, allows with reasons, `probe_pointer`.
- `icedwright-explore`: exploration over the live tree with actions from the capability table, invariants, shrinking, seeds derived from test names, regression files, `seeded`, and model-based testing.
- `icedwright`: coverage recording from the `Messages` derive Core shipped, and `Mount` typed on the component's message type.
- `icedwright-cli`: `cargo icedwright coverage merge` and `cargo icedwright audit rules`.
- CI: `ICEDWRIGHT_COVERAGE=1` in `test` with the merged summary on the job page; the scheduled job with fresh exploration seeds, the fuzz target and Miri.

Upstream: proposes `button-focus` to iced, since `Rule::KeyboardReachable` fails every plain button until it lands and the rule's message cites it; proposes `role-reports`, since the audit sees plain iced controls only through annotations or `probe_pointer` until then.

Example apps: `faults`.

Unit tests: beyond.md's list for audits, exploration, coverage and `Mount`.

Compile-fail tests: the audits and component-tests rows, and `cover_messages` from the `Messages` derive row.

End-to-end tests: the tests tagged [Audits and exploration], including `faults`, the `cube` audit and `Mount` tests, `todo`'s model-based exploration and coverage, `widget-zoo` with `probe_pointer`, and the studio's coverage view.

Docs pages: Accessibility audits with its rule table from `cargo xtask gen-docs`, Exploring and coverage, Component tests; the Examples page for `faults`.

Exit criterion: every planted fault in `faults` is reported with its rule, the planted panic is found and shrunk to three steps with the seed from its test name, and the test job shows the merged coverage summary for the examples.

## Remote and MCP

Crates and features:

- `icedwright-probe` `remote` feature, Unix sockets only, refusing to start in a release profile unless allowed.
- `icedwright-protocol`'s typed requests and handshake, `icedwright-remote`'s socket transport with `RemoteHandle<'c, R>` and its own `Result`, and `icedwright-mcp` ([remote.md](remote.md)), depending on `icedwright-check` and never on the harness.
- CI: the release-symbols check; the Windows job builds the probe without `remote` and says why.

Upstream: proposes `window-simulate` to iced; `cube-keys` lands in iced-cube, covering iced-cube shortcuts in remote sessions before `window-simulate` ships.

Example apps: `remote-demo`; `notes` gains its `remote` feature.

Unit tests: framing, orchestration over `MockConnection` including the skipped paths and the handshake's version check, MCP handlers and the JSON-RPC layer.

Compile-fail tests: any `RemoteHandle` capability cases remote.md adds, homed in `icedwright-remote`.

End-to-end tests: the tests tagged [Remote and MCP], the remote and MCP display tests against `remote-demo`, and `notes`' harness tree equal to its remote tree, under weston and Xvfb.

Docs pages: Driving a running app, Agents and MCP; reference Remote protocol and MCP tools; the Examples page for `remote-demo`.

Exit criterion: an MCP session against `remote-demo` lists the tools, reads a snapshot and clicks Add on both display servers in the `display` job, and the remote end-to-end list passes there with condition-based waits only.

## Upstream catch-up

This milestone repeats for each iced or iced-cube release that carries a change icedwright asked for, and never blocks the others. Nothing in the workspace builds against an unreleased iced or iced-cube, so each adoption is a version bump, the code that uses the new API, and the deletion of the interim behaviour, all in one pull request.

Upstream, each adopted as it is released: `clock` (the harness calls `iced_core::time::set_clock`, and the multi-click refusal on iced widgets and caret hiding go), `track-caller` (`TaskInfo::location`), `widget-id-as-str` (the `Debug` parsing goes), `overlay-operate` (pick list and tooltip contents in the tree), `operation-transform` (the `max_widget_scale` nudge goes), `role-reports` (inference reads iced's reports), `window-simulate` (the remote driver's keyboard fallbacks go), `button-focus` (plain buttons join the focus chain), and `cube-click-clock` if it was not released earlier.

Unit tests: the inference contract tests updated to the new reports; each workaround's tests deleted with its code, and the tests it stood in for enabled.

Compile-fail tests: none new; a toolchain bump that comes with an iced bump regenerates the `.stderr` files in the same pull request.

End-to-end tests: `widget-zoo`'s widgets-page snapshot changes to show the new roles, reviewed with `cargo icedwright review`; `todo`'s `Rule::KeyboardReachable` allow is removed after `button-focus`; `cube`'s double-click test, tagged [Upstream catch-up], asserts the selected word instead of the refusal.

Docs pages: Status's upstream table regenerated from `upstream.toml`; Clicking and typing, Time, Annotating your app and Troubleshooting lose the caveats that no longer apply; reference Roles and states regenerated.

Exit criterion, per change: its state is `released` in `upstream.toml`, its workaround code is gone, and the determinism job is green.

## AccessKit

Upstream: `accesskit` is iced's own roadmap item, and icedwright follows it rather than driving it. When it ships, `icedwright-semantics` adds an AccessKit source between iced-cube annotations and inference, mapping roles through the table in [semantics.md](semantics.md).

Unit tests: the role mapping table both ways; precedence with all four sources on one node.

End-to-end tests: `widget-zoo`'s widgets page, collected through AccessKit, gives every widget AccessKit describes the role its annotated twin on the forms page has; the audit's `UnlabelledControl` sees plain iced buttons with no annotation.

Docs pages: How it works and Annotating your app say when annotations are still needed; reference Roles and states gains its checked AccessKit column.

Exit criterion: the plain build of `todo` passes the annotated build's locator tests by role.

## Interfaces

- [upstream.md](upstream.md): the ids `clock`, `track-caller`, `widget-id-as-str`, `overlay-operate`, `operation-transform`, `role-reports`, `window-simulate`, `button-focus`, `accesskit`, `cube-feature`, `cube-click-clock`, `cube-keys` and `cube-timeline`, each used above.
- [docs-site.md](docs-site.md): every page named above is in its navigation, tagged with the milestone given here.
- [ci-release.md](ci-release.md): the jobs and checks each milestone switches on, the probe line with `cargo-semver-checks`, and the first hand publish in Core of the crates Core ships.
- [testing.md](testing.md): the example apps, their entry points, and each end-to-end test tagged with its milestone.

## Open questions

- Should named-task holds stay in Core? Recommend yes, and this file does so: `notes`' debounce, `todo`'s save toast and `motion`'s spinner are the clearest demonstrations of virtual time, and testing them without holds would need fakes that answer on a timer, which is the pattern icedwright exists to avoid. Routes, unnamed holds and fakes stay in the second milestone.
- Should trace recording stay in Core? Recommend yes: the determinism check writes traces and reads them back, and a first milestone without both could not prove the determinism promise. The studio stays in Traces and studio.
- When should the twelve lockstep crates move from 0.0.x to 0.1.0? Recommend at the end of Audits and exploration, once every in-process feature has been used by the example suites; [ci-release.md](ci-release.md) makes it a deliberate edit to `releaseRules`.
