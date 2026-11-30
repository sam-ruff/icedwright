# Beyond Playwright

This part covers what a test author touches before and after the harness: the `#[icedwright::test]` macro that turns one test function into a named test per window size, theme, scale factor and locale, and four features Playwright does not have, which are accessibility audits, property-based exploration, interaction and message coverage, and component tests. All of it runs inside an ordinary `cargo test` binary on the synchronous harness from [harness.md](harness.md), so `cargo test dark` runs every dark-theme combination and nothing else. Mistakes the type system can catch fail the build: a parameter that is not a fixture, an unknown theme in a matrix, allowing an audit rule that does not exist, a message of the wrong type in a component test. But iced 0.14 limits what the audit can know at run time. Only `text_input` and `text_editor` report themselves as focusable (`iced_widget-0.14.2/src/text_input.rs:691`, `text_editor.rs:1097`), no widget except `combo_box` handles `key::Named::Tab`, and a plain button reports a container, so it has no button role until it is annotated ([semantics.md](semantics.md)). The keyboard rules say so plainly rather than hiding it.

Each crate here has its own `thiserror` error enum, `#[non_exhaustive]` (`FixtureError` in `icedwright`, `AuditError`, `ExploreError`), folded into `icedwright::Error` with `From`, so `?` works in any test returning `icedwright::Result`. The `From` impls for audit and exploration errors live in those crates, which the orphan rule allows because the error type is local. `#[must_use]` sits on every handle, expectation, builder and report type and on functions returning them, never on impl blocks. Builders take `self` and return `Self`, and every public type implements `Debug`. Every harness API here is bounded by `TestProgram` ([harness.md](harness.md)), the trait that carries `Program` plus the headless-renderer and message bounds, so a helper written as `&mut Harness<impl TestProgram<State = App>>` can call any harness method.

## The test macro

### API

`icedwright-macros` exports the attributes, re-exported from `icedwright` so a test file needs one dependency.

```rust
use icedwright::matrix::{Locale, Size, Theme};
use icedwright::units::ScaleFactor;

// on a test function
#[icedwright::test]
#[icedwright::test(app = path::to::launch)]
#[icedwright::test(app = launch, config = configure, matrix(
    sizes(Size::Phone, Size::Desktop, Size::Custom(1024, 700)),
    themes(Theme::Light, Theme::Dark),
    scales(ScaleFactor::ONE, ScaleFactor::X1_25, ScaleFactor::TWO),
    locales(Locale::EN_GB, Locale::AR),
    exclude(Size::Phone, ScaleFactor::TWO),
    pairwise,
))]

// on an inline module: every #[icedwright::test] inside inherits these
#[icedwright::suite(app = launch, config = configure, matrix(...))]
mod ui { ... }

// a named matrix reused across files
icedwright::matrix! { pub phone_and_desktop = sizes(Size::Phone, Size::Desktop), themes(Theme::Light, Theme::Dark) }
#[icedwright::test(app = launch, matrix = phone_and_desktop)]
```

The test body is a plain synchronous function, like every harness call. An `async fn` under the attribute is a compile error explaining that the harness blocks on its own runtime.

### Matrix axes are enums

```rust
pub mod matrix {
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub enum Theme { Light, Dark }

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub enum Size { Phone, Tablet, Desktop, Custom(u16, u16) } // 360x780, 768x1024, 1280x800 logical

    #[derive(Debug, Clone, PartialEq, Eq, Hash)]
    pub struct Locale(&'static str); // EN_GB, EN_US, DE, FR, AR, JA, ...; parse() is const and checks BCP 47 syntax
}
```

The scale axis uses `icedwright::units::ScaleFactor` from `icedwright-types`, whose named constants (`ONE`, `X1_25`, `X1_5`, `TWO`, `THREE`) and range-checked `const fn new` the matrix relies on. The macro resolves every axis value while it expands, using its own copy of the variant and constant names, and rejects anything else with a `syn::Error` spanned on the offending token: ``unknown theme `Dim`, expected `Theme::Light` or `Theme::Dark` ``, ``Size::Custom(0, 780): width must be at least 1``, ``scale 0.2 is outside 0.5 to 4.0``, ``locale "en_GB" is not a BCP 47 tag; did you mean "en-GB"?``. An unknown axis key (`colours(..)`) and a value of one axis in another (`themes(Size::Phone)`) are errors too. The generated code then names the real paths under `$crate::__private`, so the compiler checks again whatever the macro let through, and `ScaleFactor::new` and `Locale::parse` are `const fn` evaluated in `const` items, so an invalid custom value is a compile error even outside the macro.

### Fixtures

```rust
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not an icedwright fixture",
    label = "this parameter must implement `icedwright::Fixture`",
    note = "built-in fixtures: `&mut Harness<impl TestProgram>`, `TempDir`, `Environment`, `Locale`, `Seed`, `fake::Calls<Req, Resp>`",
)]
pub trait Fixture: Sized + 'static {
    /// Other fixtures this one is built from, as a tuple: `()`, `(TempDir,)`, `(TempDir, FakeApi)`.
    type Deps: FixtureSet;

    /// Runs before the program is built, so the program can be given the fixture.
    fn setup(deps: <Self::Deps as FixtureSet>::Refs<'_>, env: &Environment) -> Result<Self, FixtureError>;

    /// Runs once the harness exists, with its runtime, for fixtures that start async work.
    fn started(&mut self, runtime: &mut RuntimeRef<'_>) -> Result<(), FixtureError> {
        let _ = runtime;
        Ok(())
    }

    /// Runs after the test body, in reverse order of setup, before the harness finishes.
    fn teardown(self, outcome: &TestOutcome, runtime: &mut RuntimeRef<'_>) -> Result<(), FixtureError> {
        let _ = (outcome, runtime);
        Ok(())
    }
}

/// Implemented for tuples of fixtures up to eight long; sealed.
pub trait FixtureSet: sealed::Sealed { type Refs<'a>; }

#[derive(Debug, Clone, PartialEq)]
pub struct Environment {
    pub size: Size,
    pub theme: Theme,
    pub scale_factor: ScaleFactor,
    pub locale: Locale,
}

impl Environment {
    #[must_use]
    pub fn apply<P: TestProgram>(&self, config: HarnessConfig<P>) -> HarnessConfig<P>; // size, scale_factor, system_theme
}

#[derive(Debug)]
pub enum TestOutcome { Passed, Failed(String) }
```

A fixture names its dependencies in `Deps`, so `setup` receives them as typed references and cannot ask for one it did not declare. The macro checks every parameter at compile time: for each parameter type it emits a call to `$crate::__private::assert_fixture::<T>()`, a `const fn` with a `T: Fixture` bound (trait bounds on `const fn` generics are stable), inside a `const _: () = { .. };` item, using `quote_spanned!` at the parameter's span. A type that is not a fixture fails with the `on_unimplemented` message above pointing at that parameter. The one special case is `&mut Harness<impl TestProgram<..>>`, which the macro recognises by shape and builds from `app`. Dependencies are built in an order the macro cannot see (it has no type information), so `__private::run` builds them from a type map at run time; a cycle there is `FixtureError::Cycle { a, b }` naming both types, found on the first run of the test and on every run after.

Setup is synchronous because nothing is running yet: no program, no clock. A fixture that needs async work (a fake server task, a channel pump) does it in `started` or `teardown` through `RuntimeRef::block_on`, which is the harness's own `block_on` with the program type erased, so the future runs on the same current-thread, paused-clock runtime as the app's tasks and sees the same virtual time. A test without an `app` still gets a `RuntimeRef`, over a bare runtime built the same way.

The built-in fixtures:

| Type | What it is |
|---|---|
| `&mut Harness<impl TestProgram>` | the program from `app = ...`, booted with the `HarnessConfig<P>` the macro built |
| `TempDir` | `TempDir::for_test()`, under `target/icedwright/tmp/`, named after the test; teardown keeps it and prints its path when the test failed |
| `Environment`, `Locale` | the current combination, for apps that read the locale in their constructor |
| `Seed` | the exploration seed, derived from the test name unless `ICEDWRIGHT_SEED` says otherwise |
| `fake::Calls<Req, Resp>` | effects.md's fake for an app's own trait, so the program and the test share one handle |

The `app` and `config` functions are fixture-injected the same way, each parameter checked. `app` returns `impl TestProgram<..>`, and the test parameter is `&mut Harness<impl TestProgram<..>>`, an argument-position `impl Trait` that carries every bound the harness needs, so the unnameable program type from `iced::application(...)` never has to be written down.

### Task rules and fakes before boot

Boot tasks start inside `Harness::with_config`, before the test body runs, so anything that must hold, route or deny a task at boot has to be in place first. `config` takes the `HarnessConfig<P>` the harness will boot with, after `Environment::apply`, and returns it changed. It is generic over the program because `app`'s return type is opaque; the macro calls it with the program type inferred. Task names are types declared in the app with the probe's `task_name!` ([effects.md](effects.md)), so a rule for a task that does not exist does not compile, and a reply of the wrong type does not either.

```rust
// in examples/notes/src/api.rs, production code
icedwright_probe::task_name!(pub ListNotes: Result<Vec<NoteSummary>, ApiError>);
icedwright_probe::task_name!(pub SaveNote: Result<Note, ApiError>);
```

```rust
// in examples/notes/tests/autosave.rs
use notes::api::{ApiError, SaveNote};

#[derive(Debug, Clone)]
struct FakeApi(notes::fake::Handle); // a channel to the fake, cheap to clone

impl icedwright::Fixture for FakeApi {
    type Deps = ();
    fn setup(_: (), _: &Environment) -> Result<Self, FixtureError> {
        Ok(Self(notes::fake::Handle::new()))
    }
}

fn launch(api: &FakeApi, dir: &TempDir, env: &Environment) -> impl TestProgram<State = notes::App, Message = notes::Message> {
    notes::program(Box::new(api.0.clone()), Box::new(notes::fake::NoDesktop), dir.path().to_owned(), env.locale.clone())
}

fn hold_saves<P: TestProgram>(config: HarnessConfig<P>) -> HarnessConfig<P> {
    config.tasks(|t| {
        t.hold::<SaveNote>();
        t.deny_unrouted("notes::api::*");
    })
}

#[icedwright::test(app = launch, config = hold_saves, matrix(sizes(Size::Phone, Size::Desktop), themes(Theme::Light, Theme::Dark)))]
fn a_saved_note_says_so(ui: &mut Harness<impl TestProgram<State = notes::App, Message = notes::Message>>) -> icedwright::Result {
    ui.get_by_role(role::TextBox).name("Title").fill("Shopping")?;
    ui.advance(VirtualDuration::from_millis(500))?;
    expect(ui.get_by_text("Saving")).to_be_visible()?;
    ui.tasks().resolve::<SaveNote>(Ok(Note::saved("Shopping")))?;
    expect(ui.get_by_text("Saved")).to_be_visible()
}
```

`HarnessConfig::tasks` takes the typed task rules (`hold`, `route`, `fail` and the rest) plus name-pattern rules such as `deny_unrouted`, which need no output type; the system fakes have their own fields (`clipboard`, `platform`, `external_sources`). All are defined in [harness.md](harness.md) and [effects.md](effects.md) and installed before the first boot task is polled. A test can still change rules at run time through `ui.tasks()`.

### Expansion

The macro keeps the body as a private function and emits a module of the same name holding one `#[test]` per combination. Functions and modules live in different namespaces, so the two names do not clash, and the test path reads `a_saved_note_says_so::phone_dark`.

```rust
fn __icedwright_body_a_saved_note_says_so(
    ui: &mut Harness<impl TestProgram<State = notes::App, Message = notes::Message>>,
) -> icedwright::Result { /* body */ }

mod a_saved_note_says_so {
    use super::*;

    const _: () = {
        // each call spanned on one parameter of launch or the test
        icedwright::__private::assert_fixture::<FakeApi>();
        icedwright::__private::assert_fixture::<TempDir>();
        icedwright::__private::assert_fixture::<Environment>();
    };

    #[test]
    fn phone_light() -> icedwright::Result {
        const ENV: icedwright::__private::EnvConst = icedwright::__private::EnvConst {
            size: Size::Phone, theme: Theme::Light, scale_factor: ScaleFactor::ONE, locale: Locale::EN_GB,
        };
        icedwright::__private::run("a_saved_note_says_so::phone_light", ENV, |ctx| {
            let program = launch(ctx.get::<FakeApi>()?, ctx.get::<TempDir>()?, ctx.environment());
            let config = hold_saves(ctx.environment().apply(HarnessConfig::default()));
            let mut ui = ctx.launch(program, config)?; // Harness::with_config
            ctx.started(&mut ui)?;                     // Fixture::started for each fixture, in setup order
            let result = __icedwright_body_a_saved_note_says_so(&mut ui);
            ctx.finish(ui, result)                     // teardowns in reverse order, then Harness::finish
        })
    }
    // phone_dark, desktop_light, desktop_dark
}
```

`__private::run` makes the fixture context, runs the closure and returns its `icedwright::Result`. libtest prints a returned error with `{:?}`, and `Error`'s `Debug` is the human-readable report with the trace path. The test never sees a runtime or a clock: the harness creates both in `with_config` and drops them in `finish`. A test with no matrix expands to a plain `#[test] fn a_saved_note_says_so`. `#[ignore]` and `#[should_panic]` on the function are copied to every generated test.

A proc macro cannot read the value of another item, so a named matrix cannot be a `const`. `icedwright::matrix!` validates its axes like the attribute does and defines a `macro_rules!` macro of that name; `matrix = phone_and_desktop` expands to a call of it carrying the test function, which hands the combinations back to the attribute's expansion. A misspelt matrix name is an ordinary "cannot find macro" error at its span. The suite attribute works on inline modules only, because proc macro attributes on file modules are unstable.

Combination names join the axes that have more than one value, in the order size, theme, scale, locale: `phone_dark_x1_25_ar`. Custom sizes become `w1024h700`, scales `x1`, `x1_25`, `x2`, and locales are lowercased with `-` replaced by `_`. Two combinations that would produce the same name are a compile error on the second value.

The matrix is a full product unless `exclude(...)` removes entries or `pairwise` asks for an all-pairs set, which the macro builds deterministically at compile time with the greedy IPOG construction. Four sizes, two themes, three scales and three locales is 72 tests as a product and 12 pairwise, and the macro prints the count in the generated module's doc comment so `cargo doc` shows it.

### How each axis reaches the app

`Environment::apply` writes size, scale factor and theme into `HarnessConfig<P>` (`size: Option<Logical<Size>>`, `scale_factor: ScaleFactor`, `system_theme`). The scale factor is the system factor; the app's own `Program::scale_factor` (`iced_program-0.14.0/src/lib.rs:112`) still multiplies it, as winit does. iced's `Simulator::snapshot` hard-codes 2.0 (`iced_test-0.14.0/src/simulator.rs:221`), which is one reason the harness renders itself.

`Theme` maps to iced's `theme::Mode` (`iced_core-0.14.0/src/theme.rs:212`) with `From`. The harness answers `system::theme()` and `system::theme_changes()` (`iced_runtime-0.14.0/src/system.rs:58`, `:63`) from `system_theme`, and a program whose `theme()` returns `None` falls back to `Base::default(preference)`. Nothing in icedwright sets `ICED_THEME`: iced reads it once into a process-wide `OnceLock` (`theme.rs:262`), so one test would set the theme for every other test in the binary. If the program's `theme()` returns a theme whose `mode()` differs from the combination, the harness records a diagnostic that the failure output shows, since a test named `dark` that rendered light is lying.

iced has no locale. `Locale` is a fixture the app's launch function reads, and the matrix only decides its value. Right-to-left layout is the app's job; the matrix exists so the same test runs against the strings the app chooses.

### Parallelism, sharding and retries

Each generated test owns its harness, runtime, fixtures and temp directory, so libtest's thread pool runs them in parallel with no shared state. Two globals in iced are process-wide: `ICED_THEME` above, and the font system behind `iced_graphics::text::font_system()` (`iced_graphics-0.14.0/src/text.rs:116`). How fonts stay order-independent is settled in [snapshots.md](snapshots.md); the matrix adds nothing to it.

Sharding uses cargo-nextest's `--partition hash:k/n`. Each combination is a separate test, so a 72-combination test spreads over shards. Plain `cargo test` has no partitioning, and icedwright does not invent one, because skipping tests inside the binary would report them as passed.

There are no retries. `#[icedwright::test(retries = 2)]` is a compile error saying that a test which passes on a second attempt is flaky, with a link to "Running in CI". The nextest profiles set `retries = 0` ([ci-release.md](ci-release.md)).

### Edge cases

- A fixture whose setup fails reports as the test failing, with the fixture's type and error, and teardown runs for the fixtures already built.
- A teardown error after a passing body fails the test. A teardown error after a failing body is appended to the failure.
- `&mut Harness<...>`, or `config = ...`, without an `app` on the test or its suite is a compile error spanned on the parameter or the `config` key.
- A panic in the body still runs teardown, because `__private::run` catches it, tears down, and resumes the panic so `#[should_panic]` works.

## Accessibility audits

`icedwright-audit` checks a settled frame against rules mapped to WCAG 2.2 success criteria. It reads the semantic tree, the rendered frame and the focus chain, and reports findings with the node, the measurement and the criterion. Rules are an enum, so allowing a rule that does not exist does not compile, and each rule's description is data the docs and the CLI print.

### API

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[non_exhaustive]
pub enum Rule {
    UnlabelledControl, UnannotatedControl, PlaceholderOnlyLabel,
    TextContrast, ControlContrast, ContrastIndeterminate,
    KeyboardReachable, TabMovesFocus, FocusOrder, FocusVisible, FocusNotObscured,
    TargetSize, DuplicateName,
}

impl Rule {
    pub const ALL: &'static [Rule];
    pub fn info(self) -> &'static RuleInfo;          // id string, summary, WCAG criteria, level, needs
}

impl fmt::Display for Rule { /* "target-size" */ }
impl FromStr for Rule { type Err = AuditError; /* for rule ids read from files */ }

/// A rule an app defines itself; its id lives in the app's own enum.
pub trait CustomRule: Copy + Debug + 'static {
    fn info(self) -> &'static RuleInfo;
    fn check(self, input: &AuditInput<'_>) -> Vec<Finding>;
}

#[must_use]
pub struct Audit { /* rules, allows, scope, options */ }

impl Audit {
    pub fn wcag22_aa() -> Self;
    pub fn only(self, rules: &[Rule]) -> Self;
    pub fn with_rule(self, rule: impl CustomRule) -> Self;
    pub fn allow(self, rule: Rule, reason: &'static str) -> Self;
    pub fn allow_within(self, scope: &Locator, rule: Rule, reason: &'static str) -> Self;
    pub fn within(self, scope: &Locator) -> Self;
    pub fn probe_pointer(self, on: bool) -> Self; // off by default, see UnannotatedControl
    #[must_use]
    pub fn run(&self, harness: &mut Harness<impl TestProgram>) -> Result<AuditReport, AuditError>;
    pub fn assert(&self, harness: &mut Harness<impl TestProgram>) -> Result<(), AuditError>;
}

#[derive(Debug, Clone)]
pub struct Finding {
    pub rule: RuleRef,                 // a Rule or a custom rule's info
    pub node: NodePath,
    pub suggested: Locator,
    pub message: String,
    pub measured: Option<Measurement>, // ratio and colours, size in logical pixels, positions
    pub bounds: Logical<Rect>,
}

#[derive(Debug)]
#[must_use]
pub struct AuditReport { pub findings: Vec<Finding>, pub allowed: Vec<(Finding, &'static str)> }
```

`Rule` and `FromStr` are both there because rule ids also arrive at run time, from `cargo icedwright audit` arguments and from suite configuration files; those go through `FromStr` and give `AuditError::UnknownRule` with the closest id. An empty reason is `AuditError::EmptyReason`, the one check here that stays at run time. `run` returns the report for a test that wants to inspect it. `assert` returns `()` so `.assert(ui)?;` raises no unused-value warning, and fails with `AuditError::Failed(AuditReport)` when any Error-level finding is left after allows; its `Debug` prints the report as a table.

```rust
#[icedwright::test(app = launch, matrix(themes(Theme::Light, Theme::Dark), scales(ScaleFactor::ONE, ScaleFactor::TWO)))]
fn the_editor_is_accessible(ui: &mut Harness<impl TestProgram<State = notes::App, Message = notes::Message>>) -> icedwright::Result {
    ui.get_by_role(role::Button).name("New note").click()?;
    Audit::wcag22_aa()
        .allow(Rule::TargetSize, "toolbar icons are 20px; tracked in issue 41")
        .assert(ui)?;
    Ok(())
}
```

### Rules

| `Rule` | Id | WCAG 2.2 | Level | Checks |
|---|---|---|---|---|
| `UnlabelledControl` | `unlabelled-control` | 4.1.2 | Error | an interactive node with an empty accessible name, such as an icon-only button |
| `UnannotatedControl` | `unannotated-control` | 4.1.2 | Warning | with `probe_pointer`, a node with no interactive role that sets a pointer cursor on hover, which is how a plain iced button looks to the audit |
| `PlaceholderOnlyLabel` | `placeholder-only-label` | 3.3.2 | Warning | an `Editable` node whose only name comes from its placeholder |
| `TextContrast` | `text-contrast` | 1.4.3 | Error | text below 4.5:1, or 3:1 for large text (24px, or 18.66px bold) |
| `ControlContrast` | `control-contrast` | 1.4.11 | Warning | a control's boundary or fill against its surroundings below 3:1 |
| `ContrastIndeterminate` | `contrast-indeterminate` | 1.4.3 | Warning | text over a background the audit cannot resolve to one colour, such as an image or gradient |
| `KeyboardReachable` | `keyboard-reachable` | 2.1.1 | Error | an interactive node with no entry in the focus chain |
| `TabMovesFocus` | `tab-moves-focus` | 2.1.1 | Error | pressing Tab does not move focus while the chain has entries |
| `FocusOrder` | `focus-order` | 2.4.3 | Warning | the focus chain runs against reading order among siblings of one container |
| `FocusVisible` | `focus-visible` | 2.4.7 | Error | focusing a node changes no pixels in or around it |
| `FocusNotObscured` | `focus-not-obscured` | 2.4.11 | Error | the focused node is entirely covered by another layer |
| `TargetSize` | `target-size` | 2.5.8 | Error | an interactive node under 24 by 24 logical pixels that fails the spacing exception |
| `DuplicateName` | `duplicate-name` | 2.4.6 | Error | two interactive nodes with the same role and name in one scope |

"Interactive" is `Role::is_interactive()` as [semantics.md](semantics.md) defines it next to its capability table: a role with any capability (`Checkable`, `Pressable`, `Expandable`, `Editable`, `Selectable`, `SelectableItem`, `Ranged`) or one of the named click targets (`Button`, `Link`, `Tab`, `MenuItem`, `ListItem`). The audit reads that definition through `Role::capabilities()`, so the audit and the type system agree on what counts.

### How the rules work

The audit calls `harness.settle()` first, then takes one tree with `harness.tree()` and one frame per window with `harness.render(window)`. It does not retry: the UI is settled, so a second look would see the same thing. A continuously animating widget does not block it, because `settle` delivers one redraw and returns ([harness.md](harness.md)); the report names any node whose bounds changed between two `next_frame()` calls, since contrast measured mid-animation means little.

Contrast is measured from the `Frame` (RGBA at physical pixels, from `icedwright-types`), because iced's `text` operation reports content and bounds but no colour (`iced_core-0.14.0/src/widget/operation.rs:62`). For each text node the audit maps its visible bounds from `Logical` to `Physical` pixels with the frame's `ScaleFactor`, takes the most frequent colour inside the region as the background and the pixel with the largest contrast against it as the foreground, and computes the WCAG ratio `(L1 + 0.05) / (L2 + 0.05)` with relative luminance from linearised sRGB using the 0.04045 threshold in WCAG 2.2. If the most frequent colour covers less than 40% of the region, the result is `ContrastIndeterminate`. Antialiasing at scale 1.0 can stop thin glyph stems reaching their full colour, which underestimates contrast, so the docs recommend auditing in a matrix that includes `ScaleFactor::TWO` and the report states the scale each measurement came from. Large text needs a size, which the `text` operation does not report either; the audit uses the size from a probe or iced-cube annotation when present and otherwise applies the stricter 4.5:1.

Only interactive nodes are checked by the name, reachability and target rules. An unannotated iced button is a container in the tree, so those rules cannot see it. `UnannotatedControl` closes the gap when asked: with `probe_pointer(true)` the audit sends a `CursorMoved` to the centre of each roleless leaf container through `harness.send`, reads `harness.mouse_interaction(window)`, and flags `Interaction::Pointer`, which iced's button, checkbox, radio, toggler, slider and pick list return on hover (`button.rs:425`, `checkbox.rs:375`, `radio.rs:379`, `toggler.rs:380`, `slider.rs:539`, `pick_list.rs:562`). Those are real events, so it is off by default; the audit puts the cursor back afterwards, settles, and lists any messages the hovering produced.

Keyboard rules walk iced's own focus operations through `harness.operate`, without key presses. The audit counts focusables with `focusable::count()` (`iced_core-0.14.0/src/widget/operation/focusable.rs`), then applies `focus_next()` N + 1 times through a recording operation that notes the bounds of the focused widget after each step. `focus_next` moves from the last widget to none and from none to the first, so N + 1 steps return the UI to the focus it started with, which is how the audit leaves state as it found it. Operations take no `Shell`, so the walk publishes no messages. A node is reachable when a chain entry's bounds match its own (intersection over union above 0.9) or carry the same probe key.

`TabMovesFocus` is the one keyboard rule that sends input. It presses `chord!(Tab)` through the harness, settles, and checks the focused index changed. It exists because the walk can succeed while the app never wires Tab up: iced 0.14 has no built-in Tab handling, and an app needs a keyboard subscription that returns `iced::widget::operation::focus_next()` (`iced_runtime-0.14.0/src/widget/operation.rs:55`). The finding says exactly that. iced-cube's controls report themselves as focusable (`iced-cube/crates/iced-cube/src/focus.rs`), so an app built from them passes `KeyboardReachable`. An app whose buttons are plain iced buttons annotated with `semantic(...).role(role::Button)` fails it on every button, because the annotation adds a role but cannot make iced's button focusable, and the message points at iced-cube's controls and upstream change `button-focus` in [upstream.md](upstream.md).

`FocusVisible` renders before and after focusing each chain entry and counts changed pixels within the node's bounds grown by 4 logical pixels. `FocusNotObscured` reuses the covered check from `icedwright-check` ([actions.md](actions.md)) on the focused node.

`TargetSize` applies criterion 2.5.8 literally: a target under 24 by 24 passes if a 24-pixel circle centred on its bounding box intersects no other target and no other undersized target's circle. Links inside a run of text are exempt, as the criterion allows. `DuplicateName` looks for the nearest scoping ancestor (list item, row, tab panel, dialog, region, window) and flags matching role and name inside it, which is also the case where a strict locator would be ambiguous ([locators.md](locators.md)).

`FocusOrder` compares the chain with reading order only among siblings of one container, so a sidebar followed by a content pane is not reported. It is a Warning because some reversed layouts are deliberate.

### Edge cases

- A node inside a scrollable but scrolled out of view is audited for names and reachability but not for contrast or target size, and the report says how many were skipped.
- An allow that matched nothing is reported as unused, so stale allows get noticed.
- An app with a hard-coded light theme run in a dark combination is audited as it rendered, with the theme diagnostic from the harness.
- An app with no annotations at all gets an audit that finds almost nothing, and the report says how many nodes had no role, so an empty report is not mistaken for a clean one.

## Exploration

`icedwright-explore` drives an app with random action sequences chosen from what is on screen at each step, checks invariants after every step, and shrinks a failing sequence to a short one. It uses proptest 1.12 for generation, running and shrinking. The seed is fixed, derived from the test name unless the developer asks for a random one, and printed on every failure. Actions are generated from each node's role capabilities, so exploration never tries `fill` on a button or `check` on a text box.

### API

```rust
#[must_use]
pub struct Explore<P: TestProgram> { /* launch, config, invariants, action space */ }

impl<P: TestProgram> Explore<P> {
    pub fn new(launch: impl Fn() -> icedwright::Result<Harness<P>> + 'static) -> Self;
    pub fn cases(self, n: u32) -> Self;                        // default 64
    pub fn steps(self, range: RangeInclusive<usize>) -> Self;  // default 1..=30
    pub fn seed(self, seed: Seed) -> Self;
    pub fn within(self, scope: &Locator) -> Self;
    pub fn avoid(self, locator: &Locator) -> Self;             // "Sign out", "Quit"
    pub fn keys(self, chords: impl IntoIterator<Item = Chord>) -> Self;
    pub fn text(self, strategy: BoxedStrategy<String>) -> Self;
    pub fn release_held_tasks(self, yes: bool) -> Self;        // reorder task completion too
    pub fn invariant<F>(self, name: &'static str, check: F) -> Self
    where
        F: for<'a> Fn(&'a P::State, &'a SemanticTree) -> Result<(), String> + 'static;
    pub fn regressions(self, path: impl AsRef<Path>) -> Self;
    pub fn run(self) -> Result<ExploreReport, ExploreError>;
}

/// A proptest config with the seed fixed from `name`, for any property test.
#[must_use]
pub fn seeded(name: &str) -> proptest::test_runner::Config;
```

```rust
#[icedwright::test]
fn editing_never_opens_two_editors_for_one_note(seed: Seed) -> icedwright::Result {
    let _report = Explore::new(notes_harness_with_fake)
        .seed(seed)
        .avoid(&sel!("role=button[name=\"Sign out\"]"))
        .keys([chord!(Ctrl + Z), chord!(Ctrl + S), chord!(Escape)])
        .release_held_tasks(true)
        .invariant("one editor per note", |_, tree| {
            let editors = query(tree, &get_by_test_id(notes::Ids::EditorTab));
            let names = editors.iter().filter_map(|path| tree.node(path)).filter_map(|node| node.name.as_deref());
            match duplicates(names) {
                None => Ok(()),
                Some(name) => Err(format!("two editors for {name}")),
            }
        })
        .regressions("tests/regressions/editors.json")
        .run()?;
    Ok(())
}
```

`notes::Ids` is the app's own `#[derive(TestId)]` enum, used by `.test_id(Ids::EditorTab)` in its view. The built-in invariants always apply: the program does not panic in `update` or `view`, the hang detector does not fire, and the harness's diagnostics contain no clock-leak error. `.invariant` adds user checks over `harness.state()` and `harness.tree()`.

### How it works

Generated values are abstract choices, because what can be clicked depends on the state the earlier steps produced. A case is a `Vec<Choice>` where `Choice { kind: ActionKind, target: u32, arg: u64 }`, and `ActionKind` is an enum (`Click`, `Toggle`, `Fill`, `Choose`, `SetValue`, `Expand`, `Scroll`, `Press`, `Advance`, `Release`). At each step the interpreter lists candidates from the live tree in tree order, using the capability table in [semantics.md](semantics.md):

| `ActionKind` | Candidate nodes | Performed as |
|---|---|---|
| `Click` | `Role::is_interactive()` | `click()`, available on every role |
| `Toggle` | `Checkable` | `check()` or `uncheck()`, from the current state |
| `Fill` | `Editable` | `fill(text from arg)` |
| `Choose` | `Selectable` | `select_option(nth option from arg)` |
| `SetValue` | `Ranged` | `set_value(value from arg within the range)` |
| `Expand` | `Expandable` | `expand()` or `collapse()` |
| `Scroll` | scrollable nodes | `scroll` by a delta from `arg` |
| `Press` | the configured chords | `press(chord)` on the focused node |
| `Advance` | none | virtual time by one frame, 500 ms or 5 s |
| `Release` | held tasks | release one |

The interpreter performs each action through the same typed handle a test would use, narrowed with `into_role` to the role type behind the node, so exploration has no untyped action path of its own and cannot call a method the role lacks. It picks `target % candidates.len()` within the kind and skips a kind with no candidates. Every choice vector is valid against any state, so shrinking never produces a sequence that cannot run.

The harness is synchronous and the test thread is not inside any runtime, so exploration uses proptest's own runner. `run` builds a `TestRunner::new_with_rng(config, rng)` (`proptest-1.12.0/src/test_runner/runner.rs:344`) and calls `runner.run(&strategy, |choices| ...)` (`runner.rs:410`). Each case calls the launch closure for a fresh `Harness`, whose `with_config` creates its own runtime; the case drops it at the end, so no runtime is ever nested inside another. proptest's failure persistence is turned off in favour of the regressions file below. Shrinking is proptest's: shorter vectors first, then each field towards its first value, where the first `ActionKind` is `Click` and target zero is the first candidate.

The RNG is `TestRng::from_seed(RngAlgorithm::ChaCha, &seed)` (`proptest-1.12.0/src/test_runner/rng.rs:417`). The `Seed` comes from `.seed`, else from a 64-bit FNV hash of the full test path, so every run, in CI and locally, explores the same cases. `ICEDWRIGHT_SEED=0x...` replays one seed, and `ICEDWRIGHT_SEED=random` opts into a fresh seed, which is printed before the first case; both are parsed once into `Seed`, and a malformed value is `ExploreError::BadSeed` naming the variable. `seeded(name)` gives the same fixed seed to any other proptest through `Config::rng_seed = RngSeed::Fixed(..)` (`proptest-1.12.0/src/test_runner/config.rs:433`), which is how icedwright's own unit-level properties are seeded ([testing.md](testing.md)). On failure the output is:

```text
exploration broke "one editor per note" at step 3 of 3, after 41 cases
seed 0x9f3a51c2e07b4d18

  click role=button[name="New note"]
  press Ctrl+Z
  click role=treeitem[name="Untitled"]

replay with ICEDWRIGHT_SEED=0x9f3a51c2e07b4d18 cargo test editing_never_opens_two_editors_for_one_note
saved to target/icedwright/explore/editing_never_opens_two_editors_for_one_note.json
```

The saved file holds the seed, the choice vector and the concrete actions as selector strings, printed with `Locator`'s `Display` and read back with `FromStr`. Copied into the `.regressions(...)` file, it replays before any new case on every run. Replay uses the selectors first and the choices only if a selector no longer matches, so a small UI change does not silently reinterpret an old regression. The trace of the minimal failing case is written like any other test's ([tooling.md](tooling.md)).

### Model-based testing

The user gives a reference model and a driver; icedwright generates model actions, runs them against both, and checks agreement after every step. The design follows proptest-state-machine's `ReferenceStateMachine` and `StateMachineTest`, wrapped so the driver gets a `Harness` and failures carry traces. Model actions are the user's own enum, and the driver performs them through typed handles, so an action the UI cannot take on that role does not compile.

```rust
pub trait Model: Clone + Debug + 'static {
    type Action: Clone + Debug + 'static;
    fn actions(&self) -> BoxedStrategy<Self::Action>;
    fn precondition(&self, action: &Self::Action) -> bool { let _ = action; true }
    fn apply(&mut self, action: &Self::Action);
}

pub trait ModelDriver<M: Model, P: TestProgram> {
    fn perform(&self, harness: &mut Harness<P>, action: &M::Action) -> icedwright::Result;
    fn agrees(&self, harness: &mut Harness<P>, model: &M) -> icedwright::Result;
}

impl<P: TestProgram> Explore<P> {
    pub fn against<M: Model>(self, model: M, driver: impl ModelDriver<M, P> + 'static) -> ModelExplore<P, M>;
}
```

For the todo example the model is a `Vec<(String, bool)>` plus a filter, the actions are `Add(String)`, `Toggle(usize)`, `Delete(usize)` and `Filter(Filter)`, and `agrees` checks the listed item names and their checked states with retrying `expect` calls on `Handle<'_, P, role::CheckBox>`. It runs against the annotated build of `todo`, since exploration and the driver need roles. Sequences are generated from the model, so preconditions keep them meaningful (no deleting from an empty list), and shrinking removes actions whose preconditions still hold.

### Edge cases

- If an action fails its actionability check (the target was covered by a toast that appeared), the step is skipped and recorded, not counted as a failure.
- A candidate list that is empty for every kind ends the case early and is reported in the summary, since an app showing nothing actionable usually has the scope wrong or no annotations.
- A panic inside a user invariant is reported as that invariant failing, with the panic message.
- A scheduled CI job runs exploration with `ICEDWRIGHT_SEED=random` and never gates a merge; anything it finds is added to a regressions file ([testing.md](testing.md)).

## Coverage

The harness records which semantic nodes each test saw and acted on, and which `Message` variants the program received, and writes one JSON file per test that the studio and CI read. The full list of variants comes from `#[derive(Messages)]`, which the app applies in its production code.

### API

```rust
// in the app, unconditionally
#[derive(Debug, Clone, PartialEq, icedwright_probe::Messages)]
pub enum Message {
    TitleChanged(String),
    Save,
    #[messages(nested)]
    Editor(editor::Message),
}

// in icedwright-types
pub trait Messages {
    /// Every variant, nested ones as `Editor::Bold`, in declaration order.
    fn variants() -> &'static [VariantPath];
    fn variant(&self) -> VariantPath;
    /// The position of `variant()` in `variants()`, for dense coverage tables.
    fn variant_index(&self) -> usize;
}

impl<P: TestProgram> Harness<P> where P::Message: Messages {
    pub fn cover_messages(&mut self) -> &mut Self;
}
```

The derive lives in `icedwright-probe-macros` and is re-exported by the probe, so it is available to the app's production code and to integration tests in `tests/`, which link the library without `cfg(test)`. It adds a `match` from each variant to its index and a static table of names, nothing else, so it costs a release build almost nothing. For a field marked `#[messages(nested)]` it builds the table once, in a `LazyLock`, from the field type's own `Messages::variants()`, so the denominator is exact and never read from `Debug` text. `#[messages(nested)]` on a field whose type does not implement `Messages` fails to compile with an `on_unimplemented` note naming the field. The derive on a struct or a union is a spanned compile error. It emits `::icedwright_probe::` paths and accepts `#[icedwright_probe(crate = path)]` for a renamed dependency. `cover_messages` exists only where `P::Message: Messages`, so asking for message coverage from an app that has not derived it is a compile error.

### Output

Writing is on when `ICEDWRIGHT_COVERAGE` is set (CI sets it), to `target/icedwright/coverage/<package>/<test path>.json`, or under `ICEDWRIGHT_OUT_DIR` when that is set. One file per test means parallel tests never share a file. The format is versioned and has a `serde` model, `CoverageFile`, that the CLI and the studio read through `serde_json`:

```json
{
  "version": 1,
  "test": "ui::a_saved_note_says_so::phone_dark",
  "messages": { "known": ["Editor::Bold", "Save", "TitleChanged"], "seen": { "Save": 1, "TitleChanged": 8 } },
  "nodes": [
    { "path": "window \"Notes\" > toolbar > button \"Save\"", "seen": true, "acted": ["click"] }
  ]
}
```

A node is identified by its stable path ([semantics.md](semantics.md)), the same path the audit and locator suggestions use, because widget ids are not stable between frames. Keys and maps are sorted (`BTreeMap`) so two runs of the same test produce identical files. `cargo icedwright coverage merge`, from the `icedwright-cli` crate, unions the files into one report and a Markdown summary for the CI job page, listing variants no test produced and interactive nodes no test touched.

## Component tests

A component test mounts one widget or view function with props, typed on the widget's own message type, with no app around it, and gets the same locators, actions, assertions, snapshots and audits as a full harness.

```rust
#[must_use]
pub struct Mount<Props, M> { /* a Harness over MountProgram<Props, M> */ }

impl<Props: 'static, M: Clone + Debug + Send + 'static> Mount<Props, M> {
    pub fn new(props: Props, view: impl Fn(&Props) -> Element<'_, M> + 'static) -> icedwright::Result<Self>;
    pub fn with_config(self, config: HarnessConfig<MountProgram<Props, M>>) -> icedwright::Result<Self>;
    pub fn on_message(self, apply: impl Fn(&mut Props, &M) + 'static) -> Self;
    pub fn set_props(&mut self, change: impl FnOnce(&mut Props)) -> icedwright::Result; // settles after
}

impl<Props, M> Deref for Mount<Props, M> { type Target = Harness<MountProgram<Props, M>>; }
impl<Props, M> DerefMut for Mount<Props, M> { /* same target */ }
```

```rust
#[icedwright::test]
fn closing_a_tab_asks_the_parent() -> icedwright::Result {
    let tabs = iced_cube::tabs::State::new(["Garden", "Kitchen"]);
    let mut m = Mount::new(tabs, |state| iced_cube::document_tabs(state).into())?
        .on_message(|state, event: &iced_cube::tabs::Event| {
            let _ = state.update(event.clone());
        });

    m.get_by_role(role::Tab).name("Kitchen").hover()?;
    m.get_by_role(role::Button).name("Close Kitchen").click()?;
    m.expect_messages().to_contain(iced_cube::tabs::Event::Close(1))
}
```

The message type is the component's own (`iced_cube::tabs::Event` here), not a wrapper enum, so `to_contain` with any other type is a type error and `on_message` cannot be handed a closure over the parent app's messages. `MountProgram` is an ordinary program built in `icedwright`, and it implements `TestProgram` through the blanket impl: its state is the props, `update` calls the `on_message` closure (the harness's typed message log is the sink), and `view` calls the user's function inside a container sized to content within the configured window. That fits iced-cube's rule that stateful components expose a plain `State` with a pure `update`, so mounting one needs no glue.

`Mount` derefs to its `Harness` on purpose, so `m.get_by_role(..)` reads like a harness test. The API guidelines discourage `Deref` as inheritance, and the cost here is shadowing, so `Mount` has no method whose name a `Harness` method also uses. The harness under it is the normal one, so held tasks, virtual time and the run matrix work, and `#[icedwright::test(matrix(...))]` with no `app` runs a component test across themes and sizes, with `Environment` injected as a fixture for `Mount::with_config`.

## Compile-time guarantees in this part

Each is a trybuild compile-fail case with its `.stderr` in the `tests/compile_fail/` directory of the crate that owns the API ([testing.md](testing.md)), with a matching compile-pass case so the guarantee is not vacuous:

- `icedwright-macros`: a test parameter, `app` parameter or `config` parameter whose type is not a fixture, with the `on_unimplemented` message on the parameter's span; an unknown matrix axis key, an unknown or misplaced axis value, an out-of-range scale, a malformed locale, a duplicate combination name, a misspelt named matrix; `retries`; an `async fn` body; a harness or `config` with no `app`.
- `icedwright`: a fixture whose `Deps` names a non-fixture type; `Mount::expect_messages().to_contain(..)` with a message of another type, and `on_message` over another type; `cover_messages` on a program whose message does not derive `Messages`; an `Explore` or `Mount` dropped unused under `#![deny(unused_must_use)]`.
- `icedwright-audit`: `Audit::allow(Rule::TargetSise, ..)`; an exhaustive `match` on `Rule` without a wildcard; `Audit::run(..)` with its report ignored.
- `icedwright-probe-macros`: `#[derive(Messages)]` on a struct, and `#[messages(nested)]` on a field without `Messages`.

## Tests

Every proptest below uses `seeded(test name)`.

Unit tests:

- Macro expansion. `icedwright-macros` keeps expansion in a pure `expand(attr, item) -> syn::Result<TokenStream2>`; insta snapshots of the prettyplease-formatted output for a plain test, a matrix, a suite, `config`, `exclude`, `pairwise` and a named matrix. Name generation for every axis value, and each axis-validation error message and span, asserted on the `syn::Error` itself.
- Pairwise generation: every pair of axis values appears in at least one combination, and the output for a given input is identical across runs.
- The fixture context: dependency order from `Deps`, cycle detection, `started` after launch in setup order, reverse-order teardown, teardown seeing `TestOutcome::Failed`, teardown after a panic, `TempDir` kept on failure. `RuntimeRef::block_on` in `started` sees the harness's virtual `now()`.
- `Environment::apply` writes exactly size, scale factor and system theme; a `config` function's task rules are present before the first boot task is polled (a boot `ListNotes` task is held, not run).
- `Locale::parse` in `const` context for valid values, and its error value in non-const use.
- Every audit rule against a hand-built tree, and the frame rules against checked-in PNGs with known colours: `#767676` on white is 4.54:1 and passes, `#777777` on white is 4.48:1 and fails, large text at 3.1:1 passes, a gradient is indeterminate. Target size on both sides of the spacing exception. Allow, allow within a scope, empty reason, unused allow. `Rule::ALL` round trips through `Display` and `FromStr`, and an unknown id gives `UnknownRule` with the closest id.
- The focus walk against a recorded sequence of `focusable` calls: N + 1 steps restore the starting focus for every start position, including none.
- Exploration: candidate lists from a fixed tree contain only actions the capability table allows (no `Fill` on a button node, no `Toggle` on a text box, no `SetValue` on a checkbox), modulo behaviour on an empty kind, shrinking against a pure state machine with a bug after A then B (the minimal sequence is exactly A, B), the same test name always giving the same seed and choice vectors, `ICEDWRIGHT_SEED` overriding it, selector-first replay of a regressions file.
- Coverage: the derive's `variants()` and `variant()` for unit, tuple, struct and nested variants; sorted, byte-stable JSON through `CoverageFile`.
- `Mount`: messages reach the typed log, `on_message` changes props, `set_props` settles and the next tree shows the change.

End-to-end tests, against the apps in [testing.md](testing.md), each tagged with the milestone in testing.md's tag table:

- [Tasks, fakes and iced-cube] `notes`: `a_saved_note_says_so` without the matrix, with `config = hold_saves`.
- [Visual snapshots and the matrix] `notes`: the matrix test above over `Size::Phone` and `Size::Desktop`, both themes, and scales `ONE`, `X1_25` and `TWO`, with `config = hold_saves`; the `matrix-names` CI check runs `cargo nextest list` on it and compares the generated names with a checked-in list.
- [Audits and exploration] `widget-zoo`: the audit with `probe_pointer(true)` reports `UnannotatedControl` for every plain button, checkbox, radio, toggler, slider and pick list.
- [Audits and exploration] `faults`: the audit reports each planted fault with the right rule and measurement; exploration finds the planted panic and shrinks it to three steps.
- [Audits and exploration] `cube`: `KeyboardReachable` passes for iced-cube controls; `FocusVisible` sees the ring; `FocusNotObscured` fires when a popover covers a focused field; `Mount` tests for tabs, tree and select, typed on each component's event type.
- [Audits and exploration] `todo`, annotated build: model-based exploration with the todo model passes for 64 cases; `KeyboardReachable` fails on the annotated plain buttons and passes once allowed with its reason; coverage lists every `Message` variant as produced.

## Docs

Pages from the navigation in [docs-site.md](docs-site.md):

- Reference "Test macro": the attributes, fixtures and `Deps`, `config` for task rules and fakes before boot, async work in `started`, the matrix axes and their values, naming rules.
- "Sizes, scale factors and themes": the run matrix section.
- "Running in CI": sharding with nextest, why icedwright never retries, how to find the race behind a flaky test, and the coverage summary.
- "Accessibility audits": the rules, keyboard access in iced 0.14 (the focus model, wiring Tab to `focus_next`, iced-cube's focusable controls, what annotations cannot fix), allows with reasons. Its rule table is written by a `cargo xtask gen-docs` generator from `Rule::ALL` and `RuleInfo`, between markers, with the docs check failing when the committed table is stale.
- "Exploring and coverage": exploration, how actions follow role capabilities, model-based testing, seeds and replaying one, `#[derive(Messages)]`, the coverage file and `cargo icedwright coverage merge`.
- "Component tests": `Mount`, typed on the component's message, with iced-cube components as the examples.
- "What the compiler checks" and reference "Compile errors": this part's cases, included from their crates' `tests/compile_fail/`.
- Reference "Environment variables": `ICEDWRIGHT_SEED` and `ICEDWRIGHT_COVERAGE`, added to the table [harness.md](harness.md) owns.

## Interfaces

What this part assumes from the others:

- [harness.md](harness.md): `TestProgram`; `icedwright::Error` with `From` for each crate's error and `Error::other`, `icedwright::Result<T = ()>`; `Harness<P: TestProgram>` with a typed message log; `Harness::with_config(program, HarnessConfig<P>)` with `size`, `scale_factor`, `system_theme`, `tasks(..)`, `clipboard`, `platform` and `external_sources`; `settle`, `next_frame`, `advance(VirtualDuration)`, `send`, `operate`, `render(window) -> Frame`, `tree`, `state`, `mouse_interaction(window)`, `diagnostics`, `finish`; `block_on`. New here: `Harness::runtime(&mut self) -> RuntimeRef<'_>`, a non-generic wrapper over `block_on`, and a bare `RuntimeRef` for tests with no app.
- `icedwright-types`: `Role` with `capabilities()` and `is_interactive()`, the role types, `RoleKind`, `RoleType`, the sealed capability traits from semantics.md's table, `Logical`, `Physical`, `ScaleFactor` with the constants named above, `Frame`, the chord grammar, and the `Messages` trait.
- [semantics.md](semantics.md): the capability table and the definition of interactive; `SemanticTree` with `node(&NodePath) -> Option<&Node>`, nodes whose `name` is an `Option<String>` field; `#[derive(TestId)]`; stable `NodePath` with `Display`.
- [actions.md](actions.md): `Handle<'h, P, R: RoleKind = AnyRole>` with `into_role::<R: RoleType>()` on `AnyRole`, the gated methods `check`, `uncheck`, `fill`, `select_option`, `set_value`, `expand`, `collapse`, and `chord!`; `icedwright-check`'s pure covered-node check and actionability failures as values.
- [effects.md](effects.md): `task_name!` in the probe; `TaskRules<P>` with typed `hold`, `route`, `fail` and `deny_unrouted(pattern)`; `ui.tasks()` with `release`, `resolve` and `fail`; held tasks listable by name; `fake::Calls<Req, Resp>` implementing `Fixture`.
- [locators.md](locators.md): `Locator` with `Display` and `FromStr`, `sel!`, the `get_by_*` free functions taking typed test ids, `query(&SemanticTree, &Locator) -> Vec<NodePath>`, and `suggest`.
- [assertions.md](assertions.md): `expect(Handle<'h, P, R>)` in `icedwright`, `Harness::expect_messages()` with `to_contain(M)` and `to_match(message!(..))`.
- [snapshots.md](snapshots.md): how fonts stay independent of test order.
- [tooling.md](tooling.md): traces under `target/icedwright/traces/`; the studio reading `CoverageFile` version 1.
- `icedwright-cli`: `cargo icedwright coverage merge` and `cargo icedwright audit rules`.
- [ci-release.md](ci-release.md): nextest profiles with `retries = 0`, `ICEDWRIGHT_COVERAGE=1` in the test job, the `matrix-names` check and the `compile-fail` job.
- [docs-site.md](docs-site.md): `cargo xtask gen-docs` and its freshness check.

What this part provides: `Fixture`, `FixtureSet`, `FixtureError`, `RuntimeRef`, `Environment`, `matrix::{Theme, Size, Locale}`, `TestOutcome`, `Seed`, `TempDir`, `Audit`, `Rule`, `RuleInfo`, `CustomRule`, `AuditError`, `AuditReport`, `Finding`, `Explore`, `ExploreError`, `seeded`, `Model`, `ModelDriver`, `CoverageFile`, `Mount`, `MountProgram`.

## Open questions

- Should `KeyboardReachable` default to Error when every plain iced 0.14 button fails it, annotated or not? Recommend Error, with the message pointing at iced-cube's controls and the upstream change, because a Warning nobody reads leaves keyboard users locked out. Apps on plain iced allow it once at suite level with that reason.
- Should `probe_pointer` be on by default? Recommend off: it sends real cursor events, and an audit that changes what the app shows is worse than one that misses unannotated buttons and says how many nodes it could not classify.
- Should fixture dependency cycles be a compile error? Recommend not attempting it: detecting them needs the trait solver to recurse through `Deps`, which fails with an overflow message nobody can read. The run-time `Cycle` error is deterministic and names both types on the first run.
- nextest can retry outside icedwright's control. Recommend `__private::run` failing a second attempt outright if nextest exposes the attempt number in the environment, to be confirmed against nextest's documented variables before implementation.
- Should pixel contrast be replaced by colours the renderer reports? Recommend keeping pixels, because they are what a person sees, and adding declared colours to annotations later only if false failures at scale 1.0 prove common in the examples.

## As built: accessibility audits

`icedwright-audit` holds every rule as a pure function, and depends on `icedwright` for the harness integration (`icedwright` does not depend on it, so there is no cycle). Where the code departs from the audit sections above:

- The audit evaluates recorded input: `Audit::evaluate(&AuditInput) -> Result<AuditReport, AuditError>` and `Audit::check(&AuditInput) -> Result<(), AuditError>`. `AuditInput` holds the tree and, optionally, a frame per window, layer cursor readings, a `FocusWalk`, a `TabPress`, `FocusFrames` and `PointerReading`s. `Audit::needs()` says what the active rules read, so the harness records only that. A rule whose input is missing is skipped and listed in the report rather than failing.
- `Audit::run(&mut Harness<impl TestProgram>)` and `assert` are `record(driver, &needs)` followed by `Recording::evaluate`. `record` is a pure function over an `AuditDriver` trait (settle, tree, windows, render with the caret hidden, focusable count, focused bounds, `focus_next`, a Tab press, pointer position, hover, put the pointer back), implemented for `Harness` and tested against a fake. Order: settle, one tree, a frame per window, then on the focused window the walk of `count + 1` `focus_next` operations with a render before and after each step when `FocusVisible` runs, then one Tab press sent as real key events, followed by `focus_next` until focus is back where the press found it, then the pointer probe, which records each window's pointer first and puts it back (or sends `CursorLeft`) at the end. The probe is real input, so the messages it causes reach the app: the driver's `message_count` and `messages_since` read the message log around each move, and `AuditReport::hover_messages` lists each message's `Debug` text with the node being hovered, or `None` for the move that put the pointer back. The report's text prints them after the table. When `FocusNotObscured` runs (`Needs::LayerReadings`), the last step hovers the centre of the focused node's visible part, in the focused window first, through `AuditDriver::layer_readings`, which the harness answers with `send_probed`'s `LayerCursors`, and then puts the pointer back; an overlay over the node shows as the base layer seeing `Unavailable`, so an open menu or popover is reported.
- `AuditError::Harness(Box<icedwright::Error>)` carries a failed harness step; `From<AuditError> for icedwright::Error` unwraps it and wraps anything else with `Error::other`, so `.assert(ui)?` works in a test returning `icedwright::Result`.
- "Interactive" is `Role::is_interactive()`, which now counts click targets and the capabilities a person acts through (checking, pressing, expanding, editing, selecting, setting a value), not `Leveled` or `HasValue`, so headings and progress bars are not interactive. The YAML writer's `[ref=..]` follows it.
- The `faults` example's 16 by 16 "Info" button sits 8px from its neighbours, which passes 2.5.8's spacing exception, so its small-target fault is not found; the end-to-end test plants two 16px buttons 2px apart instead.
- `Finding` carries its `level`, and `suggested` is an `Option<Locator>`: an unnamed generic shares its ancestor's path, so it gets no suggestion. `HoverTarget` and `PointerReading` name nodes by `NodeId` in the audited tree for the same reason.
- `AuditReport` also has `unused_allows`, `skipped`, `offscreen` and `roleless`, and its `Display` is the table. `AuditError` gains `ScopeNotFound`, for a `within` scope that matches nothing; its `Debug` prints the same text as `Display`.
- Large text is text whose size, from the node or its nearest ancestor, is at least 24px. The tree reports no font weight, so the 18.66px bold case is never applied and that text is held to 4.5:1.
- `ControlContrast` compares the most frequent colour of the control's fill, and of its 1px boundary band, with the most frequent colour in a 3px ring outside it, and takes the better. Roles whose look is their text (links, list, tree and menu items, rows, cells, options) are left to `TextContrast`. Disabled controls and text inside them are exempt, as 1.4.3 and 1.4.11 allow.
- `FocusNotObscured` checks focused nodes in the audited tree at the centre and four inset corners of their visible part, and only an exact cover counts; a possible cover by an inferred sibling does not.
- `FocusOrder` treats two nodes as one row when their vertical overlap is at least half the smaller height.
- Findings outside a `within` scope are dropped, except window-wide findings such as `TabMovesFocus`.
- Compile-fail cases: an unknown rule, an allow with no reason, an exhaustive `match` on `Rule`, and a report dropped under `deny(unused_must_use)`, with a pass case.

## As built: the test runner

The macros are in `icedwright-macros` (`src/testing/`), the run-time half in `icedwright::testing`, re-exported at the crate root (`icedwright::{test, suite, matrix, Fixture, Environment, Mount, ..}`, `icedwright::matrix::{Size, Theme, Locale}`). Where the code departs from the sections above:

- An attribute cannot be handed a `$crate`, so the expansion names `::icedwright` and takes `crate = path` for a renamed dependency, as the probe derives do. `icedwright::matrix!` takes the same as an optional `crate = path;` prefix.
- A test parameter is `&T` or `T` for a fixture `T`; by value it is cloned, so `T: Clone` is checked at the parameter. `&mut T` is refused with a spanned error, since fixtures are shared between the program and the test. An `app` function's parameters are `&T` only, and because a returned `impl Trait` captures every reference parameter in edition 2024, its return type says `+ use<>`; the `Launch` trait's `on_unimplemented` note says so. `app` is checked in a `const` outside the generated tests, so a bad one fails every build.
- `config` takes only the `HarnessConfig<P>`, called directly with `P` inferred. A generic function item has no type to dispatch on by arity, so it is not fixture-injected.
- `Environment` is `#[non_exhaustive]`, built with `Environment::new(test)` and `with_*`, and `size` is an `Option<Size>`: a test without a size keeps the program's own window size. It also carries the test's path and package, which `TempDir` and `Seed` need, so `TempDir::for_test` takes them as arguments.
- The body is emitted twice, under `cfg(test)` and under `cfg(not(test))` with `allow(dead_code)`, so lints that allow `unwrap`, `expect` and `panic!` in tests treat it as test code and a non-test build still type-checks it. On an error in the attribute the function is emitted unchanged after the error, so that error is the only one.
- Axis values are re-emitted as written, in a `const` outside the tests and in each combination's `EnvConst`, so they resolve through the user's imports and are type-checked again; `ScaleFactor::new(..)` and `Locale::parse(..)` are unwrapped in `const` context. A named matrix's values go through `$crate` paths instead, since its imports may not be in scope where the test is, and `matrix!` checks them as written where it is defined. A `pub` named matrix is `pub(crate) use`d, so other modules reach it by path.
- `Environment::apply` also calls `HarnessConfig::variant(env.variant())`, so a visual snapshot in a combination is named like `board@dark-phone-2x`. The variant holds the axes in the test's name (theme, size, scale; locale is not a snapshot axis), which the macro passes as `Environment::varies`; `with_theme`, `with_size` and `with_scale_factor` mark their axis varied.
- When every listed axis has one value, the single combination is named after all of them (`tablet_dark`). The generated module's doc comment gives the count and the product.
- `pairwise` is a greedy all-pairs construction over the allowed product: each round takes the allowed combination covering the most uncovered pairs, the first in product order on a tie. It honours `exclude`, which IPOG's column-by-column growth does not, and gives a set in the low teens for the four-axis example; the unit test asserts full pair coverage and stability rather than exactly 12.
- Duplicate fixtures are compared by the type's tokens, so `&TempDir` and `TempDir` clash; two spellings of one type through different paths do not.
- `seeded(name)` stays in `icedwright-explore`, as the exploration API says. `Seed` is here: `Seed::for_test(path)` is the FNV-1a hash, `Seed::from_env_or(path)` reads `ICEDWRIGHT_SEED` (`0x..` or `random`, printed), `to_bytes()` spreads it to 32 bytes for proptest's ChaCha, and a malformed variable is `FixtureError::BadSeed`.
- `FixtureError` is `Cycle`, `Failed { fixture, stage, source }` (the context wraps a fixture's own error with its type and `Stage`), `NotBuilt`, `BadSeed`, `Io`, `Harness` and `Other`, with `From` both ways with `icedwright::Error`. `TestOutcome::passed()` is there for teardowns.
- When a failing test's combination asked for one system theme and the window rendered the other, the failure gets a note rather than a harness diagnostic, which the harness's `DiagnosticKind` has no variant for.
- Coverage has no `cover_messages`. A `#[icedwright::test]` with an `app` writes its file when `ICEDWRIGHT_COVERAGE` is `1`, `true` or `on`; the message section is present when the message derives `Messages`, chosen at the generated call site by autoref specialisation, and absent otherwise. Nodes are those of the final tree, with `acted` empty until the actions record what they touched. Files go to `coverage/<package>/<one directory per module>/<name>.json`, as traces do, since `::` cannot name a file on Windows. Hand-written tests use `CoverageFile::of(test, &mut harness)` and `write_to`; `from_json` refuses another version.
- `Mount::new(props, view)` needs `Props: Clone`, because `with_config` boots again from the props; `Mount::from_fn(make, view)` serves props that cannot be cloned. The view is drawn directly, not inside a container sized to content. Its theme and renderer are `iced::Theme` and `iced::Renderer`, through an `iced_renderer` dependency with `tiny-skia` and `x11`, since `softbuffer` does not build without a backend. `set_props` changes the state, marks it changed and settles. `into_harness()` hands over the harness for `finish`.
- Not built yet: failing a second nextest attempt, and the trybuild case for `Mount::expect_messages().to_contain(..)` with another type, which belongs with the expectation API. The `fake::Calls` fixture is a recorder named after its type, with no answer until the test gives one.
- The compile-time guarantees need the run-time half to type-check, so their trybuild cases are in `icedwright`'s `tests/compile_fail/` (`test_*`, `fixture_deps_not_fixture`, `mount_*`, `pass_test_macro`), and `icedwright-macros` tests its expansion on token streams, asserting on the generated items and each `syn::Error`, without insta snapshots.

## As built: exploration

`icedwright-explore` runs every case on proptest's own runner with a fresh `Harness`, over a `Driver` trait that unit tests implement with a pure state machine. Where the code departs from the exploration sections above:

- `seeded(name)` lives here; the `testing` module has only `Seed`, which this crate re-exports and uses. `seeded` honours `ICEDWRIGHT_SEED` as exploration does, prints a random seed it draws, and prints and ignores a malformed value, since a config cannot carry an error; `Explore::run` refuses one with `ExploreError::BadSeed`. Failure persistence is off.
- The test path comes from the test thread's name, which libtest and nextest set; `Explore::name` gives it explicitly, and a thread with no name is `ExploreError::NoTestName`.
- A kind with no candidates does not skip: the step takes the kind at `kind % n` among the kinds that have candidates, so most steps act on something. A case ends early, and counts in `ExploreReport::ended_early`, only when nothing but time can move.
- Candidates are enabled, visible, not hidden and not inert, inside `within` and outside every `avoid` match and its descendants. `Toggle` and `Expand` need a known state; a checked radio is not a `Toggle` candidate; `Fill` skips read-only nodes; `Choose` counts the options a node owns, else picks option 0. Each target is a role, an exact name and `nth` when the name is shared, and `Target` keeps the role that picks the typed handle. The capability lists are written once and expand to the candidate filter and an `into_role` dispatcher, checked against `Role::capabilities()` by a unit test.
- Targets and arguments are drawn below 2^16 and shrink by trying 0, 1, 2 and so on, up to 64 values, instead of by binary search: they are read modulo the candidate count, so binary search skips the value that still fails. Shrinking stops after 2048 cases.
- Each case also draws one to three texts from the `text` strategy, and a fill's `arg` picks one.
- `release_held_tasks(true)` releases unnamed tasks held with `hold_unnamed`. The harness releases a named task only through its typed name, so `release::<N>()` adds `N` to what `Release` may release.
- The built-in invariants are a panic in `update`, `view`, a task or the launch closure; the hang detector (`Hung`, `NeverIdle`); and a timer on real time (`RealTimer`, `NonTokioTimeBackend`). `ForeignWake` stays a warning. Any other harness error breaks "every step runs". Action, check, locator and role mismatch errors skip the step, and the report lists the first sixteen skips with why.
- `invariant` takes `Fn(&P::State, &SemanticTree)` with independent lifetimes, which accepts every closure the single-lifetime form would.
- A saved failure is a `RegressionFile` (version 1) holding one `SavedCase`, so it can be copied as it is. A missing regressions file has no cases. Replay is selector-first for a whole case: if any selector matches nothing at its step, the case runs again from its choices.
- `ModelExplore::run` generates sequences with its own strategy: each action is drawn from the model's state after the ones before, and shrinking deletes actions in passes until none can go, then shrinks each one, replaying preconditions so an action that no longer applies is dropped. A driver error is "the driver performs every action" and an `agrees` error is "the app agrees with the model". Model failures are reported but not saved, since the actions are the user's own types. The `release_held_tasks`, `keys`, `within` and `avoid` settings do not apply to model runs.
- Of the cases proptest runs, only the first keeps its harness's trace; every other case and every shrinking attempt calls `Harness::stop_tracing()` right after launch, so under `ICEDWRIGHT_TRACE=always` an exploration renders trace frames for one case rather than hundreds. A failing exploration runs the shrunk case once more with its trace kept, and that trace replaces the first case's at the test's path; a passing one leaves the first case's. Either way each exploration test writes exactly one trace, the same on every run for a fixed seed, so `cargo xtask determinism` still counts one per test and compares a real run. Saved regressions replay with their traces kept. Tracing never changes what the app does, so dropping it cannot change a case's outcome. The launch closure builds its own `HarnessConfig`, which is why this is a harness method rather than a config field.
- Compile-fail cases: an `Explore` dropped unused, a driver for another model, and an invariant over another state type, with a pass case that runs both kinds of exploration.
