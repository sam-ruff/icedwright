# Round 3 review: coherence and public API

This review read the "Round two" section of `review.md` and checked the plan files against it, using greps across every file for each typed name plus a full read of each owning definition. All seven round-two majors are fixed. The typed API now has one owner for each type, one bound for each role parameter, and one declaration form for task names. What remains are disagreements an implementer resolves by following the owning file, so this round raises no blockers or majors. Following the coordinator's note, the pending rename of `Ranged` to `RangeValue` and the addition of `HasValue` are ignored.

## Round-two findings

| Round-two major | Status | Evidence |
|---|---|---|
| The role-kind bound spelt three ways | Fixed | semantics.md, "Role types and capabilities", defines `RoleKind`, `RoleType` and a new `Untyped`. `role::Role` appears nowhere as a trait. `Harness::locate`, `RemoteApp::locate` and locators.md's `locate` all take `<R: RoleKind>(impl IntoLocator<R>)`. remote.md has `RemoteHandle<'c, R: RoleKind = AnyRole>`, with `as_role` only on `RemoteHandle<'c, AnyRole>`. |
| Capability lists and gated methods disagree | Fixed, with one stray name | semantics.md has the single table and the trait list. actions.md defines `check`, `uncheck`, `set_checked`, `press_toggle`, `expand`, `collapse`, `fill`, `clear`, `press_sequentially`, `select_option`, `select` and `set_value`, each with a method-level `where` clause. assertions.md adds `to_be_pressed`, `to_be_selected`, `to_have_value` (on `HasValue`) and `to_have_level`. remote.md mirrors `expand`, `collapse` and `set_value`. beyond.md no longer uses `Clickable`. The stray name is `to_be_editable where R: FormControl`, listed under minors. |
| `expect` has no settled crate | Fixed | assertions.md, opening section: `icedwright-check` holds `Assertion`, `retry` and `Driver` with associated `Error: From<CheckError>`, `Instant` and `Duration`. `icedwright::expect` returns `icedwright::Result`, and `icedwright_remote::expect` returns `RemoteError`, which remote.md mirrors. `icedwright::Error` has `Check(#[from] CheckError)`. |
| Task names declared three ways | Fixed | effects.md's `task_name!` is the only form. README.md, ci-release.md ("Task names are the probe's declarative `task_name!`, not a derive"), testing.md and docs-site.md agree. beyond.md declares `SaveNote` with `icedwright_probe::task_name!` in app code. `Fallible` types `fail::<SaveNote>(error)`. |
| Units, virtual time and `Frame` have several owners | Fixed | `icedwright-types` owns them all (README.md table; harness.md, "Time and units"; snapshots.md, `// icedwright-types` above `Frame`). Every file writes `VirtualInstant` and `VirtualDuration`, and beyond.md's matrix uses `units::ScaleFactor`. |
| Chord grammar unpublishable or cyclic | Fixed | actions.md, "Keyboard": the grammar is in `icedwright-types::input::grammar`, and `icedwright-macros` depends on `icedwright-types`. The `include!` and the host-only `chords` module are gone. |
| Proc-macro crate names and the probe dependency claim | Fixed | One name, `icedwright-probe-macros`, holding `TestId` and `Messages` (README.md, ci-release.md, testing.md, harness.md `icedwright_probe::Messages`). README.md's feature paragraph says the run-time dependencies are "`iced_core` and `icedwright-types`, plus its compile-time macros". |

## Cross-file sweep

**RoleKind and RoleType.** Consistent across semantics.md, locators.md, harness.md, actions.md, assertions.md, snapshots.md and remote.md. `get_by_role<R: RoleType>` is the only place `RoleType` bounds a public function parameter, which is right.

**Capability table against gated methods.** Every capability in semantics.md's trait list has at least one action in actions.md or matcher in assertions.md, and every gated method names a trait in that list except the one in the minors.

**TestProgram and `HarnessConfig<P>`.** harness.md defines `TestProgram` with associated-type bounds and a blanket impl. Every signature I found writes `Harness<P: TestProgram>` and `HarnessConfig<P>`, including beyond.md's `fn hold_saves<P: TestProgram>(config: HarnessConfig<P>) -> HarnessConfig<P>`.

**Driver and the driver-crate `expect`.** These are as described in the table above. The harness and the remote client each implement `Driver` with their own error and clock types, and the test text is the same against both.

**`icedwright-types` ownership.** No type is defined in two places. Each part has the owner `review.md` names.

**`task_name!` and `Fallible`.** These are consistent, apart from two call forms and one explicit string, listed under minors.

**`sel!` and `chord!`.** Both are declarative wrappers in `icedwright` and `icedwright-remote` that pass `$crate` to `icedwright-macros` (locators.md lines 448 to 464; actions.md, "Keyboard"; remote.md's `pub use crate::macros::{sel, chord}`).

**Crate graph.** Taken from README.md's table, remote.md's "Crates" table and the per-file dependency lines:

```text
icedwright-types        (nothing; optional serde)
icedwright-probe-macros syn, quote, proc-macro2
icedwright-protocol     types[serde], serde, thiserror
icedwright-probe        iced_core, types, probe-macros; [semantics] protocol; [control] iced_runtime;
                        [remote] protocol, serde_json, iced_program, iced_winit, rustix, futures
icedwright-semantics    probe[semantics], protocol, types
icedwright-locator      semantics, types
icedwright-trace        types, protocol, serde_json, zip, blake3, similar
icedwright-check        types, semantics, locator
icedwright-macros       types, locator
icedwright              probe, semantics, locator, check, trace, macros, types
icedwright-remote       protocol, check, semantics, locator; [harness] icedwright
icedwright-mcp          remote
icedwright-studio       trace, remote, protocol, check, semantics, locator, iced-cube
```

It is acyclic. The featureless probe links `iced_core` and `icedwright-types`. The only upward edge is `icedwright-remote`'s optional `harness` feature, which no published crate turns on.

**Example entry points.** testing.md line 159 names one entry point per example. Most files follow it, but several do not; see the minors.

## Minors

- assertions.md: `to_be_editable(self) where R: FormControl`. `FormControl` is not in semantics.md's trait list, which gives `to_be_editable` to `Editable`. Use `Editable`.
- assertions.md: `to_have_level(self, level: NonZeroU16)`, while semantics.md's `Semantic::level` takes a plain `u16` "so callers never need `NonZeroU16::new(..).unwrap()`". Take `u16` in both.
- snapshots.md: `Frame::to_png` is defined on a type in `icedwright-types`, which "depends on nothing". PNG encoding needs an encoder crate. Move `to_png` to an extension trait in `icedwright-trace` or `icedwright`.
- actions.md, "Keyboard": `Chord` lives in dependency-free `icedwright-types`, so it cannot hold iced's `Modifiers` or `keyboard::Key`. Say that it has its own key and modifier types, and that `icedwright-check` converts them to iced events.
- testing.md, "Crates and macros under test": the diagram draws `icedwright-protocol` depending on `icedwright-probe`. The real edge runs the other way, as remote.md's table and semantics.md say. README.md's row for `icedwright-protocol` still says "with their own geometry types. Depends on serde alone", but it now depends on `icedwright-types` for geometry.
- Example entry points not as testing.md line 159 names them:
  - harness.md calls `notes::program(Store::new(dir.path()), Arc::new(UnusedApi))`, beyond.md calls `notes::program(Box::new(..), PathBuf, Locale)`, and testing.md has four arguments with `Box<dyn NotesApi>` and `Box<dyn Desktop>`.
  - docs-site.md's first guide calls `todo::program()` with no arguments, against `todo::program(Box<dyn Store>, Annotations)`.
  - locators.md and actions.md call `todo::harness()` and `cube::harness()`, assertions.md calls `notes::harness_with(..)`, and actions.md says "`todo::harness()` is the entry point testing.md names". testing.md's helper is `harness()` in each app's `tests/common/mod.rs`, so in a test it is `common::harness()`.
- effects.md declares tasks as `SaveNote::task(future)`, a method of `TaskName`, but testing.md's compile-time table and probe-features row write `probe::task::<SaveNote, _>(future)`. assertions.md writes `task_name!(pub SaveNote: Result<Note, SaveError> = "notes.save")` with an explicit string, which `review.md`'s ruling removed in favour of `module_path!()`. docs-site.md's Tasks reference still lists `probe::task`.
- remote.md: `RemoteHandle<'c, AnyRole>` has an inherent `as_role`, and the `Scope` trait it implements also has `as_role` (locators.md line 84). Keep only the `Scope` method, as `Handle` does.
- `Waited` is two types: harness.md's `Waited { satisfied, at, idle_since }` and `icedwright-check`'s `Waited<I> { at, idle_since, external }`. Have the harness return the check type with `Instant = VirtualInstant`.
- beyond.md: the comment "`icedwright::time::Duration`, the virtual type" should read `VirtualDuration`. Its list of `ScaleFactor` constants (`ONE`, `X1_25`, `X1_5`, `TWO`, `THREE`) is longer than harness.md's (`ONE`, `TWO`, `THREE`); harness.md owns the type and should list all five.
- README.md, "Decisions already made", still says "The harness hands out `Handle<'h, P>`". Make it `Handle<'h, P, R: RoleKind = AnyRole>`, as this was raised in round two.

Verdict: approve
