# Round 1 review: coherence and public API

This review read `_brief.md`, `README.md` and all fifteen other plan files, and checked every name one file defines against the files that use it. The parts are individually well reasoned, but they do not yet describe one API: the test entry point `expect` has four different shapes across seven files, the error type every test returns is never defined, and the two outline-desktop tests rewritten below do not compile against the signatures as written. There is one blocker, fourteen majors and a list of minors. None needs a redesign; most are a ruling on which file owns a name, followed by edits in the files that use it.

## Rulings on the known disputes

**`Handle` in semantics.md.** Already settled in semantics.md, "Typed handles": the iced-cube structs are `iced_cube::testing::{Component, Tree, Tabs, DocumentTabs, Menu, VirtualList}`, and the text says they are not called `…Handle` because `Handle` is the harness's. actions.md, "Scrolling into view" and its Interfaces, still says `VirtualListHandle::scroll_target`. Ruling: semantics.md wins; actions.md renames to `VirtualList::scroll_target`. harness.md owns `Handle<'h, P>`.

**`expect(&h, ..)` against `&mut`.** assertions.md is right that retrying drives frames and needs `&mut Harness`. `expect(&h, ..)` cannot compile against `expect(harness: &mut Harness<P>, ..)`, and an immutable borrow could not settle or advance anyway. Ruling and the shape to adopt are in the blocker below; assertions.md owns `expect`.

**How unknown states are represented.** semantics.md, "The node", defines `States` with `Option<bool>` for every reported state, `None` meaning no source could say, plus `States::source(StateName) -> StateSource` whose variants include `Unknown`. assertions.md, "Locator matchers", says "`States::disabled` is a plain `bool` that inference leaves `false`" and recovers knownness from `Node::sources`. actions.md's actionability table says "For inferred nodes `disabled` is `false`". Ruling: semantics.md owns `States`, and `Option` is the one representation of knownness. `StateSource` is provenance only and should lose its `Unknown` variant (it duplicates `None`, and two encodings of one fact will drift). `Node::sources: SourceSet` stays for non-state fields such as the `VisibleText` value marking. assertions.md and actions.md are rewritten to read `disabled: None` as unknown.

**Upstream ids.** roadmap.md, Interfaces, assumes the ids `cube-feature`, `clock`, `track-caller`, `overlay-operate`, `role-reports`, `window-simulate`, `cube-keys`, `cube-timeline`, `button-focus` and `accesskit`. upstream.md gives no ids at all, and there is no `upstream.toml` in the repository. docs-site.md, "The Status page and upstream changes", says "`upstream.md` names each entry by `id`" and makes `cargo xtask docs-check` fail on any mismatch, so the plan as written fails its own check. The ten roadmap ids do map one to one onto the ten rows of upstream.md's order table. Ruling: upstream.md owns the ids and adds them to its table and headings, using roadmap.md's spellings; see the major on upstream coverage for the two changes other files ask for that upstream.md never lists.

**Where selectors are resolved.** remote.md, "Wire protocol": "Locator resolution and actionability happen in the client, which has the tree", with guarded concrete input sent to the app. locators.md's Interfaces says only "The remote protocol carries locators as selector strings". Ruling: client-side resolution is the only option the dependency graph allows, because `icedwright-locator` depends on `icedwright-semantics`, which depends on the probe, so the probe cannot link the locator crate. remote.md wins. locators.md changes its line to "the remote client resolves locators; selector strings cross the wire only in the MCP `expect` tool, traces and recorder output".

## The crate dependency graph

Drawn from every file's stated dependencies, with features in brackets:

```text
icedwright-probe            iced_core
  [semantics]               + (serde, once RawTree crosses the wire)
  [control]                 + iced_runtime
  [remote]                  + iced_program, iced_winit, serde, serde_json, rustix,
                              futures, x11rb, reis, ashpd   (remote.md)
icedwright-semantics        probe[semantics], iced_core, iced_runtime (collect takes a UserInterface), a YAML crate
icedwright-locator          semantics, regex, strsim, iced_core, syn [codegen]
icedwright                  probe[semantics, control], semantics, locator, iced, iced_futures,
                            iced_graphics, tokio[test-util], insta, zip, miniz_oxide, blake3,
                            similar, saphyr, winnow, fontdb, ttf-parser, bundled fonts, macros
icedwright-macros           syn, quote, proc-macro2
icedwright-audit            icedwright, semantics, locator
icedwright-explore          icedwright, proptest
icedwright-remote           probe (wire types), semantics, locator, icedwright (see below), tokio
icedwright-mcp              remote, rmcp or hand-written JSON-RPC
icedwright-studio           icedwright, remote, iced, iced-cube
icedwright-cli              audit, explore, icedwright (coverage), launches studio
iced-cube [icedwright]      probe[semantics], locator
iced-cube [icedwright-remote]  probe[remote]
```

It is acyclic at the crate level: iced-cube's feature reaches only probe, semantics and locator, and studio depends on iced-cube without anything depending back on studio. `icedwright-probe` with no features does depend on `iced_core` alone. I checked each item the featureless probe exposes: `Semantic` and `report` use `iced_core::Element`, `Widget`, `Operation` and `text::IntoFragment`; `Named<F>` uses only `std::future::Future` with a hand-written projection (effects.md, "What identity in production means"); `Key::unique` is an atomic. Two things threaten it. harness.md, "Boot", says "`icedwright_probe::time` reads `tokio::time::Instant::now()`", which would put tokio in the probe; its own Interfaces section has the right design, a hidden `time::install(fn() -> Instant, fn() -> SystemTime)` that the harness fills, so "Boot" should say that. And semantics.md's open question recommends `icedwright_probe::widget::button(...)`, which needs `iced_widget`; it must sit behind `semantics` or it breaks the claim.

The graph is acyclic, but it has two problems, one a blocker and one a major, set out below. The blocker is two copies of the probe; the major is the tooling crates pulling in the whole harness.

## The two outline-desktop tests in the plan's API

These are written against the signatures as the owning files define them: `expect` from assertions.md, `Handle` from harness.md and actions.md, tasks from effects.md, the `harness(name)` helper from harness.md, "outline-desktop without `click_through`".

```rust
use icedwright::prelude::*;
use outline_desktop::app::{Message, Section};

#[test]
fn a_collection_shows_its_tree_and_the_breadcrumb_leads_back() -> icedwright::Result<()> {
    let mut h = harness("collection")?; // 1600 by 900, routes api.home, api.tree, api.document
    h.tasks().route("api.document", |_| {
        Ok::<_, ApiError>(Document {
            parent_document_id: Some("garden".into()),
            ..document("seeds", "Seed list", "- Garlic")
        })
    });

    h.get_by_role(Role::Navigation)
        .get_by_role(Role::Link)
        .name(exact("Household"))
        .click()?;
    expect(&mut h, get_by_role(Role::Tree).get_by_role(Role::TreeItem).name(exact("Garden plan")))
        .to_be_visible()?;

    h.dispatch(Message::Show(Section::Search))?;
    h.dispatch(Message::OpenDocument("seeds".into()))?;

    let mark = h.mark();
    h.get_by_role(Role::Navigation)
        .name("Breadcrumb")
        .get_by_role(Role::Link)
        .name(exact("Garden plan"))
        .click()?;
    expect(&mut h, messages().since(mark))
        .to_contain(|m| matches!(m, Message::OpenDocument(id) if id == "garden"))?;
    Ok(())
}

#[test]
fn text_selected_while_reading_is_copied_with_ctrl_c() -> icedwright::Result<()> {
    let mut h = harness("select")?;
    h.dispatch(Message::OpenDocument("garden".into()))?; // the api.document route answers

    h.get_by_text("Dig the beds.").select_text()?;
    expect(&mut h, clipboard()).to_have_primary_text("Dig the beds.")?;

    h.keyboard().press("ControlOrMeta+C")?;
    expect(&mut h, clipboard()).to_have_text("Dig the beds.")?;
    Ok(())
}
```

They read well, and they remove every hand-fed `update`, the `visible_bounds()` arithmetic and the raw `KeyPressed`. But they compile in principle only after five fixes, each a finding below:

- `h.get_by_role(..).get_by_role(..)`: `Handle` "mirrors every builder method" (locators.md, "API"), and `Locator`'s scoping methods take `&self`. A `Handle` holding `&'h mut Harness` cannot hand out a second `Handle<'h, P>` from `&self`, so the mirrored methods must take `self`. No file says so.
- `expect(&mut h, ..)` is assertions.md's form; harness.md, effects.md, remote.md and tooling.md use `expect(&h, ..)`, and locators.md, beyond.md and docs-site.md use `expect(handle)`. Only one can exist.
- `?` on `ActionError`, `ExpectError` and `Error` into `icedwright::Result<()>` needs `From` impls into a type no file defines.
- `messages().to_contain(|m: &Message| ..)` needs the harness to keep typed messages. tooling.md defines `MessageRecord` as `{ at, debug: String, source }`, and harness.md's `messages() -> &[MessageRecord]` uses that name, so the predicate has nothing typed to look at.
- `.name("Breadcrumb")` assumes iced-cube's breadcrumb names its `Navigation` node. semantics.md's component table says only "`Navigation` containing `List` of `Link`".

Two smaller points surfaced while writing them. harness.md's helper calls `t.deny_unrouted("api.*")` and routes only home, tree and document, but outline-desktop's boot also fetches stars, trash and notifications (the six messages `signed_in` feeds today, `tests/ui.rs:31` to `53`), so every test built from that helper fails at boot with `Error::Unrouted`. And outline's `run()` calls `iced_cube::theme::set_font(FONT)`, a process global, before building the application (`src/lib.rs`), so the `program(store)` split harness.md proposes has to move that call into `program` or every harnessed test renders with the wrong default font.

## Blocker

### Two copies of `icedwright-probe` in icedwright's own workspace and in users' graphs

Files: semantics.md ("How an annotation travels"), upstream.md ("The `icedwright` feature and clock injection"), ci-release.md ("Versioning"), roadmap.md ("Outline port").

Evidence: semantics.md warns that "Two versions of `icedwright-probe` in one dependency graph produce two different `Annotation` types, and the downcast silently misses the other one", and prescribes "icedwright depends on the probe with an exact version requirement, iced-cube with a caret requirement on the same minor". ci-release.md keeps every crate at 0.0.x until a deliberate change, and roadmap.md delays 0.1.0 to the end of Audits and exploration. On 0.0.x a caret requirement pins the patch (`^0.0.1` means `>=0.0.1, <0.0.2`), so each icedwright release leaves the published iced-cube requiring the previous probe, and an app with both gets two probes and no component annotations, with only a warning. Inside the icedwright workspace it is worse: `examples/cube` and `icedwright-studio` take iced-cube from crates.io, which takes the probe from crates.io, while the workspace's own crates use the path copy. Cargo treats those as different packages, so the `cube` example's annotations vanish in milestone one, and with them every test roadmap.md lists for `cube`.

Fix, owned by ci-release.md with a line in semantics.md: the workspace root carries `[patch.crates-io] icedwright-probe = { path = "crates/icedwright-probe" }` (and the same for `icedwright-locator` and `icedwright-semantics`), plus a `cargo tree -d -i icedwright-probe` check in the lint job that fails on a second copy. For users, iced-cube's requirement must be `>=0.0.1, <0.1` or the probe must reach 0.1.0 before iced-cube's feature ships; ci-release.md should pick one and say so. The harness's "no component annotations" warning becomes an error naming both probe versions.

## Majors

### `expect` has four shapes, and `Handle` receivers are unspecified

Files: assertions.md (owner), harness.md, effects.md, actions.md, locators.md, beyond.md, tooling.md, remote.md, docs-site.md, snapshots.md.

Evidence: assertions.md defines `expect(harness: &mut Harness<P>, subject: S)` and `Handle::expect(self)`. harness.md, "Public API", and effects.md use `expect(&h, get_by_role(..))`. actions.md uses `expect(&mut h, ..)`. locators.md, beyond.md and docs-site.md's include sample use `expect(h.get_by_text(..))`, a one-argument form assertions.md does not define. locators.md also writes `expect(h.messages())` and `expect(h.clipboard())`, where `h.clipboard()` is `&mut FakeClipboard` (effects.md), not a subject. remote.md writes `expect(&app, ..)` and says `RemoteApp` "implements its `Driver` trait, so the matchers and the retry loop are the same code", but `expect` takes a concrete `&mut Harness<P>`, so implementing `Driver` does not make `expect(&app, ..)` type-check, and `Expect<'h, P, S>` needs a `Program` type for message subjects that a remote app does not have.

Separately, `Handle`'s mirrored builder methods have no stated receiver (see the outline tests above), and every action takes `self`, so a `Handle` cannot be reused for two actions, and nothing can call `expect(&mut h, ..)` while one is alive. Playwright users keep `const row = page.getByRole(..)` and call it repeatedly; here they must keep a pure `Locator` and rebind with `h.locator(&row)` each time. That works, but no file says it is the intended pattern.

Fix, in assertions.md: make the Playwright shape the primary one. `expect(subject: impl Expectable)`, where `Handle<'h, P>` and `RemoteHandle<'c>` implement `Expectable` (so `expect(h.get_by_text("Saved")).to_be_visible()` and `expect(app.get_by_text("Saved"))` are the same text, which the recorder relies on), and `h.expect(messages())`, `h.expect(clipboard())` and `h.expect(tasks())` as methods for the non-UI subjects. Drop the two-argument function. harness.md states that `Handle`'s builder methods take `self`; actions.md states that actions take `self` and that the reuse pattern is a stored `Locator`. Every example in the other nine files is updated to match.

### No top-level error type, so `?` in tests is undefined

Files: harness.md (owner), actions.md, assertions.md, snapshots.md, beyond.md, effects.md, locators.md.

Evidence: tests return `icedwright::Result<()>` (harness.md, locators.md, docs-site.md) or bare `icedwright::Result` (actions.md, assertions.md, beyond.md, tooling.md). Inside them `?` is applied to `Result<ActionReport, ActionError>` (actions.md), `Result<(), ExpectError>` (assertions.md), `Result<Frame, ActionError>` and `SnapshotError` (snapshots.md), `Result<AuditReport, AuditFailure>` (beyond.md), the harness's own `Result<T>` with `Error` (harness.md), and `ResolveError` (locators.md). beyond.md's generated test returns `Result<(), icedwright::Failure>`. No file defines `icedwright::Result`, whether it has a default type parameter, what `Failure` is, or the `From` conversions. `ActionError::Harness(Error)` wraps the harness error, while `Harness::finish(self) -> Result<()>` is said to return `ExpectError::Soft(..)` (assertions.md, "Soft assertions"), which is a different type. `Error::ClockLeak` appears both as a harness `Error` and as `SnapshotError::ClockLeak` (upstream.md against snapshots.md).

Fix, in harness.md: `pub type Result<T = (), E = Error> = std::result::Result<T, E>`, and one `icedwright::Error` enum with variants `Harness(..)`, `Action(ActionError)`, `Expect(ExpectError)`, `Locator(ResolveError)`, `Snapshot(SnapshotError)` and `Other(Box<dyn std::error::Error + Send + Sync>)` (the last for `AuditFailure` and user errors, so `icedwright-audit` needs no variant in the core crate), each with `From`. Its `Debug` prints the report, as assertions.md requires. `Failure` in beyond.md becomes this `Error`. assertions.md keeps ownership of how each variant prints.

### Typed messages are promised but only `Debug` text is stored

Files: harness.md (owner), tooling.md, assertions.md, beyond.md.

Evidence: assertions.md's `Expect<Messages>::to_contain(impl Fn(&P::Message) -> bool)` and beyond.md's `Mount::messages() -> Vec<&Message>` and coverage ("The harness already keeps every message it applied in `messages()`") need the messages themselves. harness.md's `messages() -> &[MessageRecord]` uses tooling.md's `MessageRecord { at: Duration, debug: String, source: MessageSource }`. `update` takes the message by value, and harness.md's bounds are `P::Message: Debug` only, so nothing typed survives. outline-desktop's `Message` is `Clone` (`src/app/mod.rs:449`), so a `Clone` bound is acceptable for the main consumer.

Fix, in harness.md: `MessageRecord<M> { message: M, debug: String, at: Instant, origin: Origin, frame: u64 }`, kept when `P::Message: Clone`, which becomes a stated bound on `Harness`. tooling.md renames its serialised form `TraceMessage`, holding only the `Debug` text, so the two cannot be confused.

### A plain string means two different things

Files: locators.md (owner), assertions.md.

Evidence: locators.md, "Text matching": `From<&str> for TextMatch` is "substring, case-insensitive, whitespace normalised", as in Playwright's `getByText`. assertions.md, "Locator matchers": "a `&str` matches exactly after collapsing whitespace", which is Playwright's `toHaveText` rule, and also says `exact("..")` "skips normalisation", where locators.md says `exact` normalises. Both go through the same `impl Into<TextMatch>`, so one of them is wrong in code. Playwright does use different defaults for the two, so the assertions behaviour is the one a Playwright user expects from `to_have_text`.

Fix, in locators.md: `From<&str>` produces `Pattern::Default(String)`, a value whose meaning the consumer chooses. Locator queries and `has_text` read it as case-insensitive substring; `to_have_text` and `to_have_value` read it as whole and case-sensitive after normalisation; `to_contain_text` as substring. `exact` normalises whitespace everywhere. assertions.md replaces its sentence with a table of these three readings.

### Multi-click: batched in one file, refused in another

Files: actions.md (owner), upstream.md, harness.md, roadmap.md.

Evidence: actions.md, "Click counting and the real clock", refuses double and triple clicks on widgets that call `Click::new` with `ActionError::Unsupported(RealClockClickCount)`, because "no batch can rule out a stall longer than 300 ms". upstream.md, "Replaceable clock", keeps the batch and fails it with `ClockLeak` if it took 300 ms, admitting "That result depends on the machine in principle", and its open questions recommend keeping the batch. harness.md's clock table says "multi-clicks go in one `update` batch". roadmap.md's Upstream catch-up deletes "the batched multi-click". A result that depends on machine speed breaks the brief's rule that tests never depend on timing.

Fix: actions.md's refusal is the design. upstream.md and harness.md are rewritten to match, and roadmap.md's catch-up deletes `RealClockClickCount` instead. The `iced-clock` feature both files lean on has no owner (see minors).

### The idle fast-fail needs knowledge the harness says it lacks

Files: assertions.md, harness.md (owner of the mechanism), testing.md.

Evidence: assertions.md, "Retry semantics", step three: "If there is none and no tokio timer is pending, the app is idle ... fail at once". harness.md, "Virtual time": "`next_wake_up` only knows the harness's own deadlines (redraws and frame boundaries) and tokio does not expose its timer queue". testing.md makes "an idle app fails at once rather than spending its timeout" a unit test. Without the timer queue, an app with a pending `tokio::time::sleep` looks idle, and an assertion that would pass after the sleep fails early.

Fix, in harness.md: define idle as "advancing to the deadline woke no task", which costs no real time on a paused clock, or wrap app timers so the harness can see them (the executor already instruments every spawned future, so it can record a pending `Sleep` registration only if tokio exposes one, which it does not). The first is simple and correct; assertions.md then reports "idle until the deadline" instead of failing before it, and testing.md's unit test changes to that.

### The tooling crates link the whole harness

Files: remote.md, actions.md, assertions.md, studio in tooling.md, README.md.

Evidence: remote.md wants the client to reuse `actionability::check`, `Assertion::evaluate`, `retry`, `Driver`, `parse_chord`, `KeyboardLayout`, `Gesture` and `Frame`; actions.md and assertions.md put all of these in the `icedwright` crate (`pub mod actionability`, `icedwright::input::chord`), and snapshots.md puts `Frame` and `diff` there. `HarnessConnection` lives in `icedwright-remote` and needs `Harness`. So `icedwright-remote`, and through it `icedwright-mcp`, link `icedwright` with tokio's test-util, tiny-skia, insta, zip and the bundled fonts. In the other direction, `icedwright-remote` needs the wire types (`Request`, `Notification`, `Guard`) that the probe's `dispatch` also uses, and the only crate both can see is the probe with `remote`, which brings in `iced_winit`, `x11rb`, `reis` and `ashpd`. remote.md's `Notification::Task { change: TaskChange }` uses tooling.md's `TaskChange`, which lives in `icedwright`, a crate the probe cannot depend on.

Fix: a small crate, `icedwright-core` (or modules of `icedwright-locator`, if a twelfth crate is unwelcome), holding the pure parts: actionability, `Assertion` and `Evaluation`, `retry` and its `Driver`, chords, layouts, `Gesture`, `Frame` and `diff`. `icedwright` re-exports them. The wire types move to a `wire` feature of the probe that adds serde and nothing else, with `TaskChange` redefined there. `HarnessConnection` goes behind a `harness` feature of `icedwright-remote`, on only in dev-dependencies and studio's tests. OS keyboard input becomes its own probe feature, `os-keyboard`, so `remote` alone does not pull in D-Bus. README.md's crate table is updated; remote.md owns the wire feature.

### The test macro cannot install pre-boot task rules

Files: beyond.md (owner of the macro), effects.md, harness.md.

Evidence: effects.md, "In the test": `HarnessBuilder::tasks` exists because "boot tasks start before a test can call `h.tasks()`". beyond.md's expansion builds the harness with `Harness::with_config(program, env.apply(HarnessConfig::default()))`, and `HarnessConfig` has no field for task rules, observers, trace settings (tooling.md adds `trace` to it) or `system_fonts`. So a macro test of outline-desktop, whose boot starts its API calls, cannot route or hold them, and `deny_unrouted` cannot be set before boot.

Fix, in beyond.md: the `app = ...` function returns a `HarnessBuilder<P>` instead of a bare program (`Harness::builder(program).tasks(..)`), and the macro applies `Environment` to the builder. harness.md lists every builder setting and says which also live in `HarnessConfig`.

### Recorder output and two plan files use a `get_by_role` that does not exist

Files: tooling.md, remote.md, snapshots.md, locators.md (owner).

Evidence: tooling.md's examples and recorder output use `h.get_by_role(Role::Button, "Trash")` and `get_by_role(Role::Dialog, "Move").get_by_role(Role::Button, "Move")`; remote.md defines `RemoteApp::get_by_role(&mut self, role: Role, name: impl Into<TextMatch>)` and claims "The method names, arguments and error messages match the harness". locators.md's constructor is `get_by_role(role: Role)` with `.name(..)`. tooling.md and snapshots.md also write the recorder's test as `fn recorded(h: &mut Harness<App>)`, but `Harness` is generic over the program, and `App` is the state; beyond.md correctly uses `&mut Harness<impl iced::Program<..>>`. tooling.md says recorder snapshots are "compiled as part of the test suite", so as specified the recorder's own tests fail.

Fix: locators.md's one-argument form stands. tooling.md's examples and emission rules, and remote.md's `RemoteApp` methods, follow it; `RemoteApp` mirrors `Harness` method for method, including `tasks().hold(..) -> RuleId` and `next`, where remote.md currently returns a handle with `.release()`. Recorder output uses beyond.md's argument-position `impl Trait`.

### Docs page names do not match the nav, and the docs check would fail

Files: docs-site.md (owner), every file's Docs section, roadmap.md.

Evidence: docs-site.md says pages not in `nav` fail the check and every part must use its nav names. The per-file Docs sections name about thirty pages that are not in the nav table: semantics.md's "The semantic tree", "Testing iced-cube apps" and "What iced widgets report"; locators.md's "Locating widgets", "Selector syntax", "Text matching", "Migrating from iced_test" (the nav has "Finding widgets", "Selectors", "Coming from iced_test"); actions.md's "Actions", "Actionability", "Keyboard, text and IME", "Clicks and the real clock", "Key names"; assertions.md's "Reading a failure", "Custom matchers", "Matchers"; snapshots.md's "Semantic snapshots", "Visual snapshots", "Fonts and determinism", "Snapshot YAML"; effects.md's "Controlling tasks", "Faking system services", "Mocks, fakes and named tasks"; tooling.md's "Traces", "Studio", "Picking locators", "Headed mode"; remote.md's "Testing a running app" and "Security of the remote endpoint"; harness.md's "Multiple windows" and "Sizes, scale factors and themes", which roadmap.md names but the nav lacks.

Fix: docs-site.md's nav table is the single list. Either each guide in it gains sections named after the per-file pages, or the extra pages are added to the table. Each plan file's Docs section then names a nav entry and, where needed, the section within it.

### upstream.md does not list every change other files ask for

Files: upstream.md (owner), semantics.md, actions.md, docs-site.md.

Evidence: semantics.md, "The node", says "`upstream.md` asks for an `Id::as_str`", and its gaps section lists "`widget::Id::as_str`" among the upstream changes; upstream.md has no such entry. actions.md's open questions "ask upstream for transformations in `Operation::container` alongside the clock change"; upstream.md has nothing on it. semantics.md also says checkbox, toggler, radio and slider expose state "through a new `Operation` method", where upstream.md's change is a marker type through `custom` and its open question recommends against a new method. docs-site.md's sample `upstream.toml` entry for `clock` says "combo_box timing is refused with an error", where upstream.md says `combo_box` "needs nothing".

Fix: upstream.md adds `widget-id-as-str` and `operation-transform` with interim behaviour (the `Debug` parse; nudging by the declared scale), and gives every entry its id; semantics.md's sentence is changed to the marker type; docs-site.md's sample uses upstream.md's wording.

### YAML API: one owner, three different assumptions

Files: semantics.md (owner), snapshots.md, tooling.md, remote.md, assertions.md.

Evidence: semantics.md, "YAML", says "`yaml::write` is the only name ... there is no `SemanticTree::to_yaml`", with `YamlOptions { bounds, ids, depth, per_theme, refs }`. snapshots.md's Interfaces assume `SemanticTree::to_yaml(&self, &YamlOptions)`, `from_yaml` and `YamlOptions::root`, and its `SnapshotOptions` comment lists fields `include_ignored`, `include_bounds` and `mask_props`, none of which semantics.md has; it also puts `per_theme` in both structs. tooling.md and remote.md also assume `to_yaml` and `from_yaml`.

Fix: the three files switch to `yaml::write(tree, root, &options)` and `yaml::read`. semantics.md adds `include_ignored` and `mask_props` if snapshots need them, renames `bounds` to `include_bounds` or the reverse, and removes `per_theme`, which is a snapshot naming concern and belongs only in `SnapshotOptions`.

### Trace, screenshot and CLI paths disagree

Files: tooling.md (owner of traces), snapshots.md (owner of screenshots), assertions.md, roadmap.md, README.md.

Evidence: tooling.md writes `target/icedwright/traces/<crate>/<module path>/<test name>.iwtrace` and prints `cargo icedwright trace <path>`. assertions.md's failure report prints `target/icedwright/ui/<test>/trace.icedtrace` and `cargo icedwright show-trace`. roadmap.md says `cargo icedwright trace open`. assertions.md writes failure screenshots to `target/icedwright/ui/<test>/expect-N.png`, snapshots.md writes diffs to `target/icedwright/<test binary>/<test name>/<name>@<variant>/`. snapshots.md and tooling.md rely on `cargo icedwright review`, which README.md's `icedwright-cli` row ("merging coverage files, opening traces in studio, listing audit rules") does not include and no file designs.

Fix: tooling.md's path and extension stand; the CLI is `cargo icedwright trace open <path>`, `review`, `coverage merge` and `audit rules`, listed once in README.md's crate table with an owning file each (`review` belongs in snapshots.md, which needs a short design for it: what it lists, how accept writes the baseline). Failure screenshots go under the same per-test directory as the trace.

### Milestone one is larger than its exit criterion needs

Files: roadmap.md (owner), ci-release.md, actions.md, semantics.md.

Evidence: Outline port ships "every `get_by_*`, scoping, filters, strictness, the selector syntax and suggestions", the iced-cube feature across the whole component table in semantics.md (twenty-five rows, including `calendar`, `data_table` and `command_palette`), five keyboard layouts generated from XKB (`uk`, `us`, `de`, `fr`, `ru`), the IME device, layout relations, soft assertions and custom matchers, `to_rust` codegen, and the "first hand publish of each crate at 0.0.x". ci-release.md's `publish.mjs` "stops before uploading anything if a publishable crate does not exist on crates.io at all", so milestone one has to hand-publish placeholder `icedwright-studio`, `icedwright-mcp`, `icedwright-remote`, `icedwright-audit` and `icedwright-explore` crates before the release job works. None of these is needed for the exit criterion, which is outline-desktop's `tests/ui.rs` ported.

Fix, in roadmap.md: Outline port ships the iced-cube annotations outline-desktop renders (sidebar, tree, document tabs, breadcrumb, selection area and selectable text, dropdown and context menu, dialog, toast, tooltip, button and input), the `uk` and `us` layouts, and the locator features its tests use. Layout relations, the other layouts, the IME device, `codegen`, soft assertions and custom matchers move to Pictures and windows. Crates not yet built set `publish = false` until their milestone, and ci-release.md says that is how a crate joins the release.

## Minors

Each is a rename or a missing line; the owning file is named first.

- locators.md against actions.md, assertions.md and remote.md: the latter three call `Locator::resolve_one` and `LocatorError`; locators.md defines `resolve` and `ResolveError`. Use locators.md's names.
- semantics.md against actions.md and tooling.md: `Path` is `NodePath`. tooling.md's `SemanticTree::hit_test(Point) -> Option<NodeId>` differs from semantics.md's `-> Option<NodePath>`; pick `NodeId` (paths are for crossing snapshots, and hit tests are within one).
- locators.md against tooling.md: `suggest(&SemanticTree, &NodePath) -> Vec<Suggestion>` against tooling.md's `suggest(tree, node) -> Locator` plus `suggest_all`. Ownership is also circular: locators.md says the ranking is "defined in `tooling.md`", and tooling.md says "`icedwright_locator::suggest` ... which locators.md owns". Rule: tooling.md owns the ranking rules, locators.md owns the signature, and `suggest_all` is dropped because `suggest` already returns the list.
- semantics.md against harness.md and remote.md: three `WindowInfo` types (the probe's `{ id, title, size, scale_factor }`, the harness's with twelve fields, and whatever `RemoteApp::windows()` returns). Rename the probe's to `RawWindowInfo`; `RemoteApp` returns the harness's.
- Name clashes inside the `icedwright` namespace: `Outcome` is assertions.md's matcher result, beyond.md's fixture result and iced's operation `Outcome<T>` (harness.md's `operate`); `Driver` is assertions.md's retry trait and beyond.md's model driver; `Frame` is snapshots.md's image and remote.md's wire frame; remote.md's `Action` shadows `iced_runtime::Action`. Rename beyond.md's to `TestOutcome` and `ModelDriver`, remote.md's to `WireFrame` and `RemoteAction`.
- semantics.md against remote.md and beyond.md: `Role::ProgressBar` (remote.md) is `Role::ProgressIndicator`; `Role::Textbox` (beyond.md) is `Role::TextBox`. beyond.md's `tree.query(&Locator)` returning nodes with `.name()` is locators.md's free `query(tree, locator) -> Vec<NodePath>`, and `name` is a field.
- effects.md against locators.md and harness.md: `h.tasks().info(id)?.detail()` calls a method, but `TaskInfo::detail` is a field of type `Option<String>`; harness.md's route uses `task.detail()` too. Add `fn detail(&self) -> Option<&str>` or change the examples. assertions.md's `h.tasks().named("documents.restore").resolve(Ok(()))` has no definition in effects.md.
- effects.md against harness.md: `TaskRules<P>` is used in `HarnessBuilder::tasks(|t| { t.deny_unrouted(..); t.route(..) })` but has no listed methods. State that it has `Tasks`'s rule methods.
- effects.md against remote.md: remote.md's "Named tasks remotely" lists "`task`, `try_task` and `stream`"; effects.md says "There is no stream wrapper". Drop `stream`.
- semantics.md against actions.md and snapshots.md: the `click_clock(ClickClock::Probe)` builder method and the `click-clock` and `caret-clock` props are asked for but not in semantics.md's `Semantic` method list or props section. Add them.
- semantics.md: the breadcrumb row should say its `Navigation` node is named "Breadcrumb" (and the sidebar's "Sidebar", which remote.md's MCP sample assumes), and say who reports `Role::Document`, which locators.md's selection example scopes by.
- harness.md against actions.md and remote.md: the `HitProbe` root wrapper lives in `icedwright` per actions.md and harness.md, and in the probe per remote.md, so the app's `Root` can share it. It needs only `iced_core`; put it in the probe under `semantics`, and harness.md's Interfaces says so.
- harness.md: the open question proposes `HarnessConfig::always_draw`, and actions.md proposes a declared maximum scale "through `HarnessConfig`"; neither field is in the struct. `P::Renderer: renderer::Headless` is needed by "Boot" step three but missing from `Harness`'s bounds.
- harness.md against snapshots.md and beyond.md: fonts are installed by `snapshot::fonts::install(&FontSet)` (harness.md, tooling.md) or `icedwright::fonts::ensure_loaded()` (snapshots.md, beyond.md). Use snapshots.md's name. `RenderOptions` is `{ theme, scale, caret }` in harness.md and "caret and outline" in snapshots.md.
- upstream.md against snapshots.md: the `Caret::Show` refusal is `SnapshotError::ClockLeak` in one and `Error::ClockLeak` in the other; settled by the error-type major.
- The `iced-clock` feature (actions.md, snapshots.md, roadmap.md) is in no crate's feature list. harness.md should own it as an `icedwright` feature that calls `iced_core::time::set_clock` and only builds against an iced that has it.
- The features list in README.md omits `remote-in-release` (remote.md), `codegen` (locators.md) and `bundled-fonts` (snapshots.md), and the crate table says `icedwright-semantics` holds "the operation that collects it from a live UI", which semantics.md moved to the probe's `RawRecorder`.
- Environment variables are spread over six files (`ICEDWRIGHT_TRACE`, `_TRACE_DIR`, `_TRACE_MAX_MB`, `_WATCHDOG`, `_SCREENSHOTS`, `_UPDATE`, `_SEED`, `_COVERAGE`, `_HEADED`, `_SLOW_MO`, `_STUDIO`, `_REMOTE`) with no list, although docs-site.md's nav has an "Environment variables" reference page. harness.md should hold the table, with each variable's values, so the page is generated from one place.
- README.md lists `review.md` in its plan-file table; the file does not exist, and this directory is `reviews/`.
- beyond.md's `fake::{Clipboard, Files, Windows, Ime}` fixtures are not defined in effects.md, which has `FakeClipboard` on the harness and `fake::Calls`. Either effects.md defines the handles or beyond.md drops the row. `Locale` is used as a fixture and never defined.
- `icedwright-semantics::collect` takes an `iced_runtime::UserInterface`, which pulls `iced_runtime` into `icedwright-locator` and so into iced-cube's `icedwright` feature. Move `collect` behind a `collect` feature or into `icedwright`.

## Gaps against the README goals

Every goal and every "beyond Playwright" item has a designing file: locators.md, harness.md, actions.md, assertions.md, effects.md, snapshots.md, tooling.md, remote.md and beyond.md between them cover the list. The gaps are smaller pieces the designs depend on but do not specify: the snapshot review command (above), the unified error type (above), the environment variable table (above), and widget coverage's denominator. beyond.md's coverage report lists "interactive nodes no test touched", but the only universe of nodes is those some test saw, so a node no test ever rendered cannot appear. beyond.md should say that node coverage is relative to the union of observed trees, or add exploration's candidate lists as the universe.

## Ergonomics against Playwright

Someone who knows Playwright will find their way: `get_by_role(..).name(..)`, `filter_has_text`, `nth`, strictness, `expect(..).not()`, auto-waiting and the selector strings all carry over, and the outline tests above are shorter than today's. The rough edges are Rust-specific and all covered by findings: the borrow of `&mut Harness` inside a `Handle` (keep `Locator`s, bind per use, and make `expect` take the handle), the error type behind `?`, and the two-argument `get_by_role` in tooling.md and remote.md, which would teach recorder users an API that does not compile. One more is worth a sentence in locators.md: `h.locator("Restore")` means `get_by_text(exact("Restore"))` while `get_by_text("Restore")` is a substring match, so the same string means different things one call apart. The migration argument is sound, but the guide should put the two side by side.

Verdict: changes needed
