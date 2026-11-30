# Testing icedwright

icedwright is tested at four levels: trybuild cases proving that every mistake the API promises to reject fails to compile, pure unit tests in every crate, end-to-end tests that drive the example apps in `examples/` through the public API, and display tests that start a real binary under weston or Xvfb for the remote driver, MCP server and headed mode. A feature is not done until it has unit and end-to-end tests, a compile-fail case for each compile-time guarantee it makes, and a docs page whose examples are compiled from `examples/`. Every test must give the same result on every run, so CI runs the end-to-end suite twice with every test writing its trace, once under load, checks the trace count and compares the traces byte for byte. But the display tests need a display server the runners do not ship with, so the display job installs one with apt on `[self-hosted, sophie]` each run ([ci-release.md](ci-release.md)), and if that ever stops working the job is switched off with its reason stated; it never moves to a GitHub-hosted runner.

This file owns `examples/`. Its catalogue is the single list of what each app contains, and every other plan file's end-to-end tests name only contents listed here.

## The pyramid

| Level | Runs | Needs | Speed |
|---|---|---|---|
| Compile-time | `cargo test --workspace --test compile_fail` (trybuild) and clippy with `-D warnings` | the pinned toolchain | a few seconds per case |
| Unit | `cargo nextest run --workspace --lib` | nothing | milliseconds per test |
| End-to-end | `cargo nextest run --workspace` over `examples/*/tests` and the studio's own suite | the in-process harness, tiny-skia on the CPU | under a second per test in virtual time |
| Display | `cargo nextest run --profile display --run-ignored only` under `scripts/with-display.sh` | weston or Xvfb, `ICED_BACKEND=tiny-skia` | seconds per test |
| Determinism | `cargo xtask determinism` | the end-to-end suite and its traces | twice the end-to-end time |

Most tests sit at the bottom. Anything that can be decided from a hand-built tree, a synthetic layout or a fixed image is a unit test, and an end-to-end test exists to prove the pieces meet inside a real `UserInterface`, not to cover branches. Display tests are marked `#[ignore = "display: <reason>"]`, so plain `cargo test` skips them, as [ci-release.md](ci-release.md) sets out.

## Crates and macros under test

The crates are the README's crate table and no others. This is the dependency picture the tests assume, with an arrow pointing at what a crate depends on; the two proc-macro crates are marked.

```text
icedwright-types   (roles, capability traits, units, geometry, virtual time, Frame, chord grammar, Messages trait)
   ^      ^      ^
   |      |   icedwright-protocol   (wire types and the raw tree; depends on icedwright-types and serde)
   |      |      ^
   |      |      +------------------------------+  (with the semantics or remote feature)
   |   icedwright-probe-macros   [proc-macro: #[derive(TestId)], #[derive(Messages)]]
   |      ^                                     |
icedwright-probe   (linked into apps; task_name! is declarative and lives here)
   ^
icedwright-semantics <---- icedwright-locator (selector grammar, Display/FromStr)
        ^                        ^        ^
        +---- icedwright-check --+        +---- icedwright-macros  [proc-macro: test, suite, matrix!,
                   ^                                                sel! and chord! internals]
        icedwright-trace                            ^  also depends on icedwright-types for chords
                   ^                                |
                   +-------- icedwright ------------+  (declarative sel!, chord!, re-exports the attributes)
                                ^
        icedwright-audit, icedwright-explore, icedwright-insight
                                ^
                   icedwright-cli, icedwright-studio

icedwright-protocol, icedwright-check <---- icedwright-remote <---- icedwright-mcp
```

`icedwright-probe-macros` is what an app's production code needs at compile time: typed test ids and the `Messages` derive, without the locator or the test macros. `icedwright-macros` depends on `icedwright-locator` for the selector grammar and on `icedwright-types` for the chord grammar, neither of which depends back, so `sel!` and `chord!` run the same parsers at compile time that run-time strings use. `sel!` and `chord!` are declarative wrappers in `icedwright` (and `icedwright-remote`) that pass `$crate` to the proc macro, so the expansion's paths resolve in any crate that depends only on `icedwright`. Both macro crates keep their logic in pure functions returning `syn::Result<TokenStream2>`, unit-tested without a compiler, and their user-facing behaviour is tested by trybuild below.

## Compile-time guarantees

Every mistake the plan promises to reject at compile time has a trybuild compile-fail case with its expected `.stderr` checked in, and a compile-pass case beside it showing the correct form builds, so a guarantee cannot pass by everything failing. Each case lives in the crate that owns the API it tests, as `tests/compile_fail/<case>.rs` with `tests/compile_fail/<case>.stderr` beside it, and compile-pass cases as `tests/compile_fail/pass_<case>.rs`. Each crate has exactly one test target for them, `tests/compile_fail.rs`, which runs `trybuild::TestCases::new()` over that directory. That is the only home: the docs include the cases from these paths, and nothing else holds compile-fail tests.

rustc's diagnostics change between releases, so all of them run in one CI job, `compile-fail`, with `cargo test --workspace --test compile_fail` on the toolchain pinned in `rust-toolchain.toml`, which is also the workspace `rust-version`. Each crate declares the target as `[[test]] name = "compile_fail"` with `test = false`, so plain `cargo test` and nextest skip it and only the explicit `--test compile_fail` selection runs it; nextest's profiles also exclude `binary(compile_fail)` as a second guard. A `.stderr` file changes only in a toolchain bump, regenerated with `TRYBUILD=overwrite` in that pull request, or in the same change as the guarantee it tests.

| Area | Compile-fail cases | Crate (home) | From |
|---|---|---|---|
| role capabilities | `fill` on `Handle<_, _, role::Button>`; `check` on a text box; `select_option` on a button; `set_value` on a checkbox; `to_be_checked` on a non-checkable handle; `to_be_pressed` on a non-`Pressable` role; `check` on an `AnyRole` handle without `into_role`; `into_role` on a handle that already has a concrete role; implementing a sealed capability trait outside icedwright | `icedwright` | [actions.md](actions.md), [assertions.md](assertions.md) |
| roles in annotations | `.checked(..)` after `.role(role::Button)`; a second `.role(..)` on one `Semantic` | `icedwright-probe` | [semantics.md](semantics.md) |
| roles | `get_by_role(Role::Button)` (the runtime enum) where a role type is expected | `icedwright-locator` | [locators.md](locators.md) |
| test ids | `get_by_test_id(Ids::Sve)`; `#[derive(TestId)]` on a struct; a variant with fields and no format attribute | `icedwright-probe-macros` | [semantics.md](semantics.md), [locators.md](locators.md) |
| named tasks | `SaveNote::task(future)` with the wrong output; `resolve::<SaveNote>(..)` and `fail::<SaveNote>(..)` with the wrong type | `icedwright-probe` (task), `icedwright` (resolve, fail) | [effects.md](effects.md) |
| selectors | `sel!` with a syntax error, an unknown role, an unknown attribute, an unclosed quote | `icedwright` (the declarative wrapper users call) | [locators.md](locators.md) |
| chords | `chord!` with an unknown key, a modifier alone, a repeated modifier | `icedwright` | [actions.md](actions.md) |
| messages | `expect_messages().to_contain(..)` with another type; `message!` naming a variant that does not exist | `icedwright` | [assertions.md](assertions.md) |
| `Messages` derive | on a struct; `#[messages(nested)]` on a field without `Messages`; `cover_messages` where the message does not derive it | `icedwright-probe-macros`, `icedwright` | [beyond.md](beyond.md), [harness.md](harness.md) |
| units | adding `Logical` to `Physical`; passing `std::time::Instant` or `std::time::Duration` where the virtual types are expected; building `ScaleFactor` from a bare `f32`; a `HarnessConfig<A>` passed to a harness for program `B` | `icedwright-types`, `icedwright` | [harness.md](harness.md), [snapshots.md](snapshots.md) |
| test macro | a non-fixture parameter in the test, `app` or `config`; an unknown axis key; an unknown or misplaced axis value; an out-of-range scale; a malformed locale; a duplicate combination name; a misspelt named matrix; `retries`; an `async fn` body; a harness or `config` with no `app` | `icedwright-macros` | [beyond.md](beyond.md) |
| fixtures | a non-fixture in `Deps` | `icedwright` | [beyond.md](beyond.md) |
| audits | `allow(Rule::TargetSise, ..)`; an exhaustive `match` on `Rule` without a wildcard; an ignored `Audit::run` report | `icedwright-audit` | [beyond.md](beyond.md) |
| component tests | `Mount::expect_messages().to_contain(..)` with another message type; `on_message` over another type | `icedwright` | [beyond.md](beyond.md) |
| remote | reading a `Request`'s response as another type | `icedwright-protocol` | [remote.md](remote.md) |
| `#[must_use]` | under `#![deny(unused_must_use)]`: `expect(..).to_be_visible();` without `?`; an unused `Handle`, gesture, `HarnessConfig` builder, `Audit`, `Explore`, `Mount`, `AuditReport` | the crate that defines each type | every file |
| probe features | (compile-pass only) an app using `semantic(..)`, `.test_id(Ids::Save)`, `#[derive(Messages)]` and `SaveNote::task(..)` builds with the probe's features off | `icedwright-probe` | [semantics.md](semantics.md), [effects.md](effects.md) |

Adding a compile-time guarantee to any plan file adds its row here and its cases in the same change. The docs check fails when a row names a case with no file, through `gen-docs compile-fail`, which reads every crate's `tests/compile_fail/` ([docs-site.md](docs-site.md)). The protocol version is checked in the run-time handshake between two binaries, not at compile time, and has a unit test in `icedwright-remote` instead of a row here.

Warnings are the other half. The workspace builds with `RUSTFLAGS=-D warnings`, every published crate has `#![deny(missing_docs)]` and `#![warn(clippy::must_use_candidate, clippy::return_self_not_must_use)]` (denied through `-D warnings`), so a new builder method returning `Self` or a new pure getter without `#[must_use]` fails `lint`. `cargo xtask lint-must-use`, run in the `lint` job, also checks that every public type named `*Handle`, `*Builder`, `Expect*`, `*Report` and `*Config` carries `#[must_use]`, since clippy's lints cover functions, not types, and that no `#[must_use]` sits on an impl block, where it does nothing.

## Fixed seeds

Every proptest in the workspace, unit-level and exploration, runs with a seed fixed from its test name, using `icedwright_explore::seeded(name)` ([beyond.md](beyond.md)), which sets `Config::rng_seed` to `RngSeed::Fixed` (`proptest-1.12.0/src/test_runner/config.rs:433`). A property therefore explores the same cases on every run and machine, and a failure is a real bug found once, never a one-in-a-thousand red build. Failures are kept in checked-in regression files. A developer can opt into fresh seeds locally with `ICEDWRIGHT_SEED=random`, which prints the seed it chose; the scheduled job does the same, never gating a merge, and anything it finds is added to a regression file in the fixing change. A test whose point is that a search finds a known fault (a planted panic, a broken model, a shrink to a known minimum) pins its seed with `Explore::seed` or `config_for`, ignoring `ICEDWRIGHT_SEED`, so it passes or fails the same way under every seed; only properties that must hold for every input follow the variable. `cargo xtask lint-seeds`, run in the `lint` job, fails on any `proptest!` block without `#![proptest_config(seeded(..))]` and any `TestRunner` built without `seeded`.

## Unit tests per crate

`icedwright-probe`:

- Each annotation wrapper, run against a recording `Operation`, answers the ask-then-reply exchange through `operation.custom` with the expected annotation before traversing its child, and forwards every other operation call unchanged.
- With no features, `semantic(...)` and `SaveNote::task(...)` are pass-through, and `cargo tree -p icedwright-probe -e normal --no-default-features` lists exactly `iced_core`, `icedwright-types` and the build-time `icedwright-probe-macros`, and nothing from tokio or `iced_runtime` (the `probe-deps` check), because the probe ships in release builds.
- `task_name!(pub SaveNote: ..)` gives `NAME` equal to `module_path!()` joined with the identifier, so two names in different modules never collide.
- With `remote`, the endpoint refuses to start in a release profile unless allowed.

`icedwright-semantics`:

- Each inference rule in [semantics.md](semantics.md) has a fixture view built from real iced widgets, collected through a headless `UserInterface`, and an asserted role, name and state set. A plain `button` asserts a container with no role, so a change in iced's behaviour shows up here first.
- Precedence: an explicit annotation beats an iced-cube annotation beats inference, on the same node.
- Stable paths are unchanged when unrelated siblings are added.
- YAML serialisation round trips, and the output for a fixed tree matches an insta snapshot.

`icedwright-locator` is pure and tested against hand-built trees:

- Each matching rule (role, accessible name, label, text, placeholder, tooltip, test id, scoping, filters, `nth`) against a tree written in the test. A bare `&str` matches the whole text after whitespace normalisation; `TextMatch::contains` and `TextMatch::regex` have their own cases.
- Strictness: two matches return the ambiguity error listing both node paths.
- Suggestions: for every node in a fixture tree, the suggested locator matches that node and only that node.
- Selector parser round trips as a seeded property, `parse(&print(&l)) == Ok(l)` for any generated `Locator`.
- The parser never panics on arbitrary UTF-8, and every error carries a span inside the input (seeded property). A cargo-fuzz target on the same function runs in the scheduled job; any crash it finds becomes a regression case here.

`icedwright-check`, the pure functions over a tree and a frame:

- Actionability decisions from two consecutive layouts and the tree: visible, clipped by a scrollable (needs scroll, with the computed offset), entirely offscreen, covered by an overlay (names the covering node), under an annotated `Role::Scrim`, disabled, and moving between frames (not still).
- Assertion evaluation for each matcher against fixed trees, without a harness, since the remote client reuses it.

`icedwright` (the harness):

- Virtual clock: timers fire at their exact virtual instants, time advances only when every task is idle, `settle` delivers one redraw at the current instant and returns, and redraw events carry the virtual `Instant`.
- Same-instant order: two `tokio::time::sleep` timers registered in order A then B for the same virtual instant, plus a third registered for that instant from inside A's wake-up, record their wake order into a `Vec`, and the test asserts A, B, C. tokio documents no order for this ([harness.md](harness.md) traces today's behaviour to `runtime/time/wheel/level.rs:133` and `wheel/mod.rs:241`), so the test pins it against the exact tokio version in `Cargo.lock`. If a tokio upgrade changes the order, this test fails in the upgrade's pull request, and the harness documents the new order or imposes one, rather than letting traces change silently.
- Blocking work: with `max_blocking_threads(1)` and a zero keep-alive, a `spawn_blocking` counts as pending from the moment it returns, keeps `settle` waiting, and two jobs started by one message complete in spawn order; a blocking job that makes no progress within the hang window fails with the error naming `spawn_blocking` and the two supported patterns.
- A redraw request at a real-clock instant is drawn on the next frame and never counts as pending work.
- Clock leaks: each leak in harness.md's tables produces its documented diagnostic, and a delayed tooltip's trigger never has the pointer resting on it (`CursorLeft` follows the action).
- The hang detector takes its real-time source from `HarnessConfig::real_clock`, mocked with `MockRealClock`. A call that makes steady progress for 60 s of fake real time does not trip it; deliveries from declared external sources do not count as progress; a call that makes no progress (no task polled to completion, no message, no frame) for 120 s of fake real time fails with the hang message. Both run in no real time.
- Matcher retry logic over a fake condition: false three times then true passes at the third frame's virtual time; never true fails at the timeout with the nearest-match text; idle without a declared external source fails at once; with one declared, it waits for the change and, if none comes, fails after the no-progress window naming the sources; the condition is only re-checked after a frame or a task completes, never in a busy loop.
- Single clicks: for each mouse button, no two presses in a test lie within 6 px in window coordinates or relative to the origin of any node containing both; a press that would is moved inside its node where position does not matter, refused on a text box with the double-click explanation, and refused where no free point remains; a double click on a widget that counts with `Click::new` fails with the fixed refusal.
- Task control: held tasks stay pending across `advance`, release in any order, fail with an injected error, and `finish` reports any still held.
- System fakes: clipboard read and write, dropped files, IME preedit and commit, window open and close, each through the fake's handle.
- Trace encoding: a fixed step sequence encodes to a checked-in byte string, so any change to the format is visible in review.

`icedwright-macros`, `icedwright-audit`, `icedwright-explore`, coverage and `Mount`: the unit tests listed under Tests in [beyond.md](beyond.md).

`icedwright-cli`: `coverage merge` over a directory of fixed JSON files produces a checked-in report byte for byte; a file with an unknown `version` is refused with its path.

`icedwright-protocol`: encoding round trips for every request and response type, and checked-in bytes for one message of each, so wire changes are deliberate.

`icedwright-remote` puts every IPC call behind the connection trait [remote.md](remote.md) specifies, mocked as `MockConnection`:

- Framing: a frame split across several reads, two frames in one, an oversized length prefix rejected.
- Orchestration in pure functions over the connection trait, against its mock: handshake happy path, a protocol version mismatch refused in the handshake, a malformed frame, a server error reply, a connection error mid-request, a request that hits its condition timeout, and the skipped paths (an action whose guard already matches sends nothing extra; an `expect` already satisfied sends no long poll).

`icedwright-mcp`: tool handlers over the mocked connection, asserting the JSON result for each tool, the error when the app is gone and the stale-ref error; the JSON-RPC layer against fixed request and response strings, including an unknown method and a malformed request.

`icedwright-macros` and `icedwright-probe-macros`: each macro's pure expansion function against fixed input, the generated code as an insta snapshot, and each rejected input asserted on the `syn::Error`'s message and span, so the trybuild cases only need to prove the error reaches the user.

`xtask`: `determinism` fails when either run produced fewer traces than `cargo nextest list` reports end-to-end tests, including the case of no traces at all; it fails on one changed byte and names the first differing step; `lint-waits`, `lint-seeds` and `lint-must-use` each fail on a planted violation.

## Example apps

Each app is its own package, named `examples-<name>`, with the app in `src/` and its icedwright suite in `tests/`. Those test files are also where the docs site includes its code from ([docs-site.md](docs-site.md)), so an example's tests double as its documentation. All of them except `leaky` are workspace members with `publish = false`.

| App | Contents |
|---|---|
| `counter` | iced's counter with its two buttons annotated as buttons, and a value text |
| `widget-zoo` | built-in iced 0.14 widgets only, behind a page picker. The widgets page has every built-in widget unannotated, plus an open `pick_list`, a zero-delay `tooltip`, a `hover` and a `markdown` block. The forms page has buttons with and without `on_press`, a text input with and without `on_input`, checkbox, toggler, radio, slider and `pick_list`, each plain and once more annotated beside it. The scrolling page has a long list inside a scrollable inside another, one scrollable anchored to the end (a chat log) and a horizontal strip. The clicks page has a `text_input` and a counter button |
| `todo` | plain iced widgets, built either plain or annotated by a constructor flag, so the same app shows what inference gives and what annotations add. A text input with the placeholder "What needs doing?", an Add button and Enter to add, checkbox rows in a scrollable long enough to need scrolling, a Delete button per row with a confirmation, filter buttons, a "Show completed" checkbox, a "Sort" `pick_list` (a menu overlay), a Reload button that starts the task `todo::store::LoadTodos`, saves through the task `todo::store::SaveTodos` to a store trait writing to a `TempDir`, a "Saved" toast that leaves after 3 s, an `Ids` enum deriving `TestId` (`Ids::NewItem`, `Ids::Add`, `Ids::TodoList`), a `Message` deriving `Messages`, Tab wired to `focus_next`, and a layout that wraps at 360px. `tests/first_test.rs` holds the `add` and `fail` sections the first guide includes, and `tests/selectors.rs` covers the selector string syntax end to end |
| `notes` | an annotated app with async work: a `NotesApi` trait (a reqwest implementation, a mockall mock in its own unit tests, and a channel-backed fake for icedwright) whose calls are wrapped as `SaveNote::task(..)` and so on, with the names `notes::api::{ListNotes, OpenNote, SaveNote}` declared by `task_name!`; a `Desktop` trait for opening links and picking files, unit-tested with `MockDesktop`, whose picker is the task `notes::desktop::PickFile`; an `Ids` enum deriving `TestId` (including `Ids::EditorTab`) and a `Message` deriving `Messages`; a Title input with its label to its left, a `text_editor` annotated as a multiline `TextBox` named "Body", a Save button and a 500 ms debounced autosave with `tokio::time::sleep`, an "Unsaved changes" banner above the editor that pushes it down when it appears, an undo stack, a draft restored at boot and written on `CloseRequested`; an offline banner with Retry; a reader built on iced-cube's selectable text, where selecting writes the primary selection and a "Copy link" action writes the standard clipboard; import by hovering and dropping a Markdown file; IME input in the editor; a sidebar that collapses below 600px and a toolbar; a theme that follows the system, and an About window whose theme is fixed; a custom window drag area; the `remote` feature. `tests/autosave.rs` holds the `landing` section and `tests/buttons.rs` the `probe-button` section |
| `windows` | a daemon with a main window, a Preferences window opened by a button and closed from inside, a modal confirmation, per-window titles, a responsive layout, a dark-mode switch, one window whose `theme` returns `None` and one that returns `Some` |
| `cube` | iced-cube with its `icedwright` feature: sidebar, a tree with drag to reorder whose rows load their children lazily through a named task, document tabs, a dropdown menu, a context menu on tree rows whose "Archive" item opens a modal confirmation dialog (with its `Scrim`), popover, tooltip, a "Status" select with three options, command palette, toasts, a field showing a validation error, resizable panes, a virtual list of 500 rows, selectable text with word selection by double click; plus a plain iced dialog built with `stack` and `opaque` and annotated with `Role::Scrim` |
| `motion` | animations driven only by `window::frames()` instants (`iced_runtime-0.14.0/src/window.rs:208`) and `iced_core::Animation`: a panel that slides in over 300 ms, a spinner while a task is held, a toast that leaves after 4 s, dashboard cards with a `canvas` chart that animates in, a clock text updated by `time::every(1 s)`, and an accent colour a child-process test can change |
| `blocking` | one message that starts two `spawn_blocking` reads of different sizes and one `tokio::fs` read, and shows the results in the order they arrive |
| `faults` | planted faults, each behind a flag: a label at `#777777` on white, an icon-only button with no name, a 16px target, two "Delete" buttons in one row, a plain iced button, Tab not wired, a panic after "Add" then "Undo" twice, a hard-coded light theme, and a scrim in a `stack` with no annotation |
| `leaky` | its own Cargo workspace, because it builds iced with `smol` and must not unify iced's `tokio` feature into the main workspace: a thread-fed channel, a 500 ms tooltip, a list whose rows each carry a tooltip with a non-zero delay, an `update` that blocks on a channel |
| `remote-demo` | the binary [remote.md](remote.md) specifies: the `remote` feature, tiny-skia only, two windows, a labelled input, a list and an Add button, an iced-cube dropdown and a shortcut through `keys::subscription()`, a `load` task gated on a Unix socket, a spinner |

Each app's library exposes one entry point, and every plan file and test uses exactly these: `counter::program()`, `widget_zoo::program(Page)`, `todo::program(Box<dyn Store>, Annotations)` where `Annotations` is `Off` or `On`, `notes::program(Box<dyn NotesApi>, Box<dyn Desktop>, PathBuf, Locale)`, `windows::program()`, `cube::program(Box<dyn Library>)`, `motion::program()`, `blocking::program(PathBuf)`, `faults::program(Faults)` where `Faults` is a set of flags, and `remote_demo::program()`. Each returns `impl TestProgram<State = .., Message = ..>`, and each app's `tests/common/mod.rs` has a `harness()` helper built on it.

`examples/recorded` is not an app: it holds the recorder's output as a compiled test crate. `remote-demo` and `notes`' `remote` feature are Unix-only until the Windows transport exists, so the Windows job builds the probe without `remote` and skips both, saying so in its log.

### Which app exercises what

| Feature | Apps |
|---|---|
| inference from built-in widgets, unannotated | `widget-zoo`, `todo` (plain) |
| probe annotations | `counter`, `todo` (annotated), `notes`, `widget-zoo` forms page |
| iced-cube annotations, `owns`, `inert`, typed handles | `cube`, `notes` reader |
| locators, scoping, strictness | `todo`, `notes`, `cube` |
| actions and actionability, auto-scroll, covered targets | `widget-zoo` forms and scrolling, `todo`, `cube`, `faults` (unannotated scrim) |
| single clicks and the multi-click refusal | `widget-zoo` clicks, `cube` selectable text |
| retrying `expect`, `during`, idle | `todo`, `motion` |
| virtual time, debounces, timers, animations | `notes`, `motion`, `todo` toast |
| blocking work | `blocking`, `notes` draft file |
| named tasks and holds | `notes`, `todo`, `motion` spinner |
| routes, `deny_unrouted`, unnamed holds | `notes`, `cube` lazy rows |
| typed test ids | `todo`, `notes`, `cube` |
| `Messages` derive | `todo`, `notes` |
| system fakes (clipboard, files, IME, theme, window drag) | `notes`, `windows` |
| multiple windows | `windows`, `notes` About, `remote-demo` |
| clock leaks and the hang detector | `leaky` |
| semantic snapshots | `todo`, `notes`, `cube`, `widget-zoo` |
| visual snapshots, masks, cross-machine baselines | `notes`, `motion` |
| the run matrix | `notes`, `todo` |
| traces, studio, inspector, recorder | `todo`, `examples/recorded` |
| audits | `faults`, `cube`, `widget-zoo`, `todo` (annotated) |
| exploration and model-based testing | `faults`, `todo` (annotated) |
| coverage | `todo` |
| component tests | `cube` |
| remote driver and MCP | `remote-demo`, `notes` |

Names other plan files used for apps map onto this list, and those files' end-to-end tests run against the app on the right:

| Name used elsewhere | Runs against |
|---|---|
| `forms` | `widget-zoo` forms page; the iced-cube select is in `cube` |
| `scrolling` | `widget-zoo` scrolling page; the 500-row virtual list is in `cube` |
| `clicks` | `widget-zoo` clicks page; the selectable text is in `cube` |
| `editor`, `reader`, `clipboard`, `themes` | `notes` |
| `overlays`, `cube-notes` | `cube` |
| `animation`, `dashboard` | `motion` |
| `multiwindow` | `windows` |

`motion` takes time only from redraw instants because `iced_core::time::Instant` is `web_time::Instant` (`iced_core-0.14.0/src/time.rs`), a real clock that virtual time cannot move. App code that calls `Instant::now()` cannot be intercepted until the upstream clock change lands, so every example's `clippy.toml` carries the same `disallowed-methods` fragment the docs recommend to apps (below).

### Tests against each app

The lists below are this file's. [harness.md](harness.md), [semantics.md](semantics.md), [locators.md](locators.md), [actions.md](actions.md), [assertions.md](assertions.md), [effects.md](effects.md), [snapshots.md](snapshots.md), [tooling.md](tooling.md) and [remote.md](remote.md) add their own against the same apps. No end-to-end test feeds messages back into `update` by hand or computes a click point: `dispatch` is allowed only to seed state before the first action.

Each test runs in the milestone of the latest feature it uses, and the table below is the single list of those tags for every end-to-end test in every plan file. Owning files put the same tag beside each of their tests; a tag missing there or differing from this table is a review failure, and `cargo xtask lint-tags`, run in `lint`, fails when a test function in `examples/*/tests/` has no `// milestone:` comment matching this table. In the per-app lists below, untagged lines are Core.

| File | App | Tests | Milestone |
|---|---|---|---|
| harness.md | `counter` | boot, click, `dispatch`, `state()`, typed `messages()` | Core |
| harness.md | `motion` | `time::every` ticks, sliding panel position in twenty harnesses, toast at 4 s, spinner stepping | Core |
| harness.md | `notes` | debounce at 500 ms, draft restored before the first frame, focused editor under a frame subscription, `tokio::fs` drafts in spawn order | Core |
| harness.md | `widget-zoo` | zero-delay tooltip in twenty harnesses | Core |
| harness.md | `leaky` | `NonTokioTimeBackend`, the foreign-wake diagnostic, the 500 ms tooltip moved off, the hang child process | Core |
| harness.md | `leaky` | declared external source ending in `Hung { cause: ExternalSources }` | Tasks, fakes and iced-cube |
| harness.md | `windows` | `wait_for_window`, scoped handles, focus on close, last-window exit, `resize`, `set_scale_factor`, `set_system_theme` | Tasks, fakes and iced-cube |
| semantics.md | `widget-zoo` | the inference table from the plain pages | Core |
| semantics.md | `todo` | annotated tree YAML, `modal` dialog making the list `inert` | Core |
| semantics.md | `notes` | annotated nodes through layout, the multiline `TextBox` | Core |
| semantics.md | `notes` | harness tree equal to remote tree | Remote and MCP |
| semantics.md | `cube` | `owns`, `inert`, `Scrim`, component locators, `busy` lazy row | Tasks, fakes and iced-cube |
| semantics.md | `faults` | unnamed icon button, unannotated scrim gap | Audits and exploration |
| locators.md | `todo`, `widget-zoo`, `notes` | strictness and scoping, `right_of` and `below`, plain-button hint, `into_role`, `Body` text box | Core |
| locators.md | `cube` | tree item path, `owns` scoping through a context menu, dialog-only eligibility | Tasks, fakes and iced-cube |
| actions.md | `widget-zoo` | forms, scrolling, clicks and annotated pages | Core |
| actions.md | `motion` | stability wait | Core |
| actions.md | `leaky` | `RealClockTooltip`, `CursorLeft` after clicking inside the tooltip, a delayed row tooltip under a resting pointer after a settled turn | Core |
| actions.md | `notes` | clicks in the `text_editor` before and after the "Unsaved changes" banner moves it down | Core |
| actions.md | `cube` | `select_option`, `expand`, `collapse`, `select`, popover cover, scrim | Tasks, fakes and iced-cube |
| actions.md | `notes` | reader copy (also under `ru()`), byte-range selection, IME | Tasks, fakes and iced-cube |
| actions.md | `faults` | `UnannotatedScrim` and `force()` | Audits and exploration |
| assertions.md | `notes` | saving example, debounce through `expect_tasks`, `expect_state` | Core |
| assertions.md | `notes` | `expect_clipboard` after copying | Tasks, fakes and iced-cube |
| assertions.md | `motion`, `widget-zoo` | toast without advancing, `during`, attempt count; value, focus, checked, `StateUnknown`, slider value | Core |
| assertions.md | `cube`, `windows` | `to_be_expanded`, `to_be_selected`; `expect_windows`, `to_have_theme_mode` | Tasks, fakes and iced-cube |
| assertions.md | `leaky` | declared source failing after the no-progress window | Tasks, fakes and iced-cube |
| assertions.md | `faults` | failing-report fixture in a child process | Audits and exploration |
| effects.md | `notes` | hold, type, resolve and the unsaved status | Core |
| effects.md | `notes` | pattern holds and resolve order, `fail` with Retry and `next`, `replace`, `deny_unrouted`, `hold_unnamed`, `pending()`, the channel fake, clipboard, files, IME, links | Tasks, fakes and iced-cube |
| effects.md | `windows`, `leaky` | theme following the system; declared external source | Tasks, fakes and iced-cube |
| snapshots.md | `notes`, `motion`, `todo`, `cube` | matrix screenshots, masks and element screenshots, `to_match_semantic`, caret masking; cross-machine baselines | Visual snapshots and the matrix |
| tooling.md | `notes`, `todo`, `motion` | trace viewer, inspector, recorder, review mode, headed view, studio's own UI | Traces and studio |
| remote.md | `remote-demo` | launch and add, dropdown, shortcut, gated load, client hold, second-window screenshot, second client, MCP session, `HarnessConnection` runs, release-build refusal | Remote and MCP |
| docs-site.md | `todo`, `notes` | `first_test.rs` `add` and `fail`, `autosave.rs` `landing`, `buttons.rs` `probe-button` | Core |
| beyond.md | `notes` | `a_saved_note_says_so` without the matrix | Tasks, fakes and iced-cube |
| beyond.md | `notes` | the matrix test and `matrix-names` | Visual snapshots and the matrix |
| beyond.md | `widget-zoo`, `faults`, `cube`, `todo` | `probe_pointer`, planted faults and exploration, audit and `Mount`, model-based exploration and coverage | Audits and exploration |
| testing.md | `counter`, `widget-zoo`, `todo`, `notes`, `motion`, `blocking`, `leaky` | the untagged lines below | Core |
| testing.md | `windows`, `cube`, `notes` | the lines tagged below | Tasks, fakes and iced-cube |
| testing.md | `notes`, `motion` | the lines tagged below | Visual snapshots and the matrix |
| testing.md | studio | dogfooding, except the coverage view | Traces and studio |
| testing.md | `faults`, `todo`, `cube`, studio | the lines tagged below, and the coverage view | Audits and exploration |
| testing.md | `remote-demo`, display tests | remote, MCP | Remote and MCP |
| testing.md | `cube` | double click selecting a word | Upstream catch-up |

Two entries come from other files and need a change there to fit: the `faults` failing-report fixture would run in Core if assertions.md moved it to `todo`, and the `windows` scale and theme test is Tasks only because roadmap.md ships `set_scale_factor` and `set_system_theme` with multiple windows. Core's tree snapshots compare `insta::assert_snapshot!` against the semantics crate's YAML, which Core ships; the snapshot matchers and visual snapshots come later.

`counter`: clicking Increment twice shows 2; `dispatch(Message::Decrement)` before the first action shows 1; `state()` agrees.

`widget-zoo`:

- The widgets page's tree YAML is the inference table: a plain button appears as a container holding its label text, so `get_by_role(role::Button).name("Save")` fails with a message saying the node has no role and suggesting `get_by_text("Save")` or an annotation.
- On the forms page a disabled button fails actionability as disabled; `fill` on an input without `on_input` fails as not editable; the annotated copy of each control passes the state matchers its plain twin cannot answer.
- On the scrolling page clicking the last row of the inner scrollable scrolls both scrollables; the anchored log stays at its end after an item is added.
- On the clicks page two separate single clicks on one button count as two; a double click on the `text_input` gives the fixed refusal.

`todo`:

- Plain build: adding, completing and filtering items through `get_by_text` and the text input's placeholder; `get_by_role(role::Button)` finds nothing and says why.
- Annotated build: the same flows by role, with test ids from the app's `#[derive(TestId)]` enum; `get_by_role(role::Button).name("Delete")` fails strict with both candidates listed, and scoped to its row it passes.
- Deleting the twelfth item scrolls it into view first: it is not `to_be_in_viewport` before the click and is after.
- Saving holds `SaveTodos` from `HarnessConfig::tasks`; the "Saved" toast appears after `resolve` and leaves after 3 s of virtual time.
- At phone width (a harness built with `size`) the filter row wraps, and the tree YAML per size shows it.
- `tests/selectors.rs`: every selector form in [locators.md](locators.md)'s grammar, written once as `sel!("...")` and once parsed at run time with `"...".parse::<Locator>()?`, finds the same node as its builder equivalent against the annotated build; the selector strings the docs page shows are included from this file.
- [Audits and exploration] Model-based exploration and coverage, as listed in [beyond.md](beyond.md).

`notes`:

- A typed title is saved once 500 ms after typing stops, not before: hold `SaveNote`, advance 499 ms, assert none pending; advance 1 ms, assert one pending.
- Saving shows "Saving" while held and "Saved" after `resolve`; `fail::<SaveNote>(ApiError::Offline)` shows the offline banner and keeps the draft; Retry starts a new `SaveNote`.
- Undo after two edits restores the first; undo past the start does nothing.
- The draft written on close is restored at the next boot before the first frame.
- Below 600px the sidebar collapses, and the tree YAML per size shows it.
- [Tasks, fakes and iced-cube] effects.md's list: routes, `deny_unrouted`, the `Desktop` picker, clipboard, file drop, IME, the About window's fixed theme and the drag area.
- [Visual snapshots and the matrix] A visual snapshot in light and dark at scale 1.0 and 2.0; the matrix test from [beyond.md](beyond.md).

`windows` [Tasks, fakes and iced-cube]: opening Preferences creates a second window and a locator scoped to it finds the dark-mode switch; flipping it changes the window whose `theme` returns `None` and not the other; the modal confirmation blocks clicks on the main window, reported as covered; each window keeps its own focus.

`cube` [Tasks, fakes and iced-cube]:

- Tree drag to reorder moves a node, and the tree's YAML snapshot shows the new order.
- Expanding a lazy row while its load task is held shows the row as busy; releasing the task shows its children.
- The field's validation error is its accessible description, and the field is marked invalid.
- Scrolling the virtual list to row 480 and clicking it works, and only the rows on screen are in the tree.
- A context menu opens on right-click, Escape closes it, and the next click reaches the content behind; its "Archive" item opens the confirmation dialog, and Cancel there is the only eligible button.
- Choosing each of the "Status" select's three options shows it as the selected value.
- Clicking a button under the iced-cube dialog, and under the annotated plain `stack` dialog, fails as inert behind the modal dialog; dismissing it lets the click through.
- Double-clicking a word in the selectable text gave the fixed refusal until `cube-click-clock` was released; [Upstream catch-up] it now selects the word.
- [Audits and exploration] the audit and `Mount` tests from [beyond.md](beyond.md).

`motion`:

- A click on the sliding panel's button waits for the panel to be still before acting.
- Advancing 4 s removes the toast; advancing 3.99 s does not.
- The spinner is visible while its task is held and hidden after `release`.
- [Visual snapshots and the matrix] A visual snapshot taken at exactly 150 ms into the chart animation matches its stored image, with the clock masked.

`blocking`: the two reads and the file read are shown in spawn order in every one of twenty fresh harnesses in one test, and in the determinism job's loaded run.

`faults` [Audits and exploration]: one audit test per planted fault, asserting the rule id and measurement (4.48:1 for the grey label, 16 by 16 for the target); a click under the unannotated scrim fails with the error naming the gap; exploration finds the planted panic and shrinks it to three steps; a dark combination over the hard-coded light theme carries the theme diagnostic.

`leaky`: as listed in [harness.md](harness.md). The hang test runs the hang as a child process with the hang window shortened through the environment variable harness.md names, and waits for the child to exit, which is a condition, bounded at 30 s.

`remote-demo` [Remote and MCP]: as listed in [remote.md](remote.md).

Dogfooding below runs in [Traces and studio], except the coverage view, which runs in [Audits and exploration].

## Dogfooding the studio

`icedwright-studio` is an iced and iced-cube app, so its tests use icedwright like any consumer, from the workspace path:

- Opening a checked-in trace from a `todo` test, scrubbing the timeline to a step, and asserting the step's frame and tree are shown, including the Sort menu overlay and the held `LoadTodos`.
- The inspector: pointing at the Add button in the annotated `todo` suggests `get_by_role(role::Button).name("Add")`, and the suggestion matches that node when run against the trace's tree.
- The recorder: driving the annotated `todo` through the studio produces Rust code, checked with an insta snapshot. The `recorded-output` check copies the snapshot into `examples/recorded/tests/`, then compiles and runs it, so recorder output is always a passing test.
- Coverage view: loading a merged coverage report lists unproduced variants.
- The audit passes on the studio itself, including `Rule::KeyboardReachable`, since it is built from iced-cube controls.

A bug in the harness can break the studio's tests, but the unit and example tests fail first and point at the cause.

## Determinism checks

A trace is the record of a test: steps, virtual instants relative to boot, ids renumbered per harness, trees and frame hashes, with real timings in a separate member the comparison skips ([tooling.md](tooling.md)). icedwright cannot vouch for app types: a message whose `Debug` output iterates a `HashMap` makes its trace non-comparable, and the docs say so.

`cargo xtask determinism`, which the `determinism` job runs on every pull request:

- Runs the end-to-end suite under nextest with `ICEDWRIGHT_TRACE=always` and `ICEDWRIGHT_OUT_DIR=target/icedwright/determinism/a`, one test at a time.
- Runs it again with `ICEDWRIGHT_OUT_DIR=target/icedwright/determinism/b`, twice as many concurrent tests as cores, and `cargo xtask burn` in the background, a small Rust program that keeps every core busy until the run ends.
- Counts the trace files in each run's `traces/` and fails if either has fewer than the end-to-end tests `cargo nextest list` reports, before comparing anything, so a green suite that wrote nothing cannot pass.
- Compares the two directories file by file. On a difference it decodes both traces and prints the first step that differs, with the test name.

nextest runs each test in its own process, so the two runs differ in scheduling and machine load, not in which tests share a thread. Leakage between tests in one process (thread-locals, process-wide statics such as the font system) is covered by the `test` job's extra `cargo test --workspace --lib --doc` run, where libtest puts many unit and doc tests in one process. That run never reaches a visual snapshot, which runs only under nextest ([snapshots.md](snapshots.md)), so a doc example that takes one is included from an `examples/` test rather than written as a doc test. A difference fails the job, and the fix is to find the race, never to exclude the test.

## Lints for time

Sleeps are refused by clippy's `disallowed-methods`, configured in the workspace `clippy.toml` and enforced with `-D warnings`:

```toml
disallowed-methods = [
    { path = "std::thread::sleep", reason = "wait for a condition; see docs/plan/testing.md" },
    { path = "std::thread::park_timeout", reason = "wait for a condition" },
    { path = "tokio::time::sleep", reason = "only on the harness's paused clock" },
    { path = "tokio::time::sleep_until", reason = "only on the harness's paused clock" },
    { path = "std::time::Instant::now", reason = "read the harness clock" },
    { path = "std::time::SystemTime::now", reason = "read the harness clock" },
    { path = "web_time::Instant::now", reason = "read the harness clock" },
    { path = "web_time::SystemTime::now", reason = "read the harness clock" },
]
```

Code that legitimately runs on virtual time (the harness's clock and hang detector, the same-instant pinning test, the debounce in `examples/notes`) uses `#[expect(clippy::disallowed_methods, reason = "...")]` on the smallest item. `cargo xtask lint-waits` lists every such `expect` in the workspace and fails if one appears outside `xtask/allowed-waits.txt`, so the exception cannot spread unnoticed. `examples/leaky` is outside the workspace and plants leaks on purpose. The time entries of this fragment are what the docs recommend apps add to their own `clippy.toml`, since a real-clock read in app logic is otherwise invisible to the harness.

## CI checks

[ci-release.md](ci-release.md) owns the jobs; this is the list of checks this file depends on and the job each runs in.

| Check | What it does | Job |
|---|---|---|
| compile-fail | `cargo test --workspace --test compile_fail`: every crate's `tests/compile_fail/` cases, on the pinned toolchain | `compile-fail` |
| `lint-must-use` | `cargo xtask lint-must-use`: `#[must_use]` on every handle, builder, expectation, report and config type, and never on an impl block | `lint` |
| `lint-seeds` | `cargo xtask lint-seeds`: every proptest built from `seeded` | `lint` |
| `lint-waits` | `cargo xtask lint-waits`: the allowlisted `disallowed_methods` exceptions | `lint` |
| `lint-tags` | `cargo xtask lint-tags`: every end-to-end test carries the milestone tag the tag table gives it | `lint` |
| unit and end-to-end tests | `cargo nextest run --workspace`, then `cargo test --workspace --lib --doc` once for in-process leakage and doc tests; neither runs the compile-fail targets | `test` |
| `leaky` | `cargo nextest run --manifest-path examples/leaky/Cargo.toml` | `test` |
| `matrix-names` | `cargo nextest list` on the `notes` matrix test, compared with a checked-in list | `test` |
| `recorded-output` | copies the recorder snapshot into `examples/recorded` and runs it | `test` |
| determinism | `cargo xtask determinism` as above | `determinism` |
| `probe-deps` | the probe with no features depends on `iced_core`, `icedwright-types` and the build-time `icedwright-probe-macros`, nothing else | `lint` |
| duplicate probe | fails if `cargo tree -d` shows two `icedwright-probe` versions in any example or test | `lint` |
| release symbols | a release build of `counter` contains no `icedwright_probe::remote` symbols | `package` |
| display tests | remote, MCP, headed mode and the studio launch, on weston and Xvfb | `display` |
| docs | the docs check, including generated pages being fresh | `site` |
| fresh seeds, fuzz, Miri | exploration with `ICEDWRIGHT_SEED=random`, the parser fuzz target, Miri on `Named`'s pin projection, all on nightly where needed | `scheduled.yml` |
| Windows | unit and end-to-end tests with the probe built without `remote`; the job log states that `remote` and `remote-demo` are skipped because the transport is Unix-only | `windows.yml` |

## Display tests

The remote driver, the MCP server, headed mode and the studio's launch test open a real winit window. No GPU is assumed: `ICED_BACKEND=tiny-skia`, which iced's renderer reads when choosing a backend (`iced_renderer-0.14.0/src/fallback.rs:278`), keeps the window on the CPU.

The `display` job runs on the ordinary `[self-hosted, sophie]` label, installs weston and Xvfb with apt, and runs as a matrix over the two servers through `scripts/with-display.sh`. With `wayland` the script starts `weston --backend=headless --renderer=pixman` on a private socket, waits for the socket file (bounded at 15 seconds, then prints weston's log and fails), exports `WAYLAND_DISPLAY` and unsets `DISPLAY`. With `x11` it runs under `xvfb-run -a`, which picks a free display number. iced 0.14's winit build has both backends on by default, so both paths a Linux user might take are covered. The same script is how a contributor runs display tests locally.

Display tests run on real time, so every wait is a condition with a generous bound: 30 s from launch to the endpoint accepting a connection, and the remote client's default of 30 s per action and per `expect`, which [remote.md](remote.md) sets. A bound only fires when the thing did not happen.

- Remote: the end-to-end list in [remote.md](remote.md) against `remote-demo`: add an item and see it, choose from the dropdown, press the shortcut, release the gated `load` task, hold `load` from the client; and `notes`' harness tree equal to its remote tree.
- MCP: start `icedwright-mcp` as a child over stdio pointed at `remote-demo`, call `initialize`, list tools, call the snapshot and click tools, and assert the JSON results.
- Headed mode: run a `todo` test headed and assert its trace equals the headless run of the same test byte for byte, except frame hashes (the headed window renders through the compositor's surface) and the real-timing member, which no comparison reads.
- Studio: launch the studio binary on a checked-in trace and see its window title through the remote endpoint.

If a runner image ever stops allowing `sudo apt-get`, the job is switched off with `if: false` and a comment on the job giving that reason, and the Status page says display tests are not running. It never falls back to a GitHub-hosted runner, and a missing display is never treated as a pass.

## Definition of done for a feature

- Unit tests for its logic in its crate, covering the failure paths the plan file lists, with every proptest seeded.
- An end-to-end test against an example app, adding what it needs to the catalogue above and to the nearest existing app rather than writing a new one.
- A display test if the feature crosses a process boundary or opens a window.
- For every mistake its API rejects at compile time, a trybuild compile-fail case and a compile-pass case, with its row in the compile-time table; `#[must_use]` on every new handle, builder, expectation and report type.
- A docs page from the navigation in [docs-site.md](docs-site.md), or a section of one, whose code is included from compiled, tested files in `examples/`, and its mention on the reference page.
- Rustdoc on every public item, with `#![deny(missing_docs)]` in each published crate.
- Clippy clean with `-D warnings` in the default and all-features builds, and no new entry in `xtask/allowed-waits.txt` without a reviewer agreeing.
- The determinism check passes.
- A conventional commit (`feat(locator): ...`, `fix(audit): ...`), so the changelog is generated from history ([ci-release.md](ci-release.md)).

## Docs

- "Contributing": the pyramid, the compile-fail cases and when their `.stderr` files may change, the example apps and what each is for, fixed seeds, running the determinism check and the display tests locally with `scripts/with-display.sh`.
- "Running in CI": the determinism recipe for users' own suites (`ICEDWRIGHT_TRACE=always`, two runs, the trace count, the comparison) and the `disallowed-methods` fragment for apps.
- "What the compiler checks" and reference "Compile errors": the table above, with each case and its `.stderr` included from its crate's `tests/compile_fail/`.
- The Examples pages, one per app in the catalogue, each published in the milestone that first runs its tests.

## Interfaces

- [harness.md](harness.md): `TestProgram`; `HarnessConfig<P>` with `real_clock` and `MockRealClock`; the progress-based hang detector; `max_blocking_threads(1)` with blocking work counted from `spawn_blocking`'s return; clock leaks as diagnostics; the environment-variable table, including `ICEDWRIGHT_OUT_DIR`.
- [tooling.md](tooling.md): `ICEDWRIGHT_TRACE=always`, traces under `<out dir>/traces/`, a deterministic encoding with real timings in a member the comparison skips, and a decoder the determinism xtask calls to print the first differing step.
- [remote.md](remote.md): the connection trait and `MockConnection`, a 30 s default for real-time waits, an endpoint whose readiness can be waited on, and a Unix-only transport for now.
- [semantics.md](semantics.md): a list of inference rules, each testable from one fixture view in `widget-zoo`.
- [actions.md](actions.md) and [assertions.md](assertions.md): their pure evaluation in `icedwright-check`.
- [beyond.md](beyond.md): `icedwright_explore::seeded`.
- Every plan file: its compile-time guarantees, each with a case in its crate's `tests/compile_fail/`, listed so the table above can carry them.
- [docs-site.md](docs-site.md): includes from `examples/*/tests/*.rs` by named region and from `crates/*/tests/compile_fail/`, and `cargo xtask gen-docs`, including `gen-docs compile-fail` reading every crate's directory.
- [ci-release.md](ci-release.md): the jobs in the CI checks table, with `lint-must-use`, `lint-seeds` and `lint-waits` in `lint`, the one `compile-fail` job, and the determinism artefacts uploaded from `target/icedwright/determinism/`.

## As built: `counter`, `widget-zoo`, `todo`, `blocking` and `faults` suites

Where the suites for these five apps depart from the lists above, and why:

- `todo`'s `first_test.rs` finds the plain build's input with `h.get_by_role(role::TextBox)`, not `.name("What needs doing?")`: semantics.md's naming rule 6 leaves an unannotated `text_input` unnamed, and `get_by_placeholder` stops matching once the field has a value, so a handle built on it could not press Enter after `fill`. The plain suite fills through `get_by_placeholder(..).into_role::<role::TextBox>()` and presses Enter with `keyboard()`. The `fail` section expects "Buy bread"; the report has no nearest match, because "Buy milk" is below the 0.6 similarity floor, so the report test in `report.rs` uses "Buy milks" to show the "Closest:" section.
- actions.md's completing-and-deleting example filters rows with `has_text(TextMatch::contains(..))`. A row's text is its title and "Delete", and a bare `&str` is a whole-text match, so `has_text("Water the beans")` finds no row. Other row lookups use `get_by_role(role::ListItem).name(title)`.
- The failing-report fixture for `todo` runs the test binary on an ignored fixture test, guarded by an environment variable, with `ICEDWRIGHT_OUT_DIR` set to a temporary directory, so its screenshot and trace never land in the determinism run's directory. It checks the files exist under that directory rather than `target/icedwright/`.
- Deleting the twelfth item runs in an 800 by 400 window: at the default 1024 by 768 the whole list fits. While the dialog is open the row is inert, so the test cancels, checks the row is now in view, and deletes again.
- `widget-zoo`'s plain disabled button is a `Text` node, which takes any pointer, so a click on it succeeds and the report warns that nothing captured the click; only the annotated twin fails as disabled. `StateUnknown` is checked on the plain twin with `to_be_disabled`.
- `widget-zoo`'s audit test finds only the plain "Enabled" button through the pointer probe. The probe hovers roleless leaf containers, and a plain checkbox is a `Text` node while radio, toggler, slider and pick list report no node at all, so beyond.md's "every plain button, checkbox, radio, toggler, slider and pick list" cannot be met until those widgets report something (upstream.md).
- The zero-delay tooltip test checks that hovering draws pixels outside the trigger's bounds and that the frames of all twenty harnesses are equal, since iced's tooltip overlay reports nothing to the tree.
- `faults`' 16 by 16 "Info" button is measured from the tree and passes `TargetSize` on its spacing, as beyond.md's audit notes say. The forced click under the unannotated scrim shows the swallowed press as a `Captured` status with no message; the report carries no warning for it.
- Left out: `faults`' theme diagnostic for a dark combination over the hard-coded light theme (the harness has no such diagnostic). `faults`' planted panic is also reached by "Add" and "Undo" twice through the UI, beside the exploration tests in `explore.rs`. `todo`'s coverage test lists every `Message` variant as produced except `Sort`, because the `pick_list` menu reports nothing to the tree and `dispatch` may only seed state. The failing-report fixture runs against `todo` only, as assertions.md moved it.
- `icedwright` and `icedwright-locator` gaps the suites met: `has`, `has_not_text`, `visible`, `StateName` and `StateValue` are not re-exported by `icedwright`, so `todo` takes them from `icedwright-locator` as a dev-dependency.

Fixes made in the crates while writing these suites, each with a unit test beside it:

- A wait no longer ends at a widget timer that produced no message and changed no layout, and such a timer no longer stands in for a frame the window was already waiting for. `text_input`'s caret blink falls at an instant taken from the real clock, so before this an `expect` after typing made a different number of attempts from run to run, and its report text differed.
- The "Around it" excerpt in a failure report marked the first line that printed like the node, which in a list of rows with one "Delete" button each was the wrong row.
- An annotated target under an unannotated `opaque` layer in a `stack` was reported as covered by its own ancestor, which in `faults` printed as "covered by window". The action now asks the pointer probe when nothing in the tree explains the cover, and fails with `UnannotatedScrim`.
- The audit's pointer probe flagged a container inside an annotated button, such as an icon, as an unannotated control.

## As built: `notes`, `windows`, `cube`, `motion` and `leaky` suites

Where the suites for these five apps depart from the lists above, and why:

- Milestone tags follow the table above where another plan file disagrees: assertions.md's `notes` debounce test is Core, and harness.md's and effects.md's `windows` scale and theme tests are Tasks, fakes and iced-cube.
- `notes`' `common::harness()` returns the harness together with its fake server, a recording `Desktop` built on `fake::Calls`, and a `TempDir`, and derefs to the harness. Each note row nests a `Link` inside a `ListItem` with the same bounds. Annotations with different roles never merge (semantics.md's `stack-annotations`), so both nodes exist; the suites click `role::ListItem`, which the plan's samples write as `role::Link`. Routed lists in the tests return two notes, which a one-row list no longer needs.
- The debounce through `expect_tasks` uses `.not().during(499 ms)`. Under `not()` a timeout alone passes at once, as in Playwright.
- The status line appearing above the `text_editor` shifts it in its column, and iced matches child state by position, so the editor loses focus when the line first appears. Tests that need a focused editor give the title an edit first, then `focus()` the body. The focused-editor log test has no frame subscription, because the catalogue gives `notes` none.
- The notes fake records a call when the app builds it, not when it is awaited, so a route on `SaveNote` still logs the save; the route test checks the task was `Resolved` instead. beyond.md's `hold_saves` denies only `notes::api::SaveNote`, since `notes::api::*` would also deny the boot's `ListNotes`.
- The draft "restored before the first frame" is checked as arriving at the boot instant and showing in the first tree; `MessageRecord::frame` is the generation, not a frame count.
- `windows`' modal blocks the main window's button as inert behind the dialog, not as covered, because the dialog is annotated `.modal(true)`. `cube`'s archive dialog and its plain dialog both fail as `Inert`, the first because iced-cube's `icedwright` feature reports it modal over its scrim. `cube`'s keyboard audit runs `within` the page, a region the app names after its section, because iced-cube 0.0.23's sidebar takes focus from a press and not from Tab; a separate test expects exactly its four links from `keyboard-reachable`. The selection area counts clicks on the probe's clock but does not declare it, so the app declares `click_clock(ClickClock::Probe)` and a double click selects the word. `motion`'s harnesses use 10 ms frames so 3.99 s falls on a frame, and its toast's 4 s count from the first frame after the click.
- `leaky`'s Help and Delete buttons gained `.tooltip(..)` annotations, because the harness only knows an iced tooltip when it is annotated (harness.md's As built). Its suites need two runs: the default `smol` build for `NonTokioTimeBackend`, and `--features tokio` for the rest.
- Left out, with the reason: `notes`' Ctrl+C copy from the reader, also under `ru()`, because iced-cube 0.0.18's selection area clears its selection on any key press carrying Ctrl, including the Ctrl key's own press, which the harness sends after `ModifiersChanged` as actions.md specifies; `select_text_range`, `owns` through a context menu, `select_option` on the cube select, tab `select` and `text_geometry`, which iced-cube's `icedwright` feature (`cube-feature`) now makes possible but no test uses yet; `notes`' IME `ImeNotEnabled` case, which is covered against the zoo in `crates/icedwright/tests/actions.rs` instead; the trace marking a `replace_with_message`; `notes`' harness tree against its remote tree and `matrix-names`, which need the remote endpoint and a CI check not built; `motion`'s chart snapshot at exactly 150 ms, because `to_match_image` waits for two identical frames; `leaky`'s three declared-external-source tests, because its ticker is a boot task rather than a subscription, and its hang child process, which `crates/icedwright/tests/watchdog.rs` runs with its own app instead, since `leaky` is a separate workspace; asserting a delayed tooltip appears is not refused with an error yet, so those tests assert it never shows.

Fixes made in the crates while writing these suites, each with a unit test beside it:

- `during(..)` was on `expect_messages()` only; every non-widget expectation now takes it, as assertions.md says.
- A message that arrives after its instant's frame was broadcast now asks for the next frame, so animations driven by `window::frames()` keep moving.
- Blocking work could finish inside the runtime round that spawned it, or in a later one, depending on how the OS scheduled the blocking thread, so the generation a result landed in, and whether it came before the instant's frame, changed from run to run. The blocking thread now starts its work only after that round ends, its wakes are delivered at the start of the next turn, and a turn that worked waits for blocking work in flight before the next one starts. A blocking job that waits on an async task to make progress therefore hangs, which harness.md already asks apps to declare as an external source.
- The prelude re-exports the free `get_by_*` locator constructors the plan's samples use.

## As built: the determinism check and the exploration suites

What the determinism check found, and how each was fixed in the library, each with a unit test beside it:

- Trace frames showed the caret of a focused field, whose blink phase comes from iced's real clock. Trace frames are now drawn with the caret kept out as `Caret::Hide` keeps it out of a snapshot: iced's fields get `Unfocused` before the draw and `Focused` after it, inside the same interface, and any other focused field is masked. Unlike `render_with`, no turn runs, so a test behaves the same with tracing on or off.
- Failure messages and message `Debug` text stored in a trace named the run's output directory, either through a failure file's path or through a temporary directory under it (`notes`' picked file). Every path under the output directory, the trace directory or the snapshot output directory is stored as `$ICEDWRIGHT_OUT_DIR/...`. Paths elsewhere, such as a system temporary directory an app chose, are not rewritten, and a test that shows one still makes its trace non-comparable.
- Trees in traces now carry bounds and ids for the studio, and iced's `Id::unique()` numbers come from a process-wide counter, so unique widget ids are renumbered per trace from `#0` in the order first seen.

Departures:

- `icedwright-studio`'s trace viewer and headed tests write a trace with `TraceConfig::out_dir` and look for it there, but `ICEDWRIGHT_OUT_DIR`, which the check sets, overrides the configured directory as tooling.md says, so those tests fail under the check until they find the trace another way. The check stops at the failing run as designed; it is not changed to exclude them.
- Exploration runs every case on a fresh harness, and under `ICEDWRIGHT_TRACE=always` each harness renders and encodes its frames, so the exploration tests take minutes in the check rather than seconds. Only the last harness's trace survives, which is the same on every run because shrinking is seeded.
- `faults`' exploration asserts the three shrunk steps exactly ("Add", then "Undo" twice), and replays the saved case from its regressions file; with the fault off, sixteen cases find nothing. `todo`'s model is a list of distinct titles from a fixed set, with done states and a filter; titles are in the actions, since a driver sees only the action, and it runs 64 cases of up to eight steps against the annotated build.

## Open questions

- Should the in-process levels also run on the Windows runner (`[self-hosted, Windows, X64]`)? Recommend yes for unit and end-to-end tests, as [ci-release.md](ci-release.md) already plans, since tiny-skia and the harness need no display; display tests stay Linux-only.
- Should determinism compare frames by hash or keep whole PNGs? Recommend hashes in the trace and PNGs written only when a difference is found.
- Should cargo-fuzz run at all, given it needs a nightly toolchain? Recommend the scheduled job only, with the seeded proptest property as the gating check, so stable is the only toolchain a pull request needs.
- Should `todo` be two apps, one plain and one annotated? Recommend one app with a constructor flag: the first guide and the inference tests use the plain build, and every test that needs roles uses the annotated build of the same code.
