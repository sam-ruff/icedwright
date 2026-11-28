# Plan review

The plan was written by six authors, each owning some files, and reviewed by agents that wrote none of it. Each round's findings are in `reviews/`. This file records the rulings that settle disputes between files, so that every author fixes to the same decision. A ruling here overrides anything a plan file says until that file is updated to match.

## Round one

Reviews: [feasibility](reviews/round-1-feasibility.md), [coherence](reviews/round-1-coherence.md), [process](reviews/round-1-process.md). All three asked for changes: three blockers and about forty majors between them.

### API shape

- `expect` is a free function that takes a `Handle<'h, P>` by value: `expect(ui.get_by_text("Saved")).to_be_visible()?`. Scoping methods on `Handle` (`get_by_*`, `filter`, `nth`, `first`, `last`) take `self` and return a `Handle`. Actions take `&mut self`, so one handle can be clicked twice. A pure `Locator` is reusable: `ui.locate(&save)` binds it again. Expectations about things that are not widgets are methods on the harness: `ui.expect_state(..)`, `ui.expect_messages()`, `ui.expect_clipboard()`, `ui.expect_tasks()`. assertions.md owns these signatures.
- There is one error type, `icedwright::Error`, a `#[non_exhaustive]` enum wrapping the locator, action, assertion, harness and snapshot errors, and `icedwright::Result<T = ()>`. Tests return `icedwright::Result`. harness.md owns it.
- `Harness<P>` requires `P::Message: Clone + Debug`. The message log keeps the values and their `Debug` text, so message matchers, `Mount` and coverage work on typed messages. harness.md owns it.
- A bare `&str` means the whole text, exactly, after whitespace normalisation, in every API. Substring is `TextMatch::contains(..)`, regex is `TextMatch::regex(..)`. locators.md owns it.
- `get_by_role` takes one argument, a `Role`. The name is always `.name(..)`. The recorder and remote examples follow this.

### Crates and versions

- `icedwright-probe` has its own version line, starting at 0.1.0, outside the workspace lockstep. Its annotation types change only with a minor version bump. iced-cube depends on `icedwright-probe = "0.1"`, so an icedwright release never gives an app two probe copies. The workspace patches `icedwright-probe` to its path with `[patch.crates-io]` so the `cube` example and iced-cube share one copy. CI fails if `cargo tree -d` shows two probe versions in any example or test. ci-release.md and semantics.md own this.
- Two new crates keep tools light. `icedwright-protocol` holds the wire types for the remote endpoint and client and depends on serde alone. `icedwright-check` holds the pure functions over a tree and a frame (actionability, assertion evaluation) and depends on `icedwright-semantics` and `icedwright-locator`. `icedwright-remote` and `icedwright-mcp` depend on these, never on the harness. README owns the crate table; actions.md, assertions.md and remote.md reference it.

- `RawTree`, `WindowInfo` and the other types a live app sends out live in `icedwright-protocol`, with its own geometry types so it needs only serde. Because the probe exposes its types, `icedwright-protocol` shares the probe's own 0.1 version line rather than the workspace lockstep. The probe depends on it under `semantics`, so a featureless probe still depends on `iced_core` alone, and trees cross the wire as typed values rather than opaque JSON. semantics.md and remote.md reference it.
- A new crate, `icedwright-trace`, holds the trace format, `TraceWriter` and `TraceReader`. The harness writes through it and studio reads through it without linking the harness. tooling.md owns it.

### Determinism

The owner's rule stands without exception: no test outcome depends on real time, thread scheduling or machine load.

- Double and triple clicks are refused, with a fixed error, on widgets that count clicks through `iced_core::mouse::Click::new`. They work on widgets that take time from the app. iced-cube components need their own click counter fed by the app's clock; upstream.md lists it. harness.md and upstream.md drop the batched-press exception.
- Separate single clicks. Each widget remembers its own last click (`last_click` in its state), so the 6 px rule is per widget, keyed by node path, and independent of real time: if a new press would land within 6 px of the last press on the same node, the harness moves it at least 6 px inside the node's bounds when the node's role does not care where it is pressed (buttons, checkboxes, list rows). Where position matters (text boxes, selectable text), the press fails with an error explaining that iced would read it as a double click. actions.md owns this.
- Redraw requests at a real-clock instant (the virtual clock runs a day ahead, so the domain is known) are drawn on the next frame and never count as pending work, so the caret blink cannot stop the harness settling. Behaviour that compares real elapsed time inside a widget is refused where it changes the outcome: a tooltip with a non-zero delay fails `hover` with an error pointing at upstream.md; a zero-delay tooltip works. The caret is hidden or masked in snapshots. harness.md and actions.md own this.
- Blocking work. The harness runtime has `max_blocking_threads(1)` and a zero keep-alive. In-flight `spawn_blocking` and `tokio::fs` calls count as pending work, so `settle()` waits for them, and with one thread they finish in spawn order. harness.md owns this.
- Work from threads the harness does not own. Seeing a foreign wake is not an error. An app that feeds the UI from its own threads declares each source (`probe::external(..)` or `HarnessConfig::external_sources`), and while one is declared, `expect` does not fail fast on idle and instead waits for the change. Without a declaration, idle means idle. effects.md and assertions.md own this.
- The watchdog is a hang detector, not a timeout. It fails a step only when nothing has made progress (no task polled to completion, no message, no frame) for 120 seconds of real time, configurable, and its message says the process hung. It never fails a slow but progressing step. The same rule applies to the remote client and display tests, whose real-time waits default to 30 seconds and are condition-based. harness.md owns this.
- Fonts are process-wide in cosmic-text. A test binary declares its font set once (`icedwright::fonts!` in one place), the harness loads exactly that set before the first harness boots, and a harness that asks for a font outside the declared set fails with the same error in every run. snapshots.md owns this.
- Traces are compared byte for byte, so they store virtual instants relative to boot, ids renumbered per harness, and real timings in a separate member that the comparison skips. tooling.md owns this.
- App code that reads `Instant::now()` directly cannot be intercepted. The docs say so plainly, recommend clippy's `disallowed-methods` for apps, and the harness warns when it sees a real-clock instant arrive in a redraw request or a time subscription. harness.md owns this.
- Scrims. Inference cannot detect them (`opaque` reports nothing through `operate`). The covered-widget check uses the per-layer cursor, which catches overlays, and a scrim inside a `stack` needs a `Role::Scrim` annotation, which iced-cube's dialog adds. A click whose target receives no event under an unannotated scrim fails with an error naming the gap. The `faults` example plants this case. actions.md corrects its claim.
- `cursor_seen` is recorded afresh on every frame by the probe root, not carried across view rebuilds. actions.md and semantics.md own this.
- Seeds. Every proptest, in unit tests and in exploration, uses a fixed seed from the test name in CI. A random seed is opt-in locally and printed. beyond.md and testing.md own this.

### Idiomatic Rust and compile-time checking

Owner direction: the API is as idiomatic as Rust allows and pushes every check it can from run time to compile time. A mistake that can be a type error is a type error; a mistake that can only be found at run time gives a precise error value, never a panic. Each owner applies these to their files, and round two has a reviewer for this alone.

- Roles carry capabilities in the type. `get_by_role` takes a role type (`role::Button`, `role::CheckBox`, `role::TextBox`), and the handle is `Handle<'h, P, R>`. `check()` exists only where `R: Checkable`, `fill()` only where `R: Editable`, `select_option()` only where `R: Selectable`, `to_be_checked()` only on checkable handles. Queries that cannot know the role (`get_by_text`, `get_by_test_id`) return `Handle<'h, P, AnyRole>`, narrowed with `.as_role::<role::Button>()`, which is checked when the handle resolves. The capability traits are sealed. The runtime `Role` enum still exists for trees, YAML and selector strings, and each role type maps to one variant.
- Test ids are typed. Apps derive them on an enum (`#[derive(TestId)] enum Ids { Save, Search }`) used both by `.test_id(Ids::Save)` in the view and `get_by_test_id(Ids::Save)` in tests, so a typo does not compile. Plain strings remain for ids built at run time.
- Named tasks are typed. A task name is a type implementing `TaskName { type Output; const NAME: &str; }`, usually from a derive or a small macro. `probe::task::<Save>(future)` requires the future's output to be `Save::Output`, and `ui.tasks().resolve::<Save>(value)`, `.fail::<Save>(..)` and `.replace::<Save>(..)` only accept that type. No `Box<dyn Any>` reaches the public API.
- Selector strings and key chords written as literals are checked at compile time by macros: `sel!("role=button[name=\"Save\"]")` and `chord!(Ctrl + Shift + K)` fail the build on a syntax error, an unknown role or an unknown key. The run-time parsers stay for strings that arrive at run time (the remote protocol, the recorder).
- Messages are typed. Message assertions take values or patterns (`ui.expect_messages().to_contain(Message::Saved)`, `to_match(message!(Message::Opened(_)))`), and coverage gets its full list of variants from `#[derive(icedwright::Messages)]` at compile time rather than from `Debug` text.
- Units are newtypes: `Logical` and `Physical` pixels, `ScaleFactor`, and virtual `Duration` and `Instant` types that cannot be mixed with `std::time::Instant`. The harness's virtual instant is a distinct type, so app code cannot hand a real instant to an API that wants a virtual one.
- `#[must_use]` on every handle, expectation, gesture and builder, so `expect(x).to_be_visible();` without `?` is a warning, and the workspace denies warnings. Builders take `self` and return `Self`. Errors are `thiserror` enums, `#[non_exhaustive]`, one per crate, folded into `icedwright::Error` with `From`.
- The remote protocol is typed per request: `trait Request: Serialize { type Response: DeserializeOwned; const METHOD: &str; }`, so a client cannot read the wrong response type. Protocol versions are a type-level constant checked in the handshake.
- Configuration is typed. `HarnessConfig` is a plain builder with typed fields; environment variables only override a documented few and are parsed once into the same types. Matrix axes are enums (`Theme`, `Size`, `ScaleFactor`, `Locale`), and the macro rejects an unknown axis value at compile time.
- Fixtures declare their type with an associated type, and the test macro checks each parameter's type against a registered fixture at compile time.
- Audit rule ids are an enum, so allowing a rule that does not exist does not compile.
- Standard traits wherever they fit: `Display` for selectors and chords (the round-trip printer), `FromStr` for run-time parsing, `IntoIterator` for `all()`, `From` and `TryFrom` between the typed and runtime role forms, `Debug` on every public type. Follow the owner's preference for `&impl Trait` over named generic parameters where either works.

### Process

- The determinism check runs the suite twice with `ICEDWRIGHT_TRACE=always` and fails if either run produced fewer traces than there are end-to-end tests, before comparing them. testing.md owns this.
- docs-site.md owns the navigation. Every "Docs" section in the plan names only pages in that navigation; docs-site.md adds any page that is genuinely needed. Generated reference pages (roles, key names, audit rules, matchers, upstream status) each have an xtask generator and a freshness check. The docs check covers every public module by default, with exclusions listed explicitly.
- upstream.md defines a stable id for every item, mirrored in `upstream.toml`, and roadmap.md uses only those ids.
- CI gets jobs for the `leaky` example, the sleep lint, the probe dependency check, the duplicate probe check and the remaining checks testing.md names. The Windows job builds the probe without `remote`; the remote transport sits behind a trait, Unix sockets first, Windows named pipes in a later milestone, and the job says why `remote` is skipped.
- icedwright is a generic library for any iced 0.14 application. No plan file targets, ports or depends on a particular consumer. outline-desktop appeared in the brief only to show the pain of `iced_test` today; remove it as a milestone goal, an exit criterion or a source of required features. Where a file used it to illustrate an API, replace it with one of the `examples/` apps.
- The first milestone ships the smallest useful core for any iced app: semantics, locators, the harness with virtual time, actions, `expect`, and their docs. Its exit criterion is that the `examples/` apps' end-to-end tests are written entirely in the public API with no hand-fed messages or computed coordinates. The first guide uses only that milestone's features. Placeholder crates are not part of it.
- Adopting icedwright in an existing app usually needs small production changes (annotations, test ids, a fake behind the app's own network trait). The adoption guide on the docs site explains them generically, since a test suite should not change production code without the app owner deciding to.
- The test macro accepts task rules and fakes that install before boot, through `HarnessConfig`. beyond.md owns this.
- Paths: everything icedwright writes goes under `target/icedwright/` (`traces/`, `snapshots-failed/`, `coverage/`), overridable with `ICEDWRIGHT_OUT_DIR`. `cargo icedwright review` accepts or rejects changed snapshots; tooling.md designs it.
- Citations marked wrong in the feasibility review are corrected by the file's owner.

## Round two

Reviews: [feasibility](reviews/round-2-feasibility.md), [coherence](reviews/round-2-coherence.md), [process](reviews/round-2-process.md), [Rust](reviews/round-2-rust.md). All four asked for changes; most round-one findings were fixed. These rulings settle what remains.

### Shared types

- A new crate, `icedwright-types`, on the probe's 0.1 version line, owns everything more than one crate needs: the runtime `Role` enum, the role marker types and capability traits, `Logical`, `Physical` and `ScaleFactor`, the geometry types, `VirtualInstant` and `VirtualDuration`, `Frame` (RGBA at physical pixels), and the chord grammar with its `FromStr` parser. It depends on nothing but an optional `serde` feature. Every other crate takes these types from it; no type is defined twice. semantics.md owns the role and capability parts, harness.md the time types, snapshots.md `Frame`, actions.md the chord grammar, each written once and referenced elsewhere.
- The featureless probe's run-time dependencies are `iced_core` and `icedwright-types`, plus the `icedwright-probe-macros` proc-macro crate, which runs only at compile time. The probe dependency check in CI allows exactly these.
- `SemanticTree` and the protocol types use `icedwright-types` geometry and owned strings (`Cow<'static, str>` where a literal is common), so they serialise; conversion from `iced_core` types happens once at the collection boundary.

### Role types and capabilities

- One marker trait, `RoleKind`, implemented by every role type and by `AnyRole`. `RoleType: RoleKind` is implemented by concrete roles only. `Handle<'h, P, R: RoleKind = AnyRole>`, `RemoteHandle<'c, R: RoleKind = AnyRole>` and `Locator<R: RoleKind = AnyRole>` use these bounds and no others. `as_role::<R: RoleType>()` exists only on `AnyRole`.
- semantics.md has the single capability table: every role type, its `Role` variant and its capability traits. The capabilities are `Checkable`, `Editable`, `Selectable`, `Expandable`, `RangeValue` (for `set_value`), `Pressable` (for `to_be_pressed` on toggle buttons) and `HasValue` (implemented by every role that has a value, so `to_have_value` is defined once). `click`, `hover`, `focus` and the visibility and text matchers work on every role. actions.md, assertions.md, remote.md and beyond.md use exactly this table, and every method one of them promises is defined in actions.md or assertions.md.
- Gated methods are inherent methods on the generic impl with a method-level `where` clause (`pub fn check(&mut self) -> Result<..> where R: Checkable`), never a bounded impl block. Misuse is then E0277 on the capability trait, which shows its `#[diagnostic::on_unimplemented]` message. Capability traits are sealed.

### Programs, errors and expect

- `TestProgram` is the bound every harness API uses: a trait with `iced_program::Program` as its supertrait, the bounds the harness needs (`Renderer: Headless`, `Message: Clone + Debug + Send + 'static`, `State: 'static`) and a blanket impl. Helpers take `&impl TestProgram` or `Harness<P: TestProgram>`. `HarnessConfig<P>` is written with its parameter everywhere. harness.md owns this.
- `expect` and the other retrying expectations live in the driver crates: `icedwright` returns `icedwright::Result`, and `icedwright-remote` returns its own `Result`. `icedwright-check` holds the pure `Assertion` evaluation and the retry policy, generic over a `Driver` trait with associated `Error`, `Instant` and `Duration` types, and returns its own `CheckError`, which each driver folds in with `From`. assertions.md owns this; remote.md mirrors it.
- `icedwright::Error` implements `std::error::Error`, has `From` for `std::io::Error` and `serde_json::Error`, and offers `Error::other(impl std::error::Error + Send + Sync + 'static)`. No blanket `From`, which would overlap.
- `#[must_use]` goes on types and functions, never on impl blocks.
- Predicates over state take `F: for<'a> Fn(&'a P::State) -> bool`.

### Task names, test ids, messages and macros

- One way to declare a task name: the probe's declarative `task_name!(pub SaveNote: Result<Note, SaveError>)`, written in app code. Its string is built from `module_path!()` and the identifier, so names are unique by construction and no duplicate check is needed. The `TaskName` derive and any `task_names!` variant are dropped, and so is declaring task names in tests. `fail` is typed through a `Fallible` trait implemented for `Result<T, E>`, so `ui.tasks().fail::<SaveNote>(error)` needs no extra turbofish. effects.md owns this.
- `#[derive(Messages)]` is applied in production code without `cfg_attr(test)`: it adds a constant list of variant names and a discriminant index, nothing else, so integration tests in `tests/` can see it. The trait is defined once, in `icedwright-types`.
- Proc macros never emit paths that a user crate cannot resolve. `sel!` and `chord!` are declarative wrappers in `icedwright` and `icedwright-remote` that pass `$crate` to the proc macro in `icedwright-macros`, which emits paths under `$crate::__private`. The probe derives emit `::icedwright_probe::..` and accept `#[icedwright_probe(crate = path)]` for renamed dependencies. `icedwright-macros` depends on `icedwright-types` (chord grammar) and `icedwright-locator` (selector grammar), neither of which depends back. There is one crate name, `icedwright-probe-macros`.

### Determinism

- Blocking work is counted from the moment `spawn_blocking` returns: the count rises in the runtime's `thread_name_fn`, which tokio calls synchronously while spawning the thread, and falls in `on_thread_stop`. With one thread and a zero keep-alive, a thread lives exactly while blocking work is queued or running. harness.md owns this.
- Blocking work stays on one thread. A blocking job that makes no progress within the hang window fails with an error that names `spawn_blocking` and points to the two supported patterns: declare a long-lived worker as an external source, or put it behind the app's own trait and fake it in tests.
- Click separation is geometric and independent of node identity. For each button, no two presses in a test may lie within 6 px of each other in window coordinates or relative to the bounds origin of any node that contains both. The harness moves a press inside its node where position does not matter, and refuses where it does or where no free point remains. This also covers `mouse_area` and other widgets with no annotation. actions.md owns this.
- Delayed tooltips. The harness never leaves the pointer resting over the trigger of a tooltip with a non-zero delay: after any pointer action that ends there, it sends `CursorLeft`. Asserting that such a tooltip appears is refused. A refusal is an error at once and is never retried into a pass.
- Deliveries from declared external sources do not count as progress for the hang detector. A failing `expect` while external sources are declared therefore fails after the no-progress window, with an error naming the sources, instead of waiting for ever. Real-time timeouts on `expect` are not offered, because they depend on load.
- Fonts. A visual result must not depend on test order or on linker behaviour, and plain `#[test]` must keep working. snapshots.md proves from the cosmic-text source in the registry whether loading extra fonts can change the pixels of text that names a bundled family (font fallback is the risk). If it cannot, the font system is the union of every set requested and that is enough. If it can, visual snapshots require a process per test: they run under nextest, which sets `NEXTEST=1`, and fail with a fixed error under plain `cargo test`. The exported-symbol `fonts!` design is dropped either way.

### Process

- roadmap.md uses only upstream ids from upstream.md and includes every id there, among them `widget-id-as-str` and `operation-transform`.
- Each milestone's tests use only features that milestone or an earlier one ships. Named tasks with hold and release move into Core if Core's examples need them; roadmap.md decides and testing.md follows.
- docs-site.md tags every navigation entry with its milestone. The built navigation contains only pages of shipped milestones, and no page links to a page from a later milestone, so the strict build passes at every milestone.
- Compile-fail tests have one home: each crate's `tests/compile_fail/*.rs` and `.stderr`, run by a single `compile_fail` test target per crate, all run by one CI job on the pinned toolchain. The docs include them from those paths. testing.md owns this; ci-release.md and docs-site.md follow.
- `lint-must-use` and `lint-seeds` run in CI.
- The workspace `rust-version` equals the pinned toolchain's version, so `cargo add` resolves the latest crates, and the MSRV job is the pinned toolchain. Moving the toolchain is a deliberate change of its own.
- Owner direction: icedwright must never need a patched iced. No `[patch.crates-io]` entry for an iced crate and no fork dependency appears anywhere, including scheduled CI, so the "pending upstream" job that builds against fork branches is dropped. upstream.md items are proposals only, and the interim behaviour is the shipped behaviour.
- The probe line (`icedwright-probe`, `icedwright-probe-macros`, `icedwright-types`, `icedwright-protocol`) is checked with `cargo-semver-checks` in CI against its last published version, and the release tooling bumps the probe line from conventional commits scoped to those crates. A change without the right bump fails CI. ci-release.md owns this.

## Round three

Reviews: [feasibility](reviews/round-3-feasibility.md), [coherence](reviews/round-3-coherence.md), [process](reviews/round-3-process.md), [Rust](reviews/round-3-rust.md). Coherence approved. The other three found no blockers and a handful of majors, settled here. Every minor in the four reviews is fixed by the owner of the file it names, following the owning file where two disagree.

### Determinism

- Click separation is identity-free in every frame of reference a widget can use. For each press the harness records its offset from the bounds origin of every node that contains it, as those bounds were at that frame. A new press with the same button conflicts with an earlier one if any of its offsets, from any node that contains it now, lies within 6 px of any recorded offset of the earlier press, or if the two lie within 6 px in window or scrollable content coordinates. This covers a `text_editor` that moved between presses (`text_editor.rs:1289` reports positions relative to its own bounds). The move-or-refuse rule is unchanged. actions.md owns this.
- The delayed-tooltip check runs after every settled turn, not only after pointer actions: whenever the pointer rests over the trigger of a tooltip with a non-zero delay, the harness sends `CursorLeft` before the next frame. harness.md and actions.md own this.
- Telling a delayed tooltip from a zero-delay one needs no timing: after a settled turn, any tooltip trigger under the resting pointer whose overlay is not open is treated as delayed and gets `CursorLeft`. A zero-delay tooltip opens in the event that hovered it, so it is open by then and left alone. The rule errs towards moving the pointer, which never makes an outcome depend on time.
- While declared external sources exist, a waiting `expect` has a fixed real-time ceiling equal to the hang window (120 s by default), counted from when the wait began and not reset by anything. It is the owner's "generous timeout that holds under any load", and the failure names the declared sources. assertions.md and harness.md own this.
- The `iced-clock` feature is dropped: nothing in the workspace may depend on an iced API that crates.io iced 0.14 lacks. Every mention of the dropped fork-build job goes too.

### Types

- `Messages` has one definition, in `icedwright-types`, in beyond.md's function form, which the derive can produce for nested enums on stable Rust. harness.md follows it.
- Conversions between iced and icedwright types live in `icedwright-types` behind an optional `iced` feature that depends on `iced_core`, so they are ordinary `From` impls without orphan errors. The probe enables it; the featureless probe already depends on `iced_core`, so its dependency set is unchanged.
- One public way to start a named task: `SaveNote::task(future)`, generated by `task_name!`. effects.md owns it; every other file uses it.
- `Frame::to_png` leaves `icedwright-types`, which stays dependency-free; PNG encoding lives with the snapshot code in `icedwright`. snapshots.md owns it.
- `to_have_level` takes `u16`, as semantics.md does.
- `FormControl` is either added to semantics.md's capability table or replaced by an existing capability; semantics.md decides and assertions.md follows.

### Milestones

- `TraceReader` and the trace format ship in Core with `TraceWriter`, because Core's determinism check reads traces back. Studio stays where it is.
- Each docs page is tagged with the milestone of the earliest feature it documents; pages for named tasks and the trace format are Core pages.
- Every end-to-end test in every plan file carries the milestone of the latest feature it uses. testing.md's table is the single list of those tags, and each owning file adds the tag beside its tests.
- The plain `cargo test` run is `cargo test --workspace --lib` and `cargo test --workspace --doc` as two calls (Cargo refuses to mix `--doc` with other target options), which never reach a visual snapshot. Visual snapshots run only under nextest.

## During implementation

- `as_role` is renamed `into_role` everywhere (`Locator`, `Handle`, `RemoteHandle`, the `Scope` trait, the selector step stays `as-role=`). It consumes its receiver, and the Rust API Guidelines reserve `as_` for borrowing conversions, so the old name needed a silenced `clippy::wrong_self_convention`.
- The probe's pin projection uses `pin-project-lite` instead of a hand-written `unsafe` block, so the workspace's `unsafe_code = "deny"` holds with no exception.

## Agreement

After the round-three fixes and a confirmation pass, all four reviewers approved: [feasibility](reviews/round-3-feasibility.md), [coherence](reviews/round-3-coherence.md), [process](reviews/round-3-process.md) and [Rust](reviews/round-3-rust.md). The minors they left open (duplicate `#[must_use]` that clippy's `double_must_use` reports, harness.md's copy of `Messages` missing `variant_index`, `lint-tags` not yet in the `lint` job) are fixed in the implementation, where the compiler and CI check them. The round-one and round-two reviews cite `_brief.md`, the temporary authoring brief, which was removed once the plan was agreed; its rules now live in `AGENTS.md`.
