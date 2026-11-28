# Round 2 review: idiomatic Rust and type-level design

Reviewer lens: does the typed API compile as written, does it give the errors it promises, and is it pleasant to use. Nothing else. Claims about iced were checked against `iced-0.14.0`, `iced_program-0.14.0` and `iced_core-0.14.0` in the local registry; claims about rustc and Cargo come from how coherence, method probing, opaque types and the 2024 edition capture rules work on current stable.

The short version: the role-type design is sound and most of the coherence reasoning in the plan is right (`From<R> for Role` inside the probe, the blanket `IntoTestId` for `T: TestId` beside the string impls, and the refusal of `From<Locator<R>> for Locator<AnyRole>` are all correct). But the test helpers in every file return or accept `impl iced::Program<State = .., Message = ..>`, and through that type no `Harness` method can be called, so almost every example in the plan fails to compile. That is the one blocker. The majors are mostly drift between files on the same type (three spellings of the role bound, two shapes of `Messages`, two task-name macros, three homes for the chord grammar) and a few places where the promised compile-time check or error message is not what rustc will actually produce.

## Snippets

Each snippet uses the API exactly as the plan defines it.

### Two handles, and `expect` consuming one

```rust
let mut save = ui.get_by_role(role::Button).name("Save");
save.click()?;
save.click()?;                                   // fine: actions take &mut self
expect(save).to_be_disabled()?;                  // fine: last use of `save`, moved in
let mut from = ui.get_by_role(role::TextBox).name("From");
let to = ui.get_by_role(role::TextBox).name("To"); // second &mut borrow of `ui`
from.fill("a")?;                                 // E0499: `ui` borrowed mutably twice
```

The first four lines compile under NLL: `save` holds `&mut ui` until its last use, and `expect(save)` ends it. The last three do not, and cannot, because `Handle` holds `&'h mut Harness<P>`. That is the right trade for a synchronous harness, and the plan already designs around it (`drag_to` takes a locator, not a handle). The guide must say "keep `Locator`s, bind a handle per statement", and show the E0499 text, because every new user will hit it in the first hour.

### A test helper that returns the program behind `impl Program`

```rust
fn harness(dir: &TempDir)
    -> icedwright::Result<Harness<impl iced::Program<State = Notes, Message = Message>>> { .. }

let mut h = harness(&dir)?;
h.get_by_role(role::ListItem).name("Garden plan").click()?;
// E0599: the method `get_by_role` exists for struct `Harness<impl Program<..>>`,
// but its trait bounds were not satisfied: `<impl Program<..> as Program>::Renderer: Headless`
```

Does not compile. See the blocker below.

### A capability the role lacks

```rust
ui.get_by_role(role::Button).name("Save").check()?;
```

Does not compile, as intended. With `impl<'h, P, R: Checkable> Handle<'h, P, R> { fn check(..) }` rustc reports E0599 ("the method `check` exists ... but its trait bounds were not satisfied") and lists `role::Button: Checkable` as an unmet bound. It does not render the `#[diagnostic::on_unimplemented]` message there; that attribute drives E0277. So the note "narrow with `.as_role::<role::CheckBox>()`" that locators.md and semantics.md promise will not appear. Moving the bound onto the method (`fn check(&mut self) -> Result<ActionReport> where R: Checkable` in one impl for every `R`) turns the failure into E0277 on `Button: Checkable`, which does show the custom message.

### Failing a task

```rust
ui.tasks().fail::<SaveNote>(ApiError::Timeout)?;           // E0107: expected 3 generic arguments
ui.tasks().fail::<SaveNote, _, _>(ApiError::Timeout)?;     // compiles
```

The first line is what anyone writes; it does not compile because `fail<N, T, E>` cannot be partially turbofished. effects.md's own prose already writes `fail::<SaveNote, _, _>`. A fix is below.

### Locating an untyped locator

```rust
let saved = get_by_text("Saved");
expect(ui.locate(&saved)).to_be_visible()?;
expect(ui.locate("Saved")).to_be_visible()?;
```

Compiles against locators.md (`locate<R: RoleKind>(impl IntoLocator<R>)`; the `&str` case infers `R = AnyRole` from the single matching impl). Does not compile against harness.md (`locate<R: RoleType>(&Locator<R>)`), because `AnyRole` is not a `RoleType` and `&str` is not a `&Locator`. The two files define the same method differently.

### Typed and string test ids through one parameter

```rust
get_by_test_id(Ids::TodoList);
get_by_test_id("todo-list");
get_by_test_id(format!("delete-{id}"));
```

Compiles. `impl<T: TestId> IntoTestId<'_> for T` does not overlap `impl IntoTestId<'a> for &'a str`, `String` or `Cow<'a, str>`: `TestId` is local to the probe, the string types are foreign and not fundamental-wrapped local types, so no crate can add `TestId` for them and rustc accepts the negative reasoning. The featureless probe keeps `TestId`, the role types and `Named<N, F>` (a `PhantomData<fn() -> N>` plus the future), all zero-sized or transparent, so this costs nothing in a release build.

### `sel!` in a test crate that depends only on `icedwright`

```rust
use icedwright::prelude::*;
let delete = sel!(r#"role=button[name="Delete"]"#);
// expands to icedwright_locator::__private::..  -> E0433: unresolved crate `icedwright_locator`
```

Does not compile as specified: locators.md says the macro emits paths through `icedwright_locator::__private`, but a test crate's dependency is `icedwright`, not `icedwright-locator`.

### A remote test returning its own error

```rust
fn adding_an_item_in_the_real_app() -> Result<(), RemoteError> {
    let mut app = RemoteApp::launch(command, RemoteConfig::default())?;
    expect(app.get_by_role(role::ListItem).name("Milk")).to_be_visible()?; // E0277
    Ok(())
}
```

Does not compile: assertions.md says every matcher returns `icedwright::Result`, and there is no `From<icedwright::Error> for RemoteError` (remote.md goes the other way). Worse, `expect` lives in `icedwright-check`, which cannot name `icedwright::Error` at all.

### `?` on an ordinary error inside a test

```rust
#[test]
fn imports_a_file() -> icedwright::Result {
    let text = std::fs::read_to_string("tests/data/plan.md")?;   // E0277: no From<io::Error>
    ..
}
```

Does not compile, and cannot be fixed by adding `impl<E: std::error::Error + Send + Sync + 'static> From<E> for icedwright::Error`, because `icedwright::Error` is itself an `Error` and that impl overlaps `impl<T> From<T> for T`.

### Iterating over every match

```rust
for mut row in ui.locate(&rows).all() { row.click()?; }   // cannot exist
```

`review.md` asks for `IntoIterator` on `all()`, but every item would hold `&mut ui` at once: a lending iterator, which `Iterator` cannot express. The design that works is below.

## Blockers

### `impl Program<..>` hides the bounds every `Harness` method needs

Severity: blocker. Files: harness.md, "Building a harness" and "Coming from iced_test"; beyond.md, "The test macro" (`launch`, the test parameters, the expansion, `Audit::run`); tooling.md (`program`, the recorder output); snapshots.md (`ui: &mut Harness<impl Program>`).

Evidence: every method on `Harness<P>` sits in `impl<P> Harness<P> where P: iced::Program + 'static, P::Message: Clone + Debug, P::Renderer: Headless`. An opaque or argument-position `impl iced::Program<State = Notes, Message = Message>` exposes only the bounds written on it plus those `Program` declares (`iced_program-0.14.0/src/lib.rs:27` declares `Renderer: Renderer`, not `Headless`). So `<impl Program as Program>::Renderer: Headless` is unprovable at every call site, and for `Harness<impl Program>` (snapshots.md) `Message: Clone + Debug` is too. Every helper in harness.md, beyond.md's `launch` and every `#[icedwright::test]` parameter written as `&mut Harness<impl iced::Program<..>>` fails with E0599. `notes::program` returning `iced::Application<impl Program<.., Theme = iced::Theme>>` has the same gap. The concrete renderers do implement it (`iced_renderer-0.14.0/src/fallback.rs:680`, `iced_tiny_skia-0.14.1/src/lib.rs:434`), so the problem is purely that the opaque type hides it.

Fix: give the bounds a name, using associated type bounds in a supertrait, which are implied wherever the trait is (stable since 1.79):

```rust
pub trait TestProgram:
    iced::Program<Message: Clone + std::fmt::Debug, Renderer: iced::advanced::renderer::Headless> + 'static
{
}
impl<P> TestProgram for P
where
    P: iced::Program<Message: Clone + std::fmt::Debug, Renderer: iced::advanced::renderer::Headless> + 'static,
{
}

fn harness(dir: &TempDir) -> icedwright::Result<Harness<impl TestProgram<State = Notes, Message = Message>>>;
```

`impl TestProgram<State = .., Message = ..>` is legal because associated type bindings may name a supertrait's associated types. Put `TestProgram` in the prelude, use it in every `impl` block, in `Harness<P: TestProgram>`, in `Audit::run(&self, harness: &mut Harness<impl TestProgram>)`, in `Explore<P>`, and in the test macro's generated signatures, and change every snippet. Add a compile-pass trybuild case for exactly this helper shape, since it is the first thing the guide shows.

## Majors

### The role bound is spelled three ways, and one default violates its own bound

Severity: major. Files: actions.md "Public API"; assertions.md "Public API"; snapshots.md (`semantic_yaml`, `screenshot`); harness.md "Public API"; remote.md (`RemoteHandle`, `RemoteApp::locate`).

Evidence: semantics.md defines `RoleKind` (every role type and `AnyRole`) and `RoleType` (known roles only). actions.md, assertions.md and snapshots.md write `R: role::Role`, which is the runtime enum, not a trait, so those impl blocks do not compile. harness.md's `locate<R: RoleType>(&mut self, locator: &Locator<R>)` cannot accept a `Locator<AnyRole>` (see the snippet above). remote.md declares `RemoteHandle<'c, R: RoleType = AnyRole>`, a default that does not satisfy its own bound, so `get_by_text(..) -> RemoteHandle<'_, AnyRole>` is rejected; it also offers `as_role` on every `R`, unlike `Handle`.

Fix: `R: RoleKind` on `Handle`, `RemoteHandle`, `Expectable::Role` and every action, matcher and snapshot impl; `locate<R: RoleKind>(&mut self, locator: impl IntoLocator<R>)` on `Harness`, `WindowRef` and `RemoteApp`; `as_role` only on `AnyRole` handles everywhere. actions.md's "sealed `role::Role`" in its Interfaces section and assertions.md's become `RoleKind`.

### Capability gating will not produce the promised error text, and one method name collides

Severity: major. Files: locators.md "Handle and as_role" and "Edge cases"; actions.md "Public API"; assertions.md "Locator matchers"; semantics.md "Role types and capabilities".

Evidence: capability methods live in inherent impls bounded on the type parameter (`impl<'h, P, R: Checkable> Handle<'h, P, R>`). Calling one on the wrong role is a method-probe failure, E0599, whose note lists unmet bounds but does not render `#[diagnostic::on_unimplemented]` messages, which apply to E0277. The same holds for `as_role` on a typed handle: it is an inherent method on `Handle<'h, P, AnyRole>`, so the error is "no method named `as_role` found for `Handle<.., Button>`", with no note at all. The trybuild `.stderr` files will capture whatever rustc prints, so the tests pass while the promise in the edge-case table ("the `on_unimplemented` note naming the capability and suggesting `as_role`") is false.

Separately, semantics.md says `Ranged` gives `to_have_value(number)` and assertions.md defines `to_have_value(TextMatch)` on `Editable`. Two inherent methods with one name in impls whose bounds rustc cannot prove disjoint is E0592, and here they are not even disjoint: `SpinButton` is both `Editable` and `Ranged`.

Fix: put each capability method in the impl for every `R: RoleKind` with a method-level `where R: Checkable` clause, so the failure is E0277 and the custom message shows. Do the same for `as_role` with a sealed `trait Untyped: RoleKind {}` implemented only by `AnyRole`, carrying its own `on_unimplemented` ("this handle already has role `{Self}`; call `.any_role()` first"). The cost is that rustdoc and completion list `check` on every handle; the `where` clause is visible in both, which is acceptable. For values, use one `to_have_value(impl Into<ValueMatch>)` with `From<&str>`, `From<TextMatch>` and `From<f64>` for `ValueMatch`, gated `where R: HasValue` (a capability implied by `Editable` or `Ranged` through the role table), or name the numeric one `to_have_numeric_value`. Pin the chosen messages with trybuild.

### `expect` in `icedwright-check` cannot return `icedwright::Result`

Severity: major. Files: assertions.md "Public API" and "Interfaces"; remote.md "Interfaces" paragraph and its examples.

Evidence: assertions.md says `expect`, `Expect` and `Expectable` are provided for both the harness and the remote client, remote.md says `expect` is "the same free function from `icedwright-check`", and assertions.md says every matcher returns `icedwright::Result`. `icedwright-check` sits below `icedwright` in the graph (testing.md, "Crates and macros under test"), so it cannot name `icedwright::Error`. The remote example returning `Result<(), RemoteError>` also cannot `?` an `icedwright::Error`.

Fix: carry the error type on the subject:

```rust
pub trait Expectable {
    type Role: RoleKind;
    type Driver: Driver;
    type Error: From<ExpectError>;
    fn into_parts(self) -> (Self::Driver, Locator);
}
impl<S: Expectable> Expect<S> {
    pub fn to_be_visible(self) -> Result<(), S::Error>;
}
```

`Handle` sets `Error = icedwright::Error`, `RemoteHandle` sets `Error = RemoteError`, and each crate implements `From<ExpectError>` for its own error. Mixed tests still use one `?` through the existing `From<RemoteError> for icedwright::Error`.

### Tests cannot `?` ordinary errors

Severity: major. Files: harness.md "Errors"; review.md "API shape" (tests return `icedwright::Result`).

Evidence: `icedwright::Error` implements `std::error::Error`, so a blanket `From<E: Error>` overlaps `From<T> for T`. `Other(#[from] Box<dyn Error + Send + Sync>)` only catches a value that is already that box; `?` performs one `From` conversion, so `io::Error`, `serde_json::Error`, `tempfile` errors and an app's own errors do not convert. Every realistic test reads a fixture file or builds a temp dir.

Fix: keep `icedwright::Result<T>` for library calls and add a test-facing result in the anyhow style: `pub struct TestError(..)`, which deliberately does not implement `std::error::Error`, has `impl<E: std::error::Error + Send + Sync + 'static> From<E> for TestError`, and whose `Debug` downcasts to `icedwright::Error` and prints the full report, falling back to the error chain. `pub type TestResult = Result<(), TestError>;` is what tests and `#[icedwright::test]` return. Alternatively document `Result<(), Box<dyn Error>>` as the test return type, whose `Debug` forwards to the inner `Debug` and so keeps the report; that needs no new type and is the smaller change.

### Fallible task helpers need a turbofish nobody will guess

Severity: major. Files: effects.md "In the test" (`route_err`, `fail`, `fail_task`); beyond.md and remote.md, which copy the shapes.

Evidence: `fn fail<N, T, E>(&mut self, error: E) where N: TaskName<Output = Result<T, E>>` must be called `fail::<SaveNote, _, _>(..)`; `fail::<SaveNote>(..)` is E0107. `probe::task::<SaveNote, _>(future)` has the same stray `_`.

Fix: name the error type with a blanket trait, which E0207 allows because `T` and `E` are constrained through the projection:

```rust
pub trait Fallible: TaskName {
    type Ok: Send + 'static;
    type Err: Send + 'static;
}
impl<N, T, E> Fallible for N
where
    N: TaskName<Output = Result<T, E>>,
    T: Send + 'static,
    E: Send + 'static,
{
    type Ok = T;
    type Err = E;
}

pub fn fail<N: Fallible>(&mut self, error: N::Err) -> Result;
ui.tasks().fail::<SaveNote>(ApiError::Timeout)?;
```

For spawning, give `TaskName` a provided method, `fn task<F: Future<Output = Self::Output> + Send + 'static>(future: F) -> Named<Self, F> where Self: Sized`, so app code reads `SaveNote::task(async { .. })` with no turbofish at all; keep `probe::task` as a thin alias if wanted. Put `#[diagnostic::on_unimplemented]` on `Fallible` ("`{Self}`'s output is not a `Result`").

### `task_name!` cannot detect duplicate strings the way it says, and the macro exists twice

Severity: major. Files: effects.md "Task names are types"; beyond.md "Task rules and fakes before boot"; testing.md "Crates and macros under test" and "Compile-time guarantees".

Evidence: effects.md says the declarative macro "emits a private `const` per name, so two entries with the same string collide". A `macro_rules!` macro cannot turn a string literal into an identifier, so two entries with the same string produce two differently named constants and no error. Separately, effects.md defines `task_name!` (declarative, in the probe, syntax `pub ListNotes: Ty = "api.list";`), beyond.md uses `task_names!` with `pub api::List -> Ty = "api.list";`, and testing.md places `task_names!` in the proc-macro crate. The beyond.md form declares items at module paths, which a declarative macro cannot do for two entries sharing `api` without emitting `mod api` twice.

Fix: keep effects.md's declarative macro and syntax, and make the duplicate check a const assertion that works on stable:

```rust
const _: () = {
    const NAMES: &[&str] = &[$($name),*];
    assert!($crate::__private::all_distinct(NAMES), "two task names share one string");
};
```

with `all_distinct` a `const fn` comparing bytes in `while` loops. Have each generated struct derive `Debug, Clone, Copy, Default, PartialEq, Eq, Hash`, and drop `task_names!` from beyond.md and testing.md.

### Proc-macro paths and the shared grammars do not resolve as laid out

Severity: major. Files: locators.md "`sel!`"; actions.md "Keyboard"; testing.md "Crates and macros under test"; ci-release.md publish order; semantics.md "Typed test ids".

Evidence: a proc-macro crate can depend on ordinary crates, so running the real parser at compile time is fine. The problems are elsewhere. `sel!` emits `icedwright_locator::__private` paths, which do not resolve in a crate that depends only on `icedwright` (snippet above), and the same applies to `icedwright-remote` users. `#[derive(TestId)]` has the mirror problem when used as `icedwright::TestId` from a crate without a direct probe dependency (beyond.md does this). The chord grammar has three homes: actions.md `include!`s a dependency-free file into `icedwright-check` and the macro crate; ci-release.md has the macro crate depend on `icedwright-check` (which pulls `iced_core` and the semantics stack into the host build); testing.md has it depend on "the chord table from `icedwright`", which is a Cargo cycle because `icedwright` depends on `icedwright-macros` to re-export it. The probe's derive crate is called `icedwright-probe-derive` in semantics.md and `icedwright-probe-macros` everywhere else.

Fix: each facade crate defines a thin declarative wrapper that passes its own path in, the usual idiom:

```rust
// in icedwright, and likewise in icedwright-remote
#[macro_export]
macro_rules! sel {
    ($s:literal) => { $crate::__private::sel_impl!($crate, $s) };
}
```

and the proc macro emits `#path::__private::..`. Derives take a `#[test_id(crate = ..)]` override and default to `::icedwright_probe`, which the facade re-exports under `__private`. Put both grammars, selector and chord, in one small `icedwright-grammar` crate with no iced dependency that `icedwright-locator`, `icedwright-check` and `icedwright-macros` all depend on, so the host build stays light and there is no `include!` or cycle. Settle the derive crate's name once.

### `#[must_use]` is placed where it does nothing, and `AuditReport` warns on the happy path

Severity: major. Files: assertions.md "Expectations that are not about widgets"; beyond.md "Accessibility audits".

Evidence: assertions.md writes `#[must_use]` on `impl` blocks for `MessagesExpect`, `TasksExpect`, `ClipboardExpect`, `WindowsExpect` and `StateExpect`. On an impl block the attribute has no effect and rustc warns about it (`unused_attributes`), which the workspace's `-D warnings` turns into a build error, while the five types themselves stay unmarked, so `ui.expect_messages().since(mark);` is silent. Conversely `AuditReport` is `#[must_use]`, so beyond.md's own example `Audit::wcag22_aa().allow(..).assert(ui)?;` warns and fails under denied warnings.

Fix: put `#[must_use = ".."]` on the five struct definitions; leave `AuditReport` unmarked, or have `assert` return `Result<(), AuditError>` and `run` return the report. Add the five types to the `unused_must_use` trybuild case.

### `Messages` cannot work from `tests/` as specified, and has two shapes

Severity: major. Files: harness.md "The typed message log"; beyond.md "Coverage"; README crate table.

Evidence: harness.md tells apps to write `#[cfg_attr(test, derive(icedwright::Messages))]`. `cfg(test)` is set only when the library is compiled as its own unit-test binary; integration tests in `tests/`, where harness tests live, link the library without it, so `P::Message: Messages` is false there and `coverage()` and `cover_messages()` do not compile. effects.md makes exactly this point about `mockall`. The trait also has two definitions: `const VARIANTS: &'static [&'static str]` plus `fn variant(&self) -> &'static str` (harness.md) and `fn variants() -> &'static [VariantPath]` plus `fn variant(&self) -> VariantPath` (beyond.md). The `const` form with `#[messages(nested)]` has to concatenate another type's constant slice and build `"Editor::Insert"` strings in const context, which is possible on stable only with const-generic byte-array tricks and breaks on generic message enums. The README already puts `#[derive(Messages)]` in `icedwright-probe-macros`.

Fix: define the `Messages` trait in the probe and the derive in `icedwright-probe-macros`, always on like `TestId` (it is a `match` and a static table), so the app derives it unconditionally and integration tests see it. Use beyond.md's function form, backed by a `static` built once (`LazyLock`) for nested enums.

### `HarnessConfig` is generic but used without its parameter

Severity: major. Files: beyond.md "Fixtures" (`Environment::apply`), "Task rules and fakes before boot" (`hold_saves`), "Component tests" (`Mount::with_config`), and the expansion.

Evidence: harness.md defines `HarnessConfig<P>` (generic so that task rules can match `P::Message`). beyond.md writes `HarnessConfig` bare in three signatures, which is E0107. `config.tasks.hold::<api::Save>()` also reaches into a field where harness.md offers `tasks(self, impl FnOnce(&mut TaskRules<P>))`.

Fix: `pub fn apply<P: TestProgram>(&self, config: HarnessConfig<P>) -> HarnessConfig<P>`; the `config` hook is generic, `fn hold_saves<P: TestProgram>(config: HarnessConfig<P>) -> HarnessConfig<P>`, matching the by-value builder style; `Mount::with_config(self, config: HarnessConfig<MountProgram<Props, M>>)`. Make `HarnessConfig`'s fields private if it keeps one builder method per field, since public fields plus builders give two ways to do one thing and every new field becomes a breaking change.

### `to_satisfy` needs a higher-ranked bound

Severity: major. Files: assertions.md "Public API" and "Custom matchers".

Evidence: `pub fn to_satisfy(self, matcher: impl Matcher<NodeView<'_>>)`. In argument position `'_` becomes a fresh lifetime parameter chosen by the caller, but the `NodeView`s are made inside the call from a tree the retry loop borrows locally, so the implementation cannot pass them to the matcher and will not borrow-check.

Fix: `matcher: impl for<'v> Matcher<NodeView<'v>>`, or simpler, drop the type parameter for node matchers: `trait NodeMatcher { fn check(&self, view: &NodeView<'_>) -> Outcome; }`. The `RowCount` example already implements it for every lifetime, so it keeps working.

### The semantic tree is not serde-serialisable with these field types

Severity: major. Files: semantics.md "The node".

Evidence: semantics.md says `SemanticTree` is "plain data: `Clone`, `Send`, serde-serialisable". `Node::bounds` and `visible_bounds` are `iced_core::Rectangle`, which has no serde impls in 0.14 (only `window::Id` has one, behind a feature), and the orphan rule forbids adding them. `Kind::Annotated(&'static str)` and `Kind::Component(&'static str)` cannot implement `DeserializeOwned`, and `yaml::read` and the trace reader produce trees from text.

Fix: use `icedwright_protocol::Rect` and the protocol's window ordinal in `Node` (they already exist for exactly this reason), convert at the edge, and make the kinds `Cow<'static, str>`.

## Minors

- Derived traits add bounds on phantom parameters. Severity: minor. effects.md derives `Clone, Copy, PartialEq, Eq, Hash` on `TaskId<N>` and `Clone` on `fake::Calls<Req, Resp>`; the derives require `N: Copy` and `Req: Clone, Resp: Clone`, so `TaskId<SaveNote>` is not `Copy` unless `task_name!` happens to derive it. Write these by hand, as locators.md already does for `Locator`.
- Derives that do not compile or give the wrong value. Severity: minor. actions.md `#[derive(Default)] Click` fails (`NonZeroU16` and `mouse::Button` have no `Default`, checked in `iced_core-0.14.0/src/mouse/button.rs`); snapshots.md `#[derive(Default)] Screenshot` would give a threshold of 0 and a black mask, not the documented 0.1 and `#FF00FF`; `#[derive(Eq)] Frame` fails because `ScaleFactor` wraps `f32`. Implement `Default` by hand and drop `Eq`.
- `thiserror` field syntax. Severity: minor. locators.md `#[error("{locator} matched {} nodes ..", matches.len())]` must be `.matches.len()`.
- `TextMatch` has public fields. Severity: minor. locators.md. `pub pattern: Pattern` with `Pattern::Regex(regex::Regex)` puts the `regex` crate in the public API and cannot hold the invalid pattern the text says is "kept as its source". Make the fields private, store a private `Result<Regex, String>` plus the source, and mark `Pattern` `#[non_exhaustive]` if it stays public.
- `level(NonZeroU16)` forces an `unwrap` on users. Severity: minor. locators.md and semantics.md. `.level(NonZeroU16::new(2).unwrap())` is the call people will write, against the no-`unwrap` rule. Take `u16` and let 0 fail resolution with a diagnosis, or offer a `Level` newtype with `const fn new(n: u16) -> Level` that rejects 0 at compile time inside a `const` block.
- Edition 2024 capture rules. Severity: minor. locators.md `all<'t>(&self, tree: &'t SemanticTree) -> impl Iterator<..> + 't` and effects.md `call_async -> Named<N, impl Future + Send + 'static>` now capture `&self`'s lifetime too. Write `+ use<'t, R>` and `+ use<N, Req, Resp>` so the intent is explicit and callers are not tied to the borrow.
- `all()` over handles. Severity: minor. review.md "Standard traits". The working design: `Handle::all(self) -> Result<Vec<Locator<R>>>` (each `nth(i)`, resolved now), then `for row in ui.locate(&rows).all()? { ui.locate(row).click()?; }`. `Vec` is `IntoIterator`, which meets the ruling without a lending iterator.
- Hand-mirrored builder methods. Severity: minor. locators.md "Handle and as_role", remote.md, harness.md `WindowRef`. Every `Locator` method is copied by hand onto `Handle`, `RemoteHandle` and `WindowRef`, and the copies have already drifted (remote's `as_role`). One `pub trait Scope: Sized { type Role: RoleKind; type With<R2: RoleKind>; fn map<R2: RoleKind>(self, f: impl FnOnce(Locator<Self::Role>) -> Locator<R2>) -> Self::With<R2>; }` with the builder methods as provided methods, in the prelude, removes the duplication.
- `as_role::<R>()` against `get_by_role(R)`. Severity: minor. Taking the zero-sized value, `.as_role(role::CheckBox)`, matches `get_by_role(role::CheckBox)` and removes the only turbofish in an everyday test. Keep the turbofish form callable too if wanted; they are the same signature with `role: R`.
- `drag_to` signatures. Severity: minor. actions.md `drag_to(&mut self, target: impl IntoLocator)` is missing the trait's type parameter (`impl IntoLocator<A>` with `A: RoleKind`); remote.md's `&Locator<impl RoleType>` excludes untyped targets.
- `role::Option` shadows `std::option::Option`. Severity: minor. semantics.md. Inside `pub mod role` the `macro_rules!` table generates `pub struct Option;`, and the same module declares `const ROLE: Option<Role>`, which then names the struct. Generated code must write `::core::option::Option`. A user's `use icedwright::role::*;` also shadows it. Rename the role type `ListOption`, or document "never glob-import `role`" and check it with a clippy `disallowed` rule.
- Prelude name clashes. Severity: minor. `matrix::ScaleFactor` (constants `X1`, `X2`) and `units::ScaleFactor` (`ONE`, `TWO`, `new` returning `Result` in harness.md and `Option` in actions.md) are two types with one name; `matrix::Theme` meets `iced::Theme`; `Key` means an annotation key, an input key and iced's key; `Screenshot` is both the options builder and a protocol request; `WindowRef` is both the harness borrow and remote's window argument. Use one `ScaleFactor`, and rename the rest before they reach the prelude.
- The virtual `Duration` newtype. Severity: minor, and an over-engineering point. A duration has no clock domain, so `h.advance(TOAST_TIMEOUT)` with the app's own `std::time::Duration` constant failing to compile catches no bug. Keep the distinct `Instant`, which is where the mix-up happens, and either use `std::time::Duration` or accept `impl Into<Duration>` with `From<std::time::Duration>`. `VirtualDuration` (actions.md, assertions.md) and `icedwright::time::Duration` (harness.md) are the same type under two names.
- `Physical<T>(pub T)`. Severity: minor. harness.md says physical values "only come from multiplying a `Logical` by a `ScaleFactor`", but a public field lets anyone write `Physical(size)`. Make the field private with a `new` documented as the escape hatch, or drop the claim.
- `message!` guards. Severity: minor. assertions.md stores `fn(&M) -> bool`, so `message!(Message::Opened(id) if id == expected)` with a local `expected` is rejected (capturing closures do not coerce to `fn`). Store `Box<dyn Fn(&M) -> bool>`.
- Example bugs. Severity: minor. assertions.md `expect(..).to_be_hidden().during(..)` calls `during` on a `Result`; the order is `expect(..).during(..).to_be_hidden()`. beyond.md `node.name.as_str()` is on `Option<String>`; use `node.name.as_deref()`. beyond.md `Rectangle<Logical>` names a generic struct without its parameter.
- `TraceWriter::ordinal<K: IdKind>(raw: K::Raw)`. Severity: minor. tooling.md. `K` cannot be inferred from a projection, so every call needs a turbofish. Key the trait on the raw id type: `fn ordinal<I: RawId>(&mut self, raw: I) -> I::Ordinal`.
- Remote protocol versioning. Severity: minor, over-engineering. remote.md. `Version<const MAJOR: u16, const MINOR: u16>` plus `ProtocolVersion` gives nothing over `pub const PROTOCOL: (u16, u16)`, because the check is a run-time handshake between two binaries. testing.md's compile-fail case "a protocol version mismatch between constants used on both sides" cannot exist, and "two requests with the same `METHOD`" is only checkable with a central list and a const assertion like the task-name one above. Say so, or drop those cases.
- `mockall` and borrowed futures. Severity: minor. remote.md `Transport::send(&mut self) -> BoxFuture<'_, ..>`: `mockall` cannot return non-`'static` values other than plain references, so `MockTransport` will not generate. Return `BoxFuture<'static, ..>` from a transport that owns its stream behind an `Arc<Mutex<..>>`, or keep `Transport` synchronous and wrap it.
- Error folding details. Severity: minor. harness.md "Errors". `ActionError` also wraps the locator error, so a locator failure reaches `icedwright::Error` by two paths; pick one. Struct variants such as `Hung { step, since_progress }` need `#[non_exhaustive]` on the variant too if fields may be added. `AuditError` and `ExploreError` do not reach `Other(Box<dyn Error>)` through `?`; their crates must add `impl From<AuditError> for icedwright::Error`, which the orphan rule allows because `AuditError` is local there.
- Fixture assertion in const context. Severity: minor. beyond.md "Expansion". `icedwright::__private::assert_fixture::<FakeApi>()` inside `const _: () = { .. }` must be a `const fn` (trait bounds on const fn generics are stable); say so, or the expansion is an error unrelated to fixtures.
- `Mount` derefs to `Harness`. Severity: minor. beyond.md. `Deref` as inheritance is discouraged by the API guidelines; it works here and reads well (`m.get_by_role(..)`), so keep it, but say it is deliberate and do not add `Mount` methods whose names shadow `Harness`'s.
- `tree(&mut self) -> Result<&SemanticTree>`. Severity: minor. harness.md. The returned borrow keeps the harness mutably borrowed, so `let t = h.tree()?; h.now();` fails. Returning `Arc<SemanticTree>` (cheap, the harness keeps one per generation) removes the friction for tests and tools.
- `fonts!` and `unsafe_code`. Severity: minor. snapshots.md. The expansion contains `#[unsafe(export_name = ..)]`, which the `unsafe_code` lint covers, so a test crate with `#![forbid(unsafe_code)]` may reject it; document it. "Exactly once" also depends on the linker extracting both archive members that define the symbol, which holds for the test-file-plus-`mod common` case the plan describes but not necessarily for two declarations in two rlibs; the `fonts-twice` fixture should use two rlibs.
- Derived `TestId` character check. Severity: minor. semantics.md. The derive can check only the literal parts of `#[test_id("delete-{0}")]`; the `Display` output of the field is run-time data. Say that the run-time value is checked when the annotation is reported.
- `RuleId` is typed in remote.md (`RuleId<T>`) and untyped in effects.md. Severity: minor. Pick one; untyped is enough, since removing a rule needs no output type.

## What is right and should stay

The sealed `RoleKind`/`RoleType` split, `PhantomData<fn() -> R>` with hand-written impls on `Locator`, role types as zero-sized values passed to `get_by_role`, `IntoLocator<R>` with single-impl inference for `&str`, `Payload` keeping type erasure private behind `TypeId::of::<N>()`, `StepBuilder<'w>` borrowing the writer so a closed step cannot be written to, `ConnectionExt` as a blanket typed layer over an object-safe `Connection`, `trace_state` existing only `where P::State: Debug`, `coverage()` existing only `where P::Message: Messages`, and `TraceConfig::from_env` taking the environment as a function are all idiomatic and compile in principle.

Verdict: changes needed
