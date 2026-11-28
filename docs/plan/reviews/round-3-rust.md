# Round 3 review: idiomatic Rust and type-level design

Reviewer lens, unchanged from round two: does the typed API compile as written, does it give the errors it promises, and is it pleasant to use. I re-read every plan file against review.md's "Round two" rulings. As asked, I raise a blocker or major only for something that would not compile or is clearly unidiomatic. Where the fix is a one-word rename or a stale line, I list it as minor even if that line would not compile as it stands. The pending rename of `Ranged` to `RangeValue` and the addition of `HasValue` are not reviewed.

The short version: the round-two blocker and ten of the twelve majors are fixed, and the fixes are the idiomatic ones (an associated-type-bounded supertrait, method-level `where` clauses, a `Scope` trait with a generic associated type, a `Driver` with associated error and time types, `$crate` passed through declarative wrappers). Two majors remain. The `Messages` trait still has two incompatible definitions. And the plan's "convert from iced types once, at the boundary" cannot be written as `From` impls in any crate the plan names, because of the orphan rule.

## Status of round-two findings

| Round-two finding | Status | Evidence |
|---|---|---|
| Blocker: `impl Program<..>` hides the bounds every `Harness` method needs | fixed | harness.md defines `TestProgram: iced_program::Program<Renderer: Headless, Message: Clone + Debug + Send + 'static, State: 'static> + 'static` with a blanket impl; `Harness<P: TestProgram>`, `WindowRef`, `Handle`, the expectations, `Audit::run`, the test macro and every helper use it; an app's `program()` names `Renderer = iced::Renderer`; `opaque_program.rs` pins the failure case. |
| Role bound spelled three ways; `RemoteHandle` default violates its bound | fixed | `role::Role` as a bound is gone from every file; `Handle<'h, P: TestProgram, R: RoleKind = AnyRole>`, `RemoteHandle<'c, R: RoleKind = AnyRole>`; `locate<R: RoleKind>(impl IntoLocator<R>)` in harness.md, locators.md and remote.md alike. |
| Capability gating gives E0599 without the hint; `to_have_value` collides | fixed | Gated methods are in one impl per type with method-level `where R: Checkable` and so on (actions.md, assertions.md, remote.md, locators.md `Scope`); `as_role` and `try_into_role` are gated by `where Self::Role: Untyped`; one `to_have_value(impl Into<ValueMatch>) where R: HasValue`. One stray bound remains (`FormControl`, minor below). |
| `expect` in `icedwright-check` cannot return `icedwright::Result` | fixed | assertions.md: `expect` is in `icedwright` over `Handle`; remote.md has its own `expect` returning `RemoteError`; `icedwright-check` has `Driver { type Error: From<CheckError>; type Instant; type Duration; .. }` and `retry<D: Driver>`. |
| Tests cannot `?` ordinary errors | fixed | harness.md: `Io(#[from] std::io::Error)`, `Json(#[from] serde_json::Error)`, `Error::other(impl Error + Send + Sync + 'static)`, no blanket `From`. |
| Fallible task helpers need `::<_, _, _>` | fixed in effects.md, partly elsewhere | `Fallible` with `type Ok; type Err;` and the blanket impl over `TaskName<Output = Result<T, E>>`; `fail::<N: Fallible>(error: N::Err)`; `SaveNote::task(..)` as a trait method. remote.md's `fail_task` uses a different, non-existent shape (minor below). |
| `task_name!` duplicate check impossible; two macros | fixed | One declarative `task_name!`; `NAME` is `concat!(module_path!(), "::", ..)`, unique by construction; generated structs derive `Copy` and the rest. `task_names!` is gone except one stale mention (minor). |
| Proc-macro paths and grammar homes | fixed | `sel!` and `chord!` are `macro_rules!` wrappers passing `$crate` to `sel_impl!` and the chord proc macro; both grammars sit in crates that do not depend back (`icedwright-types`, `icedwright-locator`); one name, `icedwright-probe-macros`; derives accept `#[icedwright_probe(crate = path)]`. |
| `#[must_use]` on impl blocks; `AuditReport` warning | fixed | The five expectation structs carry `#[must_use]`; no impl block does; `Audit::assert` returns `Result<(), AuditError>`. A redundant placement trips clippy (minor below). |
| `Messages` invisible from `tests/`; two shapes | partly fixed | Applied in production code with no `cfg_attr`, trait in `icedwright-types`, derive in `icedwright-probe-macros`. The two definitions remain (major below). |
| `HarnessConfig` used without its parameter | fixed | beyond.md: `apply<P: TestProgram>(&self, HarnessConfig<P>) -> HarnessConfig<P>`, `fn hold_saves<P: TestProgram>(config: HarnessConfig<P>) -> HarnessConfig<P>`, `Mount::with_config(self, HarnessConfig<MountProgram<Props, M>>)`. |
| `to_satisfy` needs a higher-ranked bound | fixed | assertions.md: `to_satisfy(self, matcher: impl NodeMatcher)` with `fn check(&self, view: &NodeView<'_>)`; state predicates are `F: for<'a> Fn(&'a P::State) -> T`. |
| `SemanticTree` not serialisable | fixed | semantics.md: `Rect`, `Point`, `Vector`, `Logical` from `icedwright-types`, `WindowId` and `WidgetId` from the protocol, `Kind` with `Cow<'static, str>`, `#[derive(.., Serialize, Deserialize)]` on `SemanticTree`. |

## Snippets

Each snippet is re-run against the current signatures.

### A helper behind `impl TestProgram`

```rust
fn harness(dir: &TempDir) -> icedwright::Result<Harness<impl TestProgram<State = Notes, Message = Message>>> {
    Harness::with_config(notes::program(Store::new(dir.path()), Arc::new(UnusedApi)), config())
}
let mut h = harness(&dir)?;
h.get_by_role(role::ListItem).name("Garden plan").click()?;
```

Compiles. The associated type bounds sit in the supertrait list, so they are implied wherever `TestProgram` is named. `State` and `Message` may be bound through the subtrait. `notes::program` returns `Application<impl Program<.., Renderer = iced::Renderer>>`, and `iced::Renderer` implements `Headless` (`iced_renderer-0.14.0/src/fallback.rs:680`).

### Two handles, and `expect` consuming one

```rust
let mut save = ui.get_by_role(role::Button).name("Save");
save.click()?;
expect(save).to_be_disabled()?;                  // compiles: `save` moves in on its last use
let mut from = ui.get_by_role(role::TextBox).name("From");
let to = ui.get_by_role(role::TextBox).name("To");
from.fill("a")?;                                 // E0499, as before and by design
for row in ui.locate(&rows).all()? { ui.locate(row).click()?; }   // compiles
```

The behaviour is unchanged and right. `Handle::all` now returns `Vec<Locator<R>>`, so the loop compiles without a lending iterator.

### A capability the role lacks, through `Scope` and inherent methods

```rust
ui.get_by_role(role::Button).name("Save").check()?;          // E0277: `Button` cannot be checked
get_by_role(role::Button).checked(true);                     // E0277, from the Scope trait method
get_by_role(role::Button).as_role::<role::CheckBox>();       // E0277: this already has role `Button`
```

None of these compile, as intended. Each is now an E0277 on a sealed trait that carries `#[diagnostic::on_unimplemented]`, so the custom message appears. `.name(..)` returns `<Handle<'h, P, Button> as Scope>::With<Button>`, which normalises to `Handle<'h, P, Button>` even for a generic `P`, because the `Scope` impl covers every `R: RoleKind`.

### Failing a task

```rust
ui.tasks().fail::<SaveNote>(ApiError::Timeout)?;   // compiles: SaveNote: Fallible, N::Err = ApiError
ui.tasks().fail::<PickFile>(())?;                  // does not compile
```

The first line compiles: E0207 accepts the blanket impl because `T` and `E` are constrained through the projection. The second is rejected, but because `Fallible` holds only through a blanket impl, rustc is likely to report the failed nested obligation (E0271, "expected `Result<_, _>`, found `Option<PathBuf>`") rather than E0277 with `Fallible`'s message. See the minors.

### Test ids and locators

```rust
get_by_test_id(Ids::TodoList);
get_by_test_id("todo-list");
expect(ui.locate("Saved")).to_be_visible()?;
expect(ui.locate(&get_by_text("Saved"))).to_be_visible()?;
```

Compiles, for the same coherence reasons as in round two. `locate` is now one signature in every file.

### `sel!` and `chord!` in a crate that depends only on `icedwright`

```rust
use icedwright::prelude::*;
let delete = sel!(r#"role=button[name="Delete"]"#);   // Locator<role::Button>
ui.locate(&delete).click()?;
ui.keyboard().press(chord!(Ctrl + Shift + K))?;
```

Compiles. `$crate` passed as a token into a proc macro keeps its resolution when re-emitted, which is the established idiom, and every emitted path is under `$crate::__private`.

### Errors in a test

```rust
#[test]
fn imports_a_file() -> icedwright::Result {
    let text = std::fs::read_to_string("tests/data/plan.md")?;        // compiles: From<io::Error>
    let cfg: Config = toml::from_str(&text).map_err(Error::other)?;   // compiles
    let cfg: Config = toml::from_str(&text)?;                         // E0277, expected and fine
    Ok(())
}
```

Compiles except the last line, which is the right trade: there is no blanket `From`, and `Error::other` is the documented escape.

### A remote test

```rust
fn adding_an_item() -> Result<(), RemoteError> {
    let mut app = RemoteApp::launch(command, RemoteConfig::default())?;
    icedwright_remote::expect(app.get_by_role(role::ListItem).name("Milk")).to_be_visible()?;
    Ok(())
}
```

Compiles: remote's own `expect` returns `RemoteError`. A test that glob-imports both `icedwright::prelude::*` and `icedwright_remote::prelude::*` and calls a bare `expect` gets E0659, an ambiguous glob import (minor below).

### State and message expectations

```rust
ui.expect_state(|s| s.items.len()).to_equal(2)?;              // compiles: closure inferred from the HRTB bound
ui.expect_state(|s| &s.title).to_equal(&"Plan".to_owned())?;  // does not compile: T cannot borrow from the state
ui.expect_messages().since(mark).to_match(message!(Message::Opened(id) if id == wanted))?; // compiles: boxed guard
```

The first and third compile. The second fails because `for<'a> Fn(&'a State) -> T` fixes `T` outside the borrow. That is acceptable, but the guide should say "project to an owned value".

### A press position from iced

```rust
ui.get_by_role(role::Button).click_with(Click::new().position(iced::Point::new(4.0, 4.0)))?;
```

Does not compile as the plan sets it out. See the second major.

## Blockers

None.

## Majors

### `Messages` still has two incompatible definitions

Severity: major. Files: harness.md "The typed message log"; beyond.md "Coverage".

Evidence: both files say the trait lives in `icedwright-types`, and they define it differently. harness.md has `const VARIANTS: &'static [&'static str]; fn variant_index(&self) -> usize;`. beyond.md has `fn variants() -> &'static [VariantPath]; fn variant(&self) -> VariantPath;` and says the derive builds nested tables in a `LazyLock`. Code written against one does not compile against the other. The `const` form also cannot be derived for harness.md's own example: the parent's `const VARIANTS` would have to concatenate `editor::Message::VARIANTS` and build `"Editor::Insert"` strings in const context, which stable Rust supports only through const-generic byte-array tricks, and not at all for a generic message enum. review.md's ruling ("a constant list of variant names and a discriminant index") reads like the harness.md form. Note that harness.md's example has no `#[messages(nested)]` on `Editor`, so it would count `Editor` as one variant.

Fix: adopt beyond.md's function form in both files and in review.md's wording. `fn variants() -> &'static [VariantPath]` is backed by a `static` for flat enums and a `LazyLock` for nested ones; keep `variant_index` as an extra method if coverage wants a dense index. Add `#[messages(nested)]` to harness.md's example.

### Conversions between `icedwright-types` and iced types cannot be `From` impls where the plan puts them

Severity: major. Files: actions.md "Public API" prose (`From<iced::Point> for Logical<Point>` exists); harness.md "Time and units" ("conversions ... happen at the harness boundary"); semantics.md (`RawRecorder` converts `iced_core::Rectangle`, `Vector`, `window::Id`); actions.md (`icedwright-check` converts `NamedKey` and `KeyCode` to iced's).

Evidence: `icedwright-types` deliberately has no iced dependency, so `Logical`, `Point`, `Rect`, `NamedKey` and the rest are foreign to every crate that also sees iced's types. `impl From<iced::Point> for Logical<icedwright_types::Point>` in `icedwright`, the probe or `icedwright-check` puts a foreign trait on a foreign type with only foreign parameters, which is E0117. The same goes for every `From` or `Into` in the other direction, and for `impl From<NamedKey> for iced::keyboard::key::Named`. So the snippet above, `.position(iced::Point::new(..))` through `impl Into<Logical<Point>>`, cannot compile, and every boundary conversion has to be written another way.

Fix: give `icedwright-types` an optional `iced` feature that depends on `iced_core` 0.14 and holds every conversion, both ways, as `From` impls (local types, so orphan-legal). The probe already depends on `iced_core`, so enabling the feature there adds nothing to the featureless probe's dependency set. The probe dependency check and the "depends on nothing but `serde`" wording should then say "and optionally `iced_core`". If the owner wants `icedwright-types` to stay iced-free, use local extension traits instead (`trait ToIced { type Iced; fn to_iced(self) -> Self::Iced; }` and `FromIced` in `icedwright-check`), and drop the `From<iced::Point>` claim and every `impl Into<Logical<..>>` parameter that a test would naturally feed an iced value.

## Minors

- Thiserror's `source` field. Severity: minor, but it does not compile as written. harness.md `HarnessError::RealTimer { source: &'static str }` with `#[error("{source} runs on real time")]`: thiserror treats a field named `source` as the error source and requires it to implement `std::error::Error`. Rename it `origin` or `component`.
- `CheckError` variants have no `#[error(..)]` attributes. Severity: minor. assertions.md. `#[derive(thiserror::Error)]` needs one on every variant (or `transparent`).
- `FormControl` is not a capability. Severity: minor. assertions.md `to_be_editable(self) where R: FormControl` and its compile-fail list name a trait that semantics.md no longer defines; locators.md gates `to_be_editable` on `Editable`. Use `Editable`.
- `to_have_level(self, level: NonZeroU16)` against `Scope::level(self, level: u16)`. Severity: minor. assertions.md and locators.md. Pick `u16` for both, as round two suggested.
- remote.md's `fail_task`. Severity: minor. `fail_task<N: TaskName>(.., error: <N::Output as Fallible>::Error) where N::Output: Fallible` treats `Fallible` as a trait on the output with an `Error` item. effects.md defines it on the name, with `Err`. Write `fail_task<N: Fallible>(&mut self, id: TaskId<N>, error: N::Err) -> Result where N::Err: Serialize + DeserializeOwned`. review.md's ruling also says "implemented for `Result<T, E>`"; reword it to "for every name whose output is a `Result`".
- The `Fallible` diagnostic. Severity: minor. effects.md promises that `fail::<PickFile>` prints `Fallible`'s `on_unimplemented` message. With only a blanket impl, rustc usually reports the unmet projection (E0271) instead. Let the trybuild `.stderr` decide, and word the docs from it. If the custom message matters, have `task_name!` emit `impl Fallible` directly for outputs written as `Result<..>`, and drop the blanket impl.
- `double_must_use`. Severity: minor. clippy's `double_must_use` (style, warn by default) fires on a `#[must_use]` function returning a `#[must_use]` type, and CI runs clippy with `-D warnings`. It hits `TaskName::task` and `external` (returning `Named`, which is `#[must_use]`), `Named::detail`, `Harness::builder` if `HarnessBuilder` is `#[must_use]`, `Audit::run` (returning `Result`), and `Environment::apply` if `HarnessConfig` is `#[must_use]`. Keep the attribute on the type only.
- Two `expect` functions. Severity: minor. Mixed harness and remote tests that glob both preludes get E0659 on a bare `expect`. Either keep `expect` out of `icedwright-remote`'s prelude when the `icedwright` feature is on, or document `remote::expect(..)`.
- `#[icedwright::test]` paths. Severity: minor. An attribute macro cannot be wrapped to receive `$crate`, so the expansion's `icedwright::__private::..` breaks under a renamed dependency. Accept `#[icedwright::test(crate = path)]`, as the probe derives do.
- `Frame::to_png` in `icedwright-types`. Severity: minor. A crate with no dependencies cannot encode PNG. Move `to_png` to `icedwright` as a free function or an extension trait.
- Units in the tree. Severity: minor. semantics.md says all tree geometry is logical, but `Node::bounds` is a bare `Rect`, not `Logical<Rect>`, while `text_size` is `Logical<f32>`. beyond.md writes `Logical<Rectangle>`, a type the types crate calls `Rect`. Use `Logical<Rect>` throughout, or say why the tree is exempt.
- Names that follow module paths. Severity: minor. Task names are now `notes::api::SaveNote`, so moving the type renames the task and silently stops `deny_unrouted("notes::api::*")` from matching (a warning only). Say this in the guide, or offer an optional `= "stable.name"` override in `task_name!`.
- Stale lines. Severity: minor. testing.md's probe-features row still writes `probe::task::<SaveNote, _>`. beyond.md comments `Duration::from_millis(500)` as "`icedwright::time::Duration`, the virtual type", which is now `VirtualDuration` (the call still compiles through `From<std::time::Duration>`). remote.md's `get_by_test_id(&mut self, id: impl IntoTestId)` should write `impl IntoTestId<'_>` to match locators.md.
- `Scope` returns `Self::With<Self::Role>`, not `Self`. Severity: minor. It works for every concrete caller, but a helper `fn named<S: Scope>(s: S) -> S { s.name("x") }` does not compile, because the trait cannot state `With<Self::Role> = Self`. Acceptable; document that generic helpers return `S::With<S::Role>`.

Verdict: changes needed

## Confirmation

Checked against review.md's "Round three" rulings and the plan files as they now stand.

- `Messages`: fixed. beyond.md and harness.md both define it in the function form in `icedwright-types` (`fn variants() -> &'static [VariantPath]`, `fn variant(&self) -> VariantPath`), and harness.md's "Interfaces" lists that form. One small drift is left: beyond.md adds `fn variant_index(&self) -> usize` and harness.md's copy omits it. Copy the method across, or replace harness.md's block with a reference to beyond.md.
- iced conversions: fixed. harness.md, actions.md and semantics.md put every conversion (`Size`, `Point`, `Rectangle`, `Vector`, `Pixels`, `NamedKey`, `KeyCode`, `ModifierSet`) in `icedwright-types` behind its optional `iced` feature as ordinary `From` impls. The probe and `icedwright-check` enable the feature. This is orphan-legal, because the icedwright side of every impl is local to `icedwright-types`.
- Thiserror `source` field: fixed (`RealTimer { component }`).
- `CheckError`: fixed. Every variant has `#[error(..)]` or is `transparent` with `#[from]`.
- `FormControl`: fixed. It is gone; `to_be_editable` is gated on `Editable` (semantics.md, locators.md).
- `fail_task`: fixed. It is `fail_task<N: Fallible>(&mut self, id: TaskId<N>, error: N::Err)` in both effects.md and remote.md.
- `double_must_use`: not resolved, minor. `#[must_use]` is still on functions whose return type is already `#[must_use]`: `TaskName::task`, `Named::detail` and `Named::external` (`Named` is `#[must_use]`), the `HarnessConfig` builder methods (`HarnessConfig` is `#[must_use]`), and `Audit::run` (it returns a `Result`). With clippy's `-D warnings` this fails CI. It is a mechanical removal: keep the attribute on the types, and use it on functions only where the return type is not already `#[must_use]`.

Nothing new that would not compile or is clearly unidiomatic. No blockers or majors remain.

Verdict: approve
