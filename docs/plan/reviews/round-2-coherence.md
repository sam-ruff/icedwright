# Round 2 review: coherence and public API

This review re-read `_brief.md`, `README.md`, `review.md` (including "Idiomatic Rust and compile-time checking") and every plan file after the round-one rulings were applied. Round one's blocker is fixed, and so are nine of its fourteen majors. The other five are partly fixed. But the move to a typed API opened new seams. The trait that bounds a handle's role is spelt three ways, and one of them does not exist. The capability lists and the methods gated on them differ between semantics.md, actions.md, assertions.md and beyond.md. Typed task names are declared three different ways, and `expect` has no settled crate. There are no blockers, seven new majors, and a list of minors. Both example tests below compile in principle only after four of those majors are fixed.

## Round-one findings

| Round-one finding | Status | Evidence |
|---|---|---|
| Blocker: two copies of the probe | Fixed | ci-release.md, "Versions": the probe, `icedwright-probe-macros` and `icedwright-protocol` sit on their own 0.1 line, `[patch.crates-io]` points all three at their paths, and `cargo tree --workspace -d -i icedwright-probe` must print nothing. testing.md's CI table has the "duplicate probe" check. |
| `expect` shapes and `Handle` receivers | Partly fixed | Every file now writes `expect(handle)`, and non-widget subjects are harness methods (`ui.expect_messages()`, `ui.expect_clipboard()`). Scoping on `Handle` takes `self` and actions take `&mut self` (locators.md, "`Handle` and `as_role`"; actions.md, "Public API"). What is left is the crate that owns `expect`, covered by a new major below. |
| No top-level error type | Fixed | harness.md, "Errors": `Result<T = (), E = Error>` and a `#[non_exhaustive]` `Error` with `From` for every part. One gap remains: there is no variant for `icedwright-check`'s error, which is part of the `expect` major. |
| Typed messages | Fixed | harness.md: `messages() -> &[MessageRecord<P::Message>]`, `P::Message: Clone + Debug`. tooling.md keeps only `TraceMessage` text in traces. |
| A plain string means two things | Fixed | locators.md, "Text matching", and assertions.md agree that a bare `&str` matches the whole text, with `TextMatch::contains` and `TextMatch::regex` for the rest. |
| Multi-click batched in one file, refused in another | Fixed | actions.md, "Double and triple clicks", refuses them. No plan file still describes a batched press. |
| The idle fast-fail needs the timer queue | Fixed | assertions.md, "Retry semantics", and harness.md now define idle by waiting (`Waited::idle_since`). Neither asks tokio for its timers. |
| Tooling crates link the harness | Partly fixed | `icedwright-check`, `icedwright-protocol` and `icedwright-trace` exist, and `HarnessConnection` sits behind `icedwright-remote/harness` (remote.md, "Crates"). But `Frame`, the pixel units and virtual time are still defined in the harness crate, which the remote client and studio cannot link. See the units major. |
| The test macro cannot install pre-boot rules | Fixed | beyond.md, "Task rules and fakes before boot": `config = hold_saves` edits `HarnessConfig<P>`, whose `tasks` field installs before boot (harness.md, "Boot", step 4). |
| Recorder and remote use a two-argument `get_by_role` | Partly fixed | `get_by_role(role::X).name(..)` everywhere, and recorder output takes `&mut Harness<impl Program<..>>` (tooling.md). But `RemoteTasks` still differs from `Tasks` in shape; see minors. |
| Docs page names not in the nav | Fixed | docs-site.md's nav names every page the other Docs sections use. I checked each file's Docs section against the table. |
| upstream.md lists no ids and misses changes | Partly fixed | upstream.md gives every heading an id and adds `widget-id-as-str`, `operation-transform` and `cube-click-clock`. But roadmap.md still says "upstream.md does not yet give its changes stable ids, so this file names each change by its heading", and its Interfaces section says the same. |
| YAML API assumptions | Fixed | snapshots.md, tooling.md and remote.md all call `yaml::write(tree, root, &YamlOptions)` with semantics.md's fields. |
| Trace, screenshot and CLI paths | Fixed | `<out>/traces/<crate>/<module path>/<test name>.iwtrace`, `cargo icedwright trace open` and `cargo icedwright review` agree in tooling.md, assertions.md and snapshots.md. |
| Milestone one too large | Partly fixed | Core now drops task control, fakes, iced-cube and the matrix (roadmap.md, "Core"). It still says "the first hand publish of each crate", which reads as all fifteen, against review.md's "Placeholder crates are not part of it". |

## The two example tests, against `cube` and `notes`

The first test is the round-one breadcrumb test rewritten for `cube`, whose catalogue entry (testing.md) has a sidebar, a lazily loaded tree and document tabs. The second is the copy test, rewritten for `notes`, whose reader is iced-cube selectable text that writes the primary selection.

```rust
use icedwright::prelude::*;

#[test]
fn a_folder_shows_its_tree_and_a_row_opens_in_a_tab() -> icedwright::Result {
    let mut ui = Harness::builder(cube::program())
        .size((1600.0, 900.0))
        .tasks(|t| {
            t.route::<cube::LoadChildren>(|_| Ok(cube::fixtures::garden_children()));
        })
        .build()?;

    ui.get_by_role(role::Navigation)
        .get_by_role(role::Link)
        .name("Garden")
        .click()?;
    let tree = get_by_role(role::Tree).name("Garden");
    expect(ui.locate(&tree).get_by_role(role::TreeItem).name("Garden plan")).to_be_visible()?;

    ui.locate(&tree).get_by_role(role::TreeItem).name("Garden plan").expand()?;
    ui.locate(&tree).get_by_role(role::TreeItem).name("Seed list").click()?;

    expect(ui.get_by_role(role::Tab).name("Seed list")).to_be_selected()?;
    ui.expect_messages()
        .to_match(message!(cube::Message::Open(id) if id.as_str() == "seeds"))?;
    Ok(())
}

#[test]
fn text_selected_while_reading_is_copied_with_ctrl_c() -> icedwright::Result {
    let dir = TempDir::for_test()?;
    let mut ui = Harness::builder(notes::program(notes::Store::new(dir.path()), notes::fake::api()))
        .tasks(|t| {
            t.route::<notes::OpenNote>(|_| Ok(notes::fixtures::garden()));
        })
        .build()?;

    ui.get_by_role(role::Link).name("Garden plan").click()?;
    ui.get_by_role(role::Document).get_by_text("Dig the beds.").select_text()?;
    ui.expect_clipboard().to_have_primary_text("Dig the beds.")?;

    ui.keyboard().press(chord!(ControlOrMeta + C))?;
    ui.expect_clipboard().to_have_text("Dig the beds.")?;
    Ok(())
}
```

The borrows work. Each `Handle` is a temporary, consumed by `expect` or dropped after an action, so `ui` is free again on the next line, and `ui.locate(&tree)` rebinds the stored `Locator<role::Tree>`. The typed parts check what they promise: `route::<cube::LoadChildren>` only accepts the task's `Output`, `message!` only accepts patterns of `cube::Message`, and `chord!` is checked at build time. But against the signatures as written, the tests do not compile:

- `.expand()` is promised by semantics.md ("`Expandable` ... expand, collapse") and locators.md ("`expand` and `collapse` where `R: Expandable`"), but actions.md, which owns actions, defines no `impl<R: Expandable>` block and no `expand`.
- `to_be_selected()` is promised by semantics.md for `SelectableItem`, but assertions.md has no such matcher.
- actions.md's `impl<'h, P: Program, R: role::Role> Handle<'h, P, R>` and assertions.md's `type Role: role::Role` name a trait that does not exist. semantics.md defines `RoleKind` and `RoleType`, and `Role` is the runtime enum.
- `select_text` on `get_by_text(..)` is an `AnyRole` handle. It only compiles if that ungated `impl` is bounded by `RoleKind` (which `AnyRole` implements) and not `RoleType`. Which of the two is meant is exactly what the line above leaves open.

The first test would also need `cube` to name `LoadChildren` and `Open` in its catalogue entry, which says only "rows load their children lazily through a named task".

## Majors

### The role-kind bound is spelt three ways, and one is not a trait

Files: semantics.md (owner), locators.md, actions.md, assertions.md, snapshots.md, harness.md, remote.md.

Evidence: semantics.md, "Role types and capabilities", defines `RoleKind`, which every role type and `AnyRole` implement, and `RoleType`, a single known role, which `AnyRole` does not. actions.md writes `impl<'h, P: Program, R: role::Role> Handle<'h, P, R>`, and assertions.md writes `type Role: role::Role` and `impl<'h, P: Program, R: role::Role> Expectable for Handle<'h, P, R>`. snapshots.md writes `impl<'h, P: Program, R: role::Role> Handle<'h, P, R>` for `screenshot`. No `role::Role` trait exists, and the name clashes with the runtime `Role` enum the same modules import. Where the bound is meant to cover every role, `RoleType` is wrong because it excludes `AnyRole`:

- harness.md has `pub fn locate<R: RoleType>(&mut self, locator: &Locator<R>)`, so `ui.locate(&get_by_text("x"))` and `ui.locate("Delete")` do not compile. locators.md has `locate<R: RoleKind>(&mut self, locator: impl IntoLocator<R>)`.
- remote.md has `pub struct RemoteHandle<'c, R: RoleType = AnyRole>`. That is a compile error: the default does not satisfy the bound, so every `RemoteHandle<'_, AnyRole>` that `get_by_text` returns is ill-formed.
- remote.md also puts `as_role` on every `R: RoleType`, which locators.md forbids ("`as_role` exists only on `AnyRole`").

Fix: semantics.md's two names stand. The ungated `impl` blocks in actions.md, assertions.md and snapshots.md use `R: RoleKind`. `Harness::locate` and `RemoteApp::locate` take `impl IntoLocator<R>` with `R: RoleKind`, as locators.md has it. `RemoteHandle<'c, R: RoleKind = AnyRole>`, with `as_role` only on `RemoteHandle<'c, AnyRole>`.

### Capability lists and the methods gated on them disagree

Files: semantics.md (owner of the table), actions.md (owner of actions), assertions.md (owner of matchers), beyond.md, remote.md, locators.md.

Evidence: semantics.md's table has ten capabilities, among them `Checkable` (CheckBox, RadioButton, Switch, MenuItemCheckBox, MenuItemRadio, TreeItem), `Editable` (TextBox, SearchBox, PasswordInput, ComboBox, SpinButton) and `Selectable` (ComboBox, ListBox, RadioGroup, TabList, Tree). actions.md says "`role::Editable` covers `TextBox`, `SearchBox` and `SpinButton`; `role::Checkable` covers `CheckBox`, `Switch`, `Radio` and `MenuItemCheckBox`; `role::Selectable` covers `ComboBox` and `ListBox` ([locators.md](locators.md) owns the lists)". That has a different `Radio` name, misses six memberships, and names an owner that itself defers to semantics.md (locators.md, "API": "defined in `icedwright_probe::role`"). The methods differ too:

- actions.md defines no `expand` or `collapse` (`Expandable`) and no `set_value` (`Ranged`), which semantics.md and locators.md both promise.
- assertions.md has no `to_be_pressed` (`Pressable`), no `to_be_selected` (`SelectableItem`), no `to_have_level` (`Leveled`) and no numeric `to_have_value` (`Ranged`), all promised in semantics.md's comments. It gates `to_be_editable` on `Editable`, where semantics.md puts it under `FormControl`.
- beyond.md, "Rules", defines "interactive role" through "`Clickable`, `Checkable`, `Editable`, `Selectable`, `Expandable` ... looked up through `role::capabilities(Role)`". There is no `Clickable` trait, and semantics.md's lookup is the method `Role::capabilities(self) -> Capabilities`. `Capabilities` itself is never defined.
- remote.md's `RemoteHandle` offers only `Editable`, `Checkable` and `Selectable` methods, so a recorder test that expands a tree row works on the harness and not against a running app, despite "Method shapes ... match the harness".

Fix: semantics.md's table is the single list. It also defines `Capabilities`, as a `bitflags`-style set with one flag per trait, and says that "interactive" means any capability or a role in a short named list for click targets (`Button`, `Link`, `Tab`, `MenuItem`, `ListItem`). beyond.md uses that, not `Clickable`. actions.md drops its prose list and adds `impl<R: Expandable>` with `expand` and `collapse`, and `impl<R: Ranged>` with `set_value`. assertions.md adds a gated matcher for every capability comment in semantics.md and moves `to_be_editable` under `FormControl`. remote.md mirrors every gated action block.

### `expect` has no settled crate, and its return type cannot work in both

Files: assertions.md (owner), remote.md, harness.md, actions.md.

Evidence: assertions.md defines `pub fn expect<S: Expectable>(subject: S) -> Expect<S>`, with every matcher returning `icedwright::Result` and `Expect::timeout(impl Into<VirtualDuration>)`. It does not say which crate it is in. remote.md says "`expect` is the same free function from `icedwright-check` the harness re-exports, taking a `RemoteHandle` by value". `icedwright-check` sits below `icedwright` in the graph (testing.md, "Crates and macros under test"), so a function there cannot return `icedwright::Result`. And remote.md says "remote durations are `std::time::Duration`", which a `VirtualDuration` timeout contradicts. assertions.md's `Driver` trait has `fn now(&self) -> Instant` and `fn wait(&mut self, deadline: Instant) -> Result<Waited, DriverError>`, where `Instant` and `Waited` are the harness's virtual types (harness.md, "Time and units"). `ExpectError` is folded into `icedwright::Error` as harness.md's `Expect(#[from] ExpectError)`, and there is no `From` for `icedwright_check::Error`, which remote.md's `RemoteError::Check` already wraps.

Fix, in assertions.md: `expect`, `Expect`, `Expectable`, the matchers, `Driver`, `retry` and `ExpectError` live in `icedwright-check`. Matchers return `Result<(), <S::Driver as Driver>::Error>`, so the harness's driver yields `icedwright::Error` and the remote one `RemoteError`. `Driver` gets associated `type Instant` and `type Duration`, so the harness uses virtual time and the remote client `std::time`. `timeout` takes `<S::Driver as Driver>::Duration`. harness.md adds `Check(#[from] icedwright_check::Error)` to `Error`.

### Typed task names are declared three different ways

Files: effects.md (owner), README.md, ci-release.md, testing.md, roadmap.md, beyond.md, assertions.md, docs-site.md.

Evidence: effects.md, "Task names are types", defines a declarative `icedwright_probe::task_name! { pub SaveNote: Result<Note, ApiError> = "api.save"; }`, and its open question rejects a derive because "A derive needs a proc-macro crate". README.md's crate table gives `icedwright-probe-macros` "the `TaskName` derive", and ci-release.md, "Versions", calls the same crate home to "`#[derive(TaskName)]` proc macros". testing.md's graph says `icedwright-probe-macros (proc-macro: #[derive(TestId)], task_names!)`, and its compile-fail table says "two `task_names!` entries". roadmap.md, "Tasks, fakes and iced-cube", lists "`task_names!` in `icedwright-probe-macros`". beyond.md declares `icedwright::task_names! { pub api::Save -> Result<(), ApiError> = "api.save"; }` in the test file, with a path in the name, `->` syntax and a home in `icedwright`. It cannot work there: the app calls `probe::task::<api::Save>(..)` and links only the probe, so the type has to be declared in the app crate. assertions.md uses `notes::Save`, where effects.md's `notes` has `SaveNote`. testing.md's `notes` row still says "wrapped in `probe::try_task`" and names `desktop.pick_image`, against effects.md's `PickFile = "desktop.pick_file"`. docs-site.md's Tasks reference lists `try_task`, which effects.md no longer has.

Ruling: effects.md's form wins. It is a `macro_rules!` macro, so it keeps the featureless probe free of extra dependencies, it is declared in the app, and its syntax is `pub Name: Output = "dotted.name";`. There is no `TaskName` derive and no `task_names!`. README.md, ci-release.md, testing.md and roadmap.md drop the derive and the plural macro. beyond.md moves its declaration into the `notes` app and uses effects.md's syntax. assertions.md uses `notes::SaveNote`. testing.md's catalogue and docs-site.md's reference drop `try_task` and use effects.md's names.

### Units, virtual time and `Frame` have more than one owner

Files: harness.md, actions.md, semantics.md, beyond.md, snapshots.md, remote.md, tooling.md, README.md (crate table).

Evidence: harness.md defines `icedwright::units::{Logical<T>(pub T), Physical<T>, ScaleFactor}` and `icedwright::time::{Instant, Duration}`. actions.md's "What others can rely on from here" also claims `units::{Logical, Physical, ScaleFactor}`, and writes the time types as `VirtualDuration` and `VirtualInstant`, as does assertions.md, while harness.md names them `time::Duration` and `time::Instant`. semantics.md stores text size "as the `Logical` newtype from `icedwright-protocol`". beyond.md defines a second `ScaleFactor`, `icedwright::matrix::ScaleFactor(f32)` with `X1` to `X3` constants, beside harness.md's `ScaleFactor::ONE` and `TWO`, and writes `Rectangle<Logical>` and `Size<Logical>` where harness.md's newtype is `Logical<Rectangle>`. snapshots.md defines `Frame` in `icedwright`, with private fields and `scale()`. remote.md says `Frame` is "defined in `icedwright-check`, `icedwright-locator` and `icedwright-protocol`", and harness.md and tooling.md assume public fields `Frame { rgba, size, scale_factor }`. `icedwright-check`, the remote client and studio all need these types and must not link `icedwright`.

Fix: `icedwright-protocol` owns `Logical`, `Physical` and `ScaleFactor`, serde-only, since it already has its own geometry types and is the lowest crate every consumer reaches. `icedwright-check` owns `Frame`, with snapshots.md's private fields and accessors, and the virtual `Instant` and `Duration`, behind the `Driver` associated types above. `icedwright` re-exports them all under `units` and `time`. beyond.md's matrix uses `units::ScaleFactor`, with its named constants moved there. harness.md, actions.md and assertions.md settle on the `time::Duration` and `time::Instant` names.

### The chord grammar's home makes the macro crate unpublishable or cyclic

Files: actions.md (owner of chords), testing.md, ci-release.md, locators.md.

Evidence: actions.md, "Keyboard": the grammar "is a single dependency-free source file, `chord_grammar.rs`, that `icedwright-check` compiles as its `input::grammar` module and that the `chord!` macro in `icedwright-macros` includes with `include!`". An `include!` of a file in another crate's directory works in the workspace, but `cargo package` only packs the crate's own directory, so the published `icedwright-macros` fails to build, and ci-release.md's `package` job would catch it. testing.md says instead that `icedwright-macros` depends "on the chord table from `icedwright` built as a host-only dependency (a `chords` module with no iced dependency)". A module cannot be a dependency. And since `icedwright` re-exports the macros, depending on `icedwright` would make a cycle. ci-release.md, "Versions", says `icedwright-macros` "depends on `icedwright-locator` and `icedwright-check`".

Fix: ci-release.md's version is right. `icedwright-check` owns `input::grammar`, and `icedwright-macros` depends on `icedwright-check` and calls it at expansion time, as it already does with `icedwright-locator` for `sel!`. actions.md drops the `include!`, and testing.md drops the host-only `chords` module.

### Proc-macro crates: names, contents, and the probe's dependency claim

Files: README.md (owner of the crate table), semantics.md, harness.md, beyond.md, ci-release.md, testing.md.

Evidence: README.md lists `icedwright-probe-macros` holding "`#[derive(TestId)]`, the `TaskName` derive and `#[derive(Messages)]`". semantics.md calls the same crate `icedwright-probe-derive` and gives it only `TestId`. harness.md and beyond.md put `#[derive(icedwright::Messages)]` in `icedwright-macros`, and ci-release.md agrees. The probe re-exports the `TestId` derive unconditionally (semantics.md, "Typed test ids"), so even a featureless probe depends on a proc-macro crate. README.md, effects.md and ci-release.md still say the featureless probe "depends on `iced_core` alone", and testing.md's `probe-deps` CI check asserts exactly that, so the check fails on the design as written. semantics.md's own open question recommends rewording the claim, but README.md was not changed. testing.md's `icedwright-ui-tests` package, `publish = false`, is not in README.md's table either.

Fix, in README.md: `icedwright-probe-macros` (one name, used by semantics.md too) holds only `#[derive(TestId)]`. `#[derive(Messages)]` stays in `icedwright-macros`, because coverage is a test-only need. The probe line becomes "depends on `iced_core` and `icedwright-probe-macros` (build-time only)", and testing.md's `probe-deps` check asserts that `cargo tree -e normal` lists nothing else. The table gains `icedwright-ui-tests` as unpublished.

## The crate graph

Drawn from the crate table, remote.md's "Crates" table, tooling.md and ci-release.md, with the fixes above applied. Arrows point to dependencies.

```text
icedwright-protocol        serde, thiserror
icedwright-probe-macros    syn, quote, proc-macro2
icedwright-probe           iced_core, probe-macros
  [semantics]              + protocol
  [control]                + iced_runtime
  [remote]                 + protocol, serde_json, iced_program, iced_winit, rustix, futures
  [os-keyboard]            + x11rb, reis, ashpd
icedwright-semantics       probe[semantics], protocol
icedwright-locator         semantics, regex, strsim
icedwright-trace           protocol, serde_json, zip, miniz_oxide, blake3, similar
icedwright-check           semantics, locator
icedwright-macros          locator, check, syn, quote
icedwright                 probe[semantics, control], semantics, locator, check, trace, macros, tokio, iced
icedwright-audit           icedwright
icedwright-explore         icedwright, proptest
icedwright-remote          protocol, check, semantics, locator, tokio; [harness] and [icedwright] + icedwright
icedwright-mcp             remote
icedwright-studio          trace, remote, protocol, check, semantics, locator, iced-cube
icedwright-cli             audit, explore, trace
iced-cube [icedwright]     probe[semantics], locator
```

It is acyclic. The only edges upwards into `icedwright` are optional features of `icedwright-remote` and dev-dependencies of studio and MCP. `icedwright-macros` reaches `iced_core` through check, semantics and the probe at build time, which is heavier than a proc-macro crate usually is, but it creates no cycle. The featureless probe links `iced_core` alone and builds `icedwright-probe-macros` on the host. With the rename above, that is what the CI check should assert. Studio's "calls `fonts::install` from snapshots.md" (tooling.md, "Studio") is the one edge that would pull the harness into studio; studio shows PNG frames and does not lay text out, so the call should go.

## Minors

- locators.md: `Handle::locator(&self) -> &Locator<R>` clashes with the mirrored scoping method `Locator::locator<R2>(self, inner)`, which the same block says `Handle` copies "by value". Two inherent methods cannot share a name. Rename the accessor `as_locator`.
- locators.md against actions.md and assertions.md: a wrong narrowing is `Error::RoleMismatch` when the locator resolves (locators.md), but actions.md also has `ActionError::WrongRole` and assertions.md `ExpectError::WrongRole` for the same case. Resolution happens first, so the `WrongRole` variants are unreachable. Drop them.
- effects.md against remote.md: `TaskRules::hold::<N>() -> RuleId` and `Tasks::release::<N>()` or `release_task(TaskId<N>)` in the harness. remote.md has `hold::<T>() -> Result<RuleId<T>>`, `remove(RuleId<T>)` and `release(TaskId<T>)`. Pick one shape (effects.md's) for both, so recorder output moves between them.
- semantics.md against remote.md and review.md: the protocol's window type is `RawWindowInfo` in semantics.md and `WindowInfo` in remote.md, review.md and README.md, and harness.md has its own `WindowInfo` with iced types. Keep `RawWindowInfo` on the wire and the harness's `WindowInfo` in tests.
- semantics.md against testing.md: the `TestId` derive "allows fields only when the attribute is a format string that uses them" (semantics.md), but testing.md's compile-fail table rejects "a variant with fields". Make the testing.md case "a variant with fields and no format attribute".
- tooling.md against semantics.md and testing.md: recorder output uses `todo::Ids::NewTodo` and `todo::launch`, semantics.md's `todo` has `Ids::NewItem`, and the `todo` constructor appears as `todo::app()` (actions.md), `todo::program()` (docs-site.md), `todo::harness()` (locators.md) and `Todo::new(store, Annotations::On)` (testing.md). testing.md, which owns `examples/`, should name the entry points once.
- beyond.md against harness.md: `HarnessConfig::fakes` (beyond.md, roadmap.md) is not a field; harness.md has `clipboard`. `Environment::apply(&self, config: HarnessConfig)` and `fn hold_saves(config: &mut HarnessConfig)` omit the now-required `<P>`.
- snapshots.md and tooling.md both design `cargo icedwright review` (snapshots.md, "Baselines, updates and failure files"; tooling.md, "Reviewing snapshots"). review.md gave it to tooling.md, so snapshots.md should link there.
- locators.md: `sel!` emits paths through `icedwright_locator::__private`, but a test crate that depends only on `icedwright` or `icedwright-remote` cannot name `icedwright_locator`. Emit `::icedwright_locator` only through a re-export that both `icedwright` and `icedwright-remote` provide, or take a `crate = ..` argument as serde's derive does.
- actions.md: `Keyboard::down(key: Key)` and `key!(..)` reuse the name `Key`, which semantics.md already uses for relation keys and iced for `keyboard::Key`. Call it `KeySpec` or `Keystroke`. `drag_to(&mut self, target: impl IntoLocator)` needs its role parameter, `impl IntoLocator<A>` with `A: RoleKind`.
- harness.md: `MessageRecord::origin` is documented as "effects.md: Boot, Input, Task(TaskId), Subscription, Test", but effects.md's enum is `Spawn { Boot, Update { message }, Subscription }`, which describes tasks, not messages. Define the message origin in harness.md.
- README.md, "Decisions already made", still says "`Handle<'h, P>`, a locator bound to `&mut Harness`"; it should be `Handle<'h, P, R>`.
- roadmap.md: replace the headings with upstream.md's ids and drop the sentence saying they do not exist. Change "the first hand publish of each crate" in Core to the crates Core ships.

Verdict: changes needed
