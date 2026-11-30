# Harness

`Harness<P>` runs a whole iced 0.14 program headlessly on the test thread: `boot`, `update`, `view`, subscriptions, every task the program returns, and the runtime actions those tasks ask for, all on a current-thread tokio runtime whose clock is paused and starts one virtual day ahead of the real one. It drives `iced_runtime::UserInterface` directly, the way `iced_winit` 0.14.1 does in `src/lib.rs` from line 640 to 1260, and never constructs `P::Executor`. Virtual time moves only when nothing is runnable, so a test that waits five virtual seconds for a toast to leave takes a few milliseconds of real time and gives the same result on every run.

But iced itself has holes in that guarantee. Several iced 0.14 widgets read `Instant::now()` instead of the instant carried by `RedrawRequested`: click counting (`iced_core-0.14.0/src/mouse/click.rs:48`), tooltip delays (`iced_widget-0.14.2/src/tooltip.rs:223`), the caret blink in `text_input` and `text_editor` (`text_input.rs:726` and `:891` onwards, `text_editor.rs:547`), the scroll transaction in `scrollable` (`scrollable.rs:1578`) and `combo_box` (`combo_box.rs:463`). App code that calls `Instant::now()` directly is out of reach too. No test outcome may depend on real time, so each of these is either neutralised deterministically or refused with a fixed error, as set out below; [upstream.md](upstream.md) has the iced change, `clock`, that removes the iced half.

## Public API

### `TestProgram`

Every harness API is bounded by one trait, so the bounds the harness needs are written once and are visible through `impl Trait`:

```rust
pub trait TestProgram:
    iced_program::Program<
        Renderer: iced::advanced::renderer::Headless,
        Message: Clone + std::fmt::Debug + Send + 'static,
        State: 'static,
    > + 'static
{
}

impl<P> TestProgram for P
where
    P: iced_program::Program + 'static,
    P::Renderer: iced::advanced::renderer::Headless,
    P::Message: Clone + std::fmt::Debug + Send + 'static,
    P::State: 'static,
{
}
```

The bounds sit in the supertrait as associated type bounds, so they are implied wherever `P: TestProgram` is written. A test helper returns `Harness<impl TestProgram<State = Notes, Message = Message>>` and every method on the harness resolves; with `impl iced::Program<..>` it would not, because an opaque `Program` hides `Renderer: Headless` (`iced_program-0.14.0/src/lib.rs:27` declares only `Renderer: Renderer`). For the same reason an app's `program()` function names its renderer: `iced::Application<impl iced::Program<State = Notes, Message = Message, Theme = iced::Theme, Renderer = iced::Renderer>>`. The concrete renderers implement `Headless` (`iced_renderer-0.14.0/src/fallback.rs:680`, `iced_tiny_skia-0.14.1/src/lib.rs:434`).

### The harness

```rust
use icedwright::time::{VirtualDuration, VirtualInstant};   // from icedwright-types
use icedwright::units::{Logical, Physical, ScaleFactor, Size, Point};
use iced::{theme, window};
use std::sync::Arc;
use std::time::SystemTime;

#[must_use]
pub struct Harness<P: TestProgram> { /* program, state, windows, runtime, clock, effects */ }

impl<P: TestProgram> Harness<P> {
    pub fn new(program: P) -> Result<Self>;
    pub fn with_config(program: P, config: HarnessConfig<P>) -> Result<Self>;
    #[must_use]
    pub fn builder(program: P) -> HarnessBuilder<P>;

    // Running
    pub fn settle(&mut self) -> Result;
    pub fn dispatch(&mut self, message: P::Message) -> Result;
    pub fn send(&mut self, events: &[iced::Event]) -> Result<Vec<iced::event::Status>>;
    pub fn send_to(&mut self, window: window::Id, events: &[iced::Event])
        -> Result<Vec<iced::event::Status>>;
    pub fn send_to_widgets(&mut self, window: window::Id, events: &[iced::Event]) -> Result;
    pub fn operate<T: Send + 'static>(
        &mut self,
        window: window::Id,
        operation: impl iced::advanced::widget::Operation<T> + Send + 'static,
    ) -> Result<Option<T>>;
    pub fn block_on<T>(&mut self, future: impl Future<Output = T>) -> Result<T>;

    // Time
    pub fn now(&self) -> VirtualInstant;
    pub fn wall_clock(&self) -> SystemTime;
    pub fn advance(&mut self, by: impl Into<VirtualDuration>) -> Result;
    pub fn advance_to(&mut self, at: VirtualInstant) -> Result;
    pub fn advance_until(
        &mut self,
        deadline: VirtualInstant,
        condition: impl FnMut(&mut Self) -> bool,
    ) -> Result<Waited<VirtualInstant>>;   // icedwright_check::Waited
    pub fn wait_for_external(&mut self) -> Result<ExternalWait>;
    pub fn classify(&self, instant: iced::time::Instant) -> Clock;
    pub fn to_iced(&self, instant: VirtualInstant) -> iced::time::Instant;
    pub fn next_frame(&mut self) -> Result;
    pub fn next_wake_up(&self) -> Option<WakeUp>;
    pub fn frame_interval(&self) -> VirtualDuration;
    pub fn default_timeout(&self) -> VirtualDuration;

    // Windows
    pub fn windows(&self) -> Vec<window::Id>;
    pub fn focused(&self) -> Option<window::Id>;
    pub fn window(&mut self, id: window::Id) -> Result<WindowRef<'_, P>>;
    pub fn main_window(&mut self) -> Result<WindowRef<'_, P>>;
    pub fn wait_for_window(&mut self, matches: impl FnMut(&WindowInfo) -> bool) -> Result<window::Id>;
    pub fn set_system_theme(&mut self, mode: theme::Mode) -> Result;

    // Locators bound to this harness
    pub fn locate<R: RoleKind>(&mut self, locator: impl IntoLocator<R>) -> Handle<'_, P, R>;
    pub fn get_by_role<R: RoleType>(&mut self, role: R) -> Handle<'_, P, R>;
    pub fn get_by_text(&mut self, text: impl Into<TextMatch>) -> Handle<'_, P, AnyRole>;
    // and the other get_by_* constructors from locators.md

    // What other parts read
    pub fn tree(&mut self) -> Result<Arc<SemanticTree>>;
    pub fn tree_of(&mut self, window: window::Id) -> Result<Arc<SemanticTree>>;
    pub fn render(&mut self, window: window::Id) -> Result<Frame>;
    pub fn render_with(&mut self, window: window::Id, options: &RenderOptions) -> Result<Frame>;
    pub fn variant(&self) -> &Variant;
    pub fn mouse_interaction(&self, window: window::Id) -> iced::mouse::Interaction;
    pub fn input_method(&self, window: window::Id) -> &iced::advanced::input_method::InputMethod;
    pub fn real_clock_deadline(&self, window: window::Id) -> Option<RealDeadline>;
    pub fn generation(&self) -> u64;
    pub fn state(&self) -> &P::State;
    pub fn messages(&self) -> &[MessageRecord<P::Message>];
    pub fn coverage(&self) -> MessageCoverage<P::Message>
    where
        P::Message: Messages;
    pub fn diagnostics(&self) -> &[Diagnostic];
    pub fn has_exited(&self) -> bool;
    pub fn finish(self) -> Result;
}

#[derive(Debug, Clone)]
pub struct MessageRecord<M> {
    pub message: M,
    pub debug: String,
    pub at: VirtualInstant,
    pub origin: MessageOrigin,
    pub frame: u64,
}

/// Where a message in `messages()` came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum MessageOrigin {
    Boot,
    Input(window::Id),
    Task(UntypedTaskId),
    Subscription,
    Test,
}

// Waited is icedwright_check's type, defined once in assertions.md:
// pub struct Waited<I> { pub at: I, pub idle_since: Option<I>, pub external: Vec<String> }
// The harness returns it with I = VirtualInstant; whether the condition held is the retry loop's business.

#[derive(Debug)]
#[must_use]
pub enum ExternalWait {
    Delivered(UntypedTaskId),
    Ended(UntypedTaskId),
    NoneLive,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Clock {
    Virtual(VirtualInstant),
    Real,
}

#[must_use]
pub struct WindowRef<'h, P: TestProgram> { /* &'h mut Harness<P>, window::Id */ }

impl<P: TestProgram> WindowRef<'_, P> {
    pub fn id(&self) -> window::Id;
    pub fn info(&self) -> &WindowInfo;
    pub fn resize(self, size: impl Into<Logical<Size>>) -> Result;
    pub fn force_size(self, size: impl Into<Logical<Size>>) -> Result;
    pub fn set_scale_factor(self, factor: ScaleFactor) -> Result;
    pub fn move_to(self, position: Logical<Point>) -> Result;
    pub fn focus(self) -> Result;
    pub fn request_close(self) -> Result;
    // get_by_* constructors scoped to this window, returning Handle
}

#[derive(Debug, Clone)]
pub struct WindowInfo {
    pub id: window::Id,
    pub title: String,
    pub logical_size: Logical<Size>,
    pub physical_size: Physical<Size<u32>>,
    pub scale_factor: ScaleFactor,  // system factor times Program::scale_factor
    pub position: Option<Logical<Point>>,
    pub mode: window::Mode,
    pub maximized: bool,
    pub minimized: bool,
    pub focused: bool,
    pub theme_mode: theme::Mode,
    pub settings: window::Settings, // min and max size, resizable, decorations, level
    pub attention: Option<window::UserAttention>,
}
```

`Handle<'h, P, R: RoleKind = AnyRole>` is a [locators.md](locators.md) `Locator<R>` bound to `&'h mut Harness<P>`, where `R` is a role type from [semantics.md](semantics.md)'s capability table, or `AnyRole` for `get_by_text` and `get_by_test_id`; `into_role::<R: RoleType>()` exists only on `AnyRole`. `locate` takes anything that converts into a locator, so `h.locate(&save)`, `h.locate(get_by_text("x"))` and `h.locate("Delete")` all compile. The scoping methods (`get_by_*`, `filter`, `nth`, `first`, `last`) take `self` and return a `Handle`; actions ([actions.md](actions.md)) take `&mut self` and are gated by method-level `where R: Capability` clauses, so one handle can be clicked twice and a button cannot be `fill`ed; `expect(handle)` takes it by value ([assertions.md](assertions.md)).

`tree()` returns an `Arc` because the harness keeps one tree per generation; a test can hold it and keep calling the harness.

### Time and units

The time and unit types live in `icedwright-types`, which every crate shares and which depends on nothing but an optional `serde` feature; this file owns their definitions, and `icedwright` re-exports them as `icedwright::time` and `icedwright::units`.

```rust
// icedwright-types::time
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct VirtualInstant(/* private: offset since boot as std::time::Duration */);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct VirtualDuration(/* private: std::time::Duration */);

impl VirtualDuration {
    pub const ZERO: Self;
    pub const fn from_millis(ms: u64) -> Self;
    pub const fn from_secs(s: u64) -> Self;
    pub const fn as_std(self) -> std::time::Duration;
}

impl From<std::time::Duration> for VirtualDuration { /* .. */ }

impl VirtualInstant {
    pub fn since_boot(self) -> VirtualDuration;
    pub fn duration_since(self, earlier: VirtualInstant) -> VirtualDuration;
}

impl std::fmt::Debug for VirtualInstant { /* prints "@+1.250s" */ }

// VirtualInstant + VirtualDuration = VirtualInstant, VirtualInstant - VirtualInstant = VirtualDuration.
// There is no From<std::time::Instant>, no VirtualInstant::now(), and no documented constructor.
// The harness lives in another crate, so it builds instants through the #[doc(hidden)]
// VirtualInstant::__from_offset(VirtualDuration); deserialising a trace also makes them.
```

```rust
// icedwright-types::units, with the shared geometry types Size, Point and Rectangle
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Logical<T>(pub T);

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Physical<T>(/* private: T */);

impl<T> Physical<T> {
    /// For values that really are physical pixels, such as a frame read from disk.
    pub fn new(value: T) -> Self;
    pub fn get(self) -> T;
}

#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
pub struct ScaleFactor(/* private: f32, finite and > 0 */);

impl ScaleFactor {
    pub const ONE: Self;
    pub const X1_25: Self;
    pub const X1_5: Self;
    pub const TWO: Self;
    pub const THREE: Self;
    /// 0.5 to 4.0 and finite; `const` so beyond.md's matrix rejects a bad value at compile time.
    pub const fn new(factor: f32) -> Result<Self, InvalidScaleFactor>;
    pub const fn get(self) -> f32;
}

// Logical<Size> * ScaleFactor = Physical<Size>; Physical<Size> / ScaleFactor = Logical<Size>.
// From<(f32, f32)> for Logical<Size>, so `.size((1280.0, 820.0))` still reads well.
```

`VirtualInstant` is the type where a mix-up would hide a bug, so it is distinct: only the harness makes one (`now()`, `Waited::at`, `MessageRecord::at`), and it stores the offset since boot, so its `Debug` output (`@+1.250s`) is the same on every run and safe inside snapshots of failure reports. `VirtualDuration` exists so APIs say which clock they mean, but it converts from `std::time::Duration`, because a duration has no clock domain and an app's own `const TOAST_TIMEOUT: Duration` should pass straight to `advance`. App code still works in `iced::time::Instant`, which is `std::time::Instant` on native; `classify(instant)` tells a test whether an instant from app state is in the virtual domain and returns it typed, and `to_iced(instant)` goes the other way. `Physical` values come from multiplying a `Logical` by a `ScaleFactor`, or from `Physical::new` where a value really is physical; a zero, negative, NaN or out-of-range scale factor is an error value at construction, never a division later. Conversions between these and `iced_core` types (`Size`, `Point`, `Rectangle`, `Vector`) are ordinary `From` impls in `icedwright-types` behind its optional `iced` feature, which depends on `iced_core`; putting them there, beside the types, avoids orphan-rule errors. The probe enables the feature, and since the featureless probe already depends on `iced_core` its dependency set does not change. Without the feature `icedwright-types` depends on nothing but optional `serde`.

### Errors

```rust
pub type Result<T = (), E = Error> = std::result::Result<T, E>;

#[derive(thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    #[error(transparent)] Harness(#[from] HarnessError),
    #[error(transparent)] Config(#[from] ConfigError),
    #[error(transparent)] Action(#[from] ActionError),            // actions.md
    #[error(transparent)] Check(#[from] icedwright_check::CheckError), // assertions.md
    #[error(transparent)] Locator(#[from] LocatorError),          // icedwright-locator
    #[error(transparent)] Snapshot(#[from] SnapshotError),        // snapshots.md
    #[error(transparent)] Io(#[from] std::io::Error),
    #[error(transparent)] Json(#[from] serde_json::Error),
    #[error(transparent)] Other(Box<dyn std::error::Error + Send + Sync>),
}

impl Error {
    pub fn other(error: impl std::error::Error + Send + Sync + 'static) -> Self;
}

#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum HarnessError {
    #[error("icedwright runs its own runtime; use #[test] or #[icedwright::test], not #[tokio::test]")]
    InsideRuntime,
    #[error("the app has exited")]
    Exited,
    #[error("no window {0:?}")]
    NoSuchWindow(window::Id),
    #[error("the app never settled after 100,000 turns")]
    #[non_exhaustive]
    NeverIdle { busiest: Vec<UntypedTaskId> },
    #[error("the process hung: no progress for {since_progress:?} during {step}")]
    #[non_exhaustive]
    Hung { step: String, since_progress: std::time::Duration, cause: HangCause },
    #[error("task {task} panicked: {message}")]
    #[non_exhaustive]
    TaskPanicked { task: UntypedTaskId, message: String },
    #[error("iced's time backend is {executor}, not tokio")]
    #[non_exhaustive]
    NonTokioTimeBackend { executor: &'static str },
    #[error("{component} runs on real time")]
    #[non_exhaustive]
    RealTimer { component: &'static str },
    #[error("{0} is not supported headlessly")]
    UnsupportedAction(&'static str),
    // task control, effects.md
    #[error("task {task} started with no route or hold")]
    #[non_exhaustive]
    Unrouted { task: UntypedTaskId },
    #[error("task {task} is {state:?}")]
    #[non_exhaustive]
    TaskGone { task: UntypedTaskId, state: TaskState },
    #[error("no {name} task started within {timeout:?}")]
    #[non_exhaustive]
    NoTask { name: &'static str, timeout: VirtualDuration },
    #[error("fake {fake} had no answer for {request}")]
    #[non_exhaustive]
    Unanswered { fake: &'static str, request: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum HangCause {
    AppCall { what: &'static str },
    BlockingWork { job: Option<UntypedTaskId> },
    ExternalSources { sources: Vec<String> },
}
```

Every error is a `thiserror` enum, `#[non_exhaustive]` on the enum and on each struct variant, one per crate (`icedwright-locator`'s `LocatorError`, `icedwright-check`'s `CheckError`, `icedwright-semantics`'s and the probe's own), and folds into `icedwright::Error` with `From`. Inside the `icedwright` crate the parts' enums (`HarnessError`, `ActionError`, `SnapshotError`, `ConfigError`) are the payloads of its one `Error`. A locator failure inside an action reaches `Error` as `ActionError::Locator` only; `Error::Locator` is for direct locator calls such as parsing a selector string, so each failure has one path.

`Error` implements `std::error::Error`, so it cannot also have a blanket `From<E: std::error::Error>` (that would overlap `From<T> for T`). Instead it has `From` for the two errors tests meet most, `std::io::Error` and `serde_json::Error`, and `Error::other(e)` for anything else, so a test writes `fs::read(path).map_err(Error::other)?` for an app's own error type. Crates above `icedwright` (`icedwright-audit`, `icedwright-explore`) add `impl From<TheirError> for icedwright::Error` themselves, which the orphan rule allows because their error type is local there. `Error`'s `Debug` is written by hand to print the full human report, because libtest prints a returned error with `{:?}`; [assertions.md](assertions.md) owns how each variant reads. A wrong output type for a task is not in the list: it does not compile ([effects.md](effects.md)).

### The typed message log

`messages()` keeps every message `update` received, as the value and its `Debug` text, so [assertions.md](assertions.md)'s `ui.expect_messages().to_contain(Message::Saved)` compares values, not strings. Coverage needs more than the messages seen: it needs every variant that could have been. `#[derive(Messages)]` on the app's message enum generates that list at compile time. The trait is defined once, in `icedwright-types`; the derive is in `icedwright-probe-macros` and re-exported by the probe:

```rust
// icedwright-types
pub trait Messages {
    /// Every variant, nested ones as `Editor::Bold`, in declaration order.
    fn variants() -> &'static [VariantPath];
    fn variant(&self) -> VariantPath;
}

// app code, in production, with no cfg_attr
#[derive(Debug, Clone, icedwright_probe::Messages)]
pub enum Message {
    ListLoaded(Result<Vec<Summary>, ApiError>),
    Open(NoteId),
    #[messages(nested)]
    Editor(editor::Message),   // listed as Editor::Insert, Editor::Undo, ..
    Saved,
}
```

This is the function form [beyond.md](beyond.md) uses for coverage, and the only definition. The derive backs `variants()` with a `static` for a flat enum and with a `LazyLock` for one with `#[messages(nested)]` variants, which lets it build `Editor::Insert` paths on stable Rust and for generic message enums, where a `const` slice could not. It adds that list and `variant`, nothing else, so it is applied in production code and integration tests in `tests/` can see it; `#[cfg_attr(test, ..)]` would hide it from them, because `cfg(test)` is only set when the library is its own unit-test binary. It accepts only enums, and `#[messages(nested)]` only on a single-field variant whose type also derives `Messages`. `coverage()` exists only where `P::Message: Messages`, so asking for coverage of an app that has not derived it is a compile error, not an empty report. [beyond.md](beyond.md) owns the coverage report and its file format.

### Configuration

`HarnessConfig<P>` is a plain builder with typed fields and a `Default`, so the test macro and the run matrix in [beyond.md](beyond.md) can fill it from an `Environment`. It is generic because task rules can match on `P::Message`, which also means a config built for one program does not compile against another; it is written `HarnessConfig<P>` everywhere, never bare. Every method takes `self` and returns `Self`, and each is `#[must_use]`, as is the type. `HarnessBuilder<P>` is the program plus a `HarnessConfig<P>`, with the same methods and `build()`; nothing is builder-only. Everything a test must arrange before `boot` runs, task rules and fakes included, is in the config, because boot starts its tasks before the test body gets the harness.

```rust
#[must_use]
pub struct HarnessConfig<P: TestProgram> {
    pub size: Option<Logical<Size>>,           // overrides Program::window().size
    pub scale_factor: ScaleFactor,             // the "system" factor, ONE by default
    pub max_widget_scale: ScaleFactor,         // largest float scale, for actions.md's click nudge; ONE
    pub system_theme: theme::Mode,             // Light by default
    pub monitor_size: Logical<Size>,           // 1920 by 1080
    pub wall_clock_start: SystemTime,          // 2026-01-01T00:00:00Z
    pub frame_interval: VirtualDuration,       // 16_667 µs
    pub default_timeout: VirtualDuration,      // 5 s
    pub hang_after: HangAfter,                 // 120 s of real time with no progress, or Off
    pub real_clock: Arc<dyn RealClock>,        // injected so the hang detector is testable
    pub platform: Platform,                    // X11 or Wayland quirks, effects.md
    pub preset: Option<&'static str>,          // a Program::presets() entry to boot from
    pub renderer: Renderer,                    // Renderer::TinySkia
    pub draw: Draw,                            // Draw::OnDemand or Draw::EveryFrame
    pub fonts: Fonts,                          // snapshots.md
    pub tasks: TaskRules<P>,                   // effects.md: routes, holds, deny_unrouted
    pub external_sources: Vec<ExternalSource>, // effects.md
    pub clipboard: FakeClipboard,              // effects.md
    pub observers: Vec<Box<dyn StepObserver<P>>>,
    pub trace: TraceConfig,                    // tooling.md
    pub out_dir: Option<PathBuf>,
}

impl<P: TestProgram> HarnessConfig<P> {
    #[must_use]
    pub fn size(self, size: impl Into<Logical<Size>>) -> Self;
    #[must_use]
    pub fn scale_factor(self, factor: ScaleFactor) -> Self;
    #[must_use]
    pub fn tasks(self, rules: impl FnOnce(&mut TaskRules<P>)) -> Self;
    #[must_use]
    pub fn external_source(self, source: ExternalSource) -> Self;
    #[must_use]
    pub fn clipboard(self, clipboard: FakeClipboard) -> Self;
    // one method per field, each #[must_use]
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HangAfter { After(HangWindow), Off }
pub struct HangWindow(std::time::Duration);   // never zero: from_secs(NonZeroU64), from_millis(NonZeroU64), new(Duration) -> Option

#[cfg_attr(test, mockall::automock)]
pub trait RealClock: Send + Sync {
    fn now(&self) -> std::time::Instant;
}
```

Real time appears in exactly two places, `hang_after` and `RealClock`, and both use `std::time` types; everything virtual uses `icedwright::time`. Enums replace the booleans and strings that used to sit here (`Draw`, `Fonts`, `Renderer`), so an unknown renderer name cannot be written. `#[must_use]` sits on types and functions, never on an impl block, where it does nothing.

Environment variables override only the fields the [table below](#environment-variables) lists. They are read and parsed once per process, into the same types (`HangAfter`, `TraceMode`, `PathBuf`), by `EnvOverrides::from_env() -> Result<EnvOverrides, ConfigError>`, and applied when a harness is built. A value that does not parse fails `build` with `ConfigError::Invalid { var, value, expected }`, the same way every time; nothing reads the environment after that.

A test reads like this. The program value carries its own dependencies, so the test builds them first and hands the finished program over:

```rust
#[test]
fn the_toast_leaves_after_four_seconds() -> icedwright::Result {
    let mut h = Harness::builder(motion::program()).size((1280.0, 820.0)).build()?;

    h.get_by_role(role::Button).name("Notify").click()?;
    expect(h.get_by_role(role::Status).name("Saved")).to_be_visible()?;

    h.advance(VirtualDuration::from_secs(4))?;
    expect(h.get_by_role(role::Status).name("Saved")).not().to_be_visible()?;
    Ok(())
}
```

## Building a harness

`Harness::new` takes any `P: TestProgram`. `iced::application(..)` and `iced::daemon(..)` both return a type that implements `Program` (`iced-0.14.0/src/application.rs:459`, `daemon.rs:295`), so an app that wants testing splits its `run` into a `program` function returning the builder and a `run` that calls `.run()` on it. Dependencies go in through that function's parameters, which is constructor injection at the level iced gives us: the boot closure captures them. The `notes` example does it like this:

```rust
pub fn program(
    api: Box<dyn NotesApi>,
    desktop: Box<dyn Desktop>,
    data_dir: PathBuf,
    locale: Locale,
) -> iced::Application<impl iced::Program<State = Notes, Message = Message, Theme = iced::Theme, Renderer = iced::Renderer>> {
    let deps = Deps::new(api, desktop, data_dir, locale);
    iced::application(move || Notes::new(deps.clone()), Notes::update, Notes::view)
        .title(Notes::title)
        .subscription(Notes::subscription)
}

pub fn run() -> iced::Result {
    program(Box::new(HttpNotesApi::new(server_url())), Box::new(XdgDesktop), data_dir(), Locale::system()).run()
}
```

That is the `notes` entry point exactly as [testing.md](testing.md) lists it, with the other examples' beside it: `counter::program()`, `widget_zoo::program(Page)`, `todo::program(Box<dyn Store>, Annotations)`, `windows::program()`, `cube::program(Box<dyn Library>)`, `motion::program()`, `blocking::program(PathBuf)`, `faults::program(Faults)` and `remote_demo::program()`. Each app's `tests/common/mod.rs` has a `harness()` helper built on its entry point, so a test writes `common::harness()?`. Naming `Renderer = iced::Renderer` in the return type is what lets the harness see `Headless`, and the type then implements `TestProgram`, which testing.md writes as `impl TestProgram<State = .., Message = ..>`. Anything `run` sets process-wide before building the application (a default font registered with a global, a logger) has to move into `program` or be repeated by the test, or the harnessed app differs from the real one. Store-like fixtures are ordinary values built before the program: `TempDir::for_test()`, from the fixtures in [beyond.md](beyond.md), makes a directory named after the running test and deletes it on drop. Network fakes, file pickers and other services go in the same way; [effects.md](effects.md) covers them.

`build` refuses to run inside another tokio runtime (`tokio::runtime::Handle::try_current()` succeeds) and returns `HarnessError::InsideRuntime`. Nested runtimes would otherwise panic deep inside tokio.

## Sync, not async

The harness API is synchronous. Each method blocks the test thread on the harness's own runtime until the step is done.

Rust UI tests are `#[test] fn` bodies run by libtest, one thread per test. A synchronous harness works there with no attribute and no runtime set-up, and libtest's thread-per-test model gives each harness its own current-thread runtime for free. An async harness would have to run on the test's runtime, which means `#[tokio::test(flavor = "current_thread", start_paused = true)]` on every test. Forgetting `start_paused` gives real timers, and the multi-thread flavour makes `tokio::time::pause` panic (`tokio-1.54.1/src/time/clock.rs:117`). The harness would no longer own the clock.

Ergonomics point the same way. `P::State` and `UserInterface` are not `Send`, so every future borrowing the harness is `!Send`, and a chain like `h.get_by_role(..).click().await?` holds `&mut Harness` across an await for no benefit when everything runs on one thread anyway. Property-based exploration ([beyond.md](beyond.md)) calls test steps from proptest's synchronous closures. Playwright is async because JavaScript has no way to block; Rust does.

The cost is that a test cannot `.await` its own futures directly. `h.block_on(future)` runs one on the harness runtime under virtual time, for example a fake server's control call. The methods `RemoteApp` copies from here are synchronous too ([remote.md](remote.md)).

## How it works

### The executor

The harness implements `iced_futures::Executor` (`iced_futures-0.14.0/src/executor.rs:5`) as `HarnessExecutor`, a handle to a tokio runtime built with:

```rust
tokio::runtime::Builder::new_current_thread()
    .enable_time()
    .enable_io()
    .start_paused(true)
    .max_blocking_threads(1)
    .thread_keep_alive(std::time::Duration::ZERO)
    .thread_name_fn(blocking.on_spawn("icedwright-blocking"))
    .on_thread_stop(blocking.on_stop())
    .build()
```

It then wraps it in `iced_futures::Runtime<HarnessExecutor, mpsc::UnboundedSender<Action<P::Message>>, Action<P::Message>>` (`iced_futures-0.14.0/src/runtime.rs:15`), the same shape `iced_winit` uses with its own executor and proxy (`iced_winit-0.14.1/src/lib.rs:1303`). `Runtime::run` spawns each task's stream, `Runtime::track` spawns subscription recipes and `Runtime::broadcast` feeds them events, so subscriptions behave exactly as under winit. `P::Executor` is never constructed. Every future the app starts, whether from `boot`, `update` or a subscription, goes through `HarnessExecutor::spawn`, which wraps it in an `Instrumented` future before handing it to tokio. `Instrumented` counts polls, catches panics with `catch_unwind` (tokio would otherwise bury a task panic in a `JoinHandle` that iced drops, and the message the task should have sent would never arrive), records which thread wakes it, and carries the task record [effects.md](effects.md) builds on.

Blocking work runs on one thread, one job at a time, in the order the jobs were spawned. That covers `spawn_blocking` and everything built on it, such as `tokio::fs`. The harness counts it with stable tokio API only (the blocking-pool metrics are behind `tokio_unstable`, `tokio-1.54.1/src/runtime/metrics/runtime.rs:249`). The count rises in the function passed to `thread_name_fn`, which tokio calls synchronously on the spawning thread inside `spawn_thread`, before the OS thread exists (`tokio-1.54.1/src/runtime/blocking/pool.rs:514`), so it is non-zero before `spawn_blocking` returns to the app's task. It falls in `on_thread_stop`. The function also returns the fixed thread name, since `thread_name` and `thread_name_fn` set the same field. With one thread and a zero keep-alive, a thread lives exactly while blocking work is queued or running: a thread that finishes its job and finds another queued keeps running, and an exiting thread leaves the pool under the pool lock (`pool.rs:716`) before a new job can start a replacement. In-flight blocking work counts as pending, so `settle` waits for it, and while it runs tokio's test-util also holds the clock still (`tokio-1.54.1/src/runtime/blocking/schedule.rs:25`).

One thread is what makes the order fixed, and it has a cost: a blocking job that never returns (a worker loop on a `std::sync::mpsc` receiver, a database connection kept on a blocking thread, a blocking file watcher, `tokio::io::stdin()`) holds the only thread, and every later blocking job queues behind it. A job that waits for another blocking job deadlocks. The hang detector reports this after the no-progress window as `Hung { cause: BlockingWork { job } }`, and the message names `spawn_blocking` and the two supported patterns: run a long-lived worker on the app's own thread and declare it as an external source ([effects.md](effects.md)), or put it behind the app's own trait and fake it in tests.

Tasks run on icedwright's executor whatever the app chose, but the app's iced features still pick what `iced::time::every` compiles to. Under the `tokio` feature it is a `tokio::time::interval_at` (`iced_futures-0.14.0/src/backend/native/tokio.rs:42`), which runs on the paused clock because the stream is polled inside the harness runtime. Under `smol` it is `smol::Timer::interval`, real time on async-io's reactor thread (`backend/native/smol.rs:54`). Under `thread-pool` there is no `time` module at all (`backend/native/thread_pool.rs:20`), so `iced::time::every` does not exist and apps write their own ticker.

### Boot

The order follows `iced_winit::run` (`iced_winit-0.14.1/src/lib.rs:67` to `130`) so an app sees the same sequence of events as it does in production:

1. Build the runtime, then advance its paused clock by `EPOCH_OFFSET` (one day). From here on a virtual instant is always more than a day ahead of any real instant read during the test, which is what makes real-clock instants recognisable.
2. Fill the probe's hooks. With its `control` feature the probe exposes a hidden `time::install(fn() -> std::time::Instant, fn() -> SystemTime)`; the harness, which depends on tokio, installs two functions that read `tokio::time::Instant::now()` and the virtual wall clock. tokio's test-util `now()` reads the runtime of the calling thread, so one process-wide install gives each test thread its own clock. The probe never depends on tokio, and without `control`, `icedwright_probe::time::now()` is plain `Instant::now()`. The task controller from [effects.md](effects.md) is set for the harness thread.
3. Load fonts as [snapshots.md](snapshots.md) decides, and create one headless renderer per window with `Headless::new(default_font, default_text_size, Some("tiny-skia"))`.
4. Install `HarnessConfig::tasks`, `external_sources` and `clipboard`, then call `Program::boot`, or the named `Preset::boot`, inside `runtime.enter`.
5. If `Program::window()` returns settings, open the main window with them (size overridden by `HarnessConfig::size`), queue `window::Event::Opened`, and only then start the boot task, because winit chains the boot task after the open (`lib.rs:108` to `113`). A daemon returns `None` and gets no window until it opens one.
6. Track the first subscription and settle.

### The update, view and redraw loop

Everything that can run app or widget code runs inside `runtime.enter`: `program.update`, `view`, `UserInterface::update`, `draw` and `operate`. Widgets read the probe clock in `update` and `draw`, not only the program's `update`, and tokio's `now()` only sees the paused clock inside a runtime context.

`settle` repeats one turn until a turn does nothing. Windows are kept in a `BTreeMap` by `window::Id`, and every per-window step (input batches, operations, redraws) visits them in that order; winit uses `FxHashMap` order (`lib.rs:1747`), which would make focus operations across windows depend on hashing. A turn mirrors winit's `AboutToWait` and `RedrawRequested` handling:

- Input events queued by `send` go to each window's `UserInterface::update` with that window's cursor, renderer and the fake clipboard. Each event and its status is then broadcast to subscriptions as `subscription::Event::Interaction` (`lib.rs:1188` to `1212`), which is how `event::listen_with` sees a dropped file. `send_to_widgets` skips the broadcast, for [snapshots.md](snapshots.md)'s caret handling.
- Messages are applied in order and logged, value and `Debug` text, in `messages()`. For each, `program.update` runs and the returned task's stream is polled once with a no-op waker until it is pending or finished, performing immediately available actions on the spot, exactly as winit's `update` does (`lib.rs:1313` to `1336`). Widget operations such as `focus_next` therefore apply before the next event, as they do in the real app. The rest of the stream is spawned. After the batch the subscription is tracked once, and title, theme and scale factor are re-read for every window (`window/state.rs:207`).
- Every window is rebuilt from its `user_interface::Cache`. A `UserInterface` borrows the view, which borrows the state, so it cannot outlive a turn. The harness does what the Emulator does (`iced_test-0.14.0/src/emulator.rs:186`) and what winit does with `ManuallyDrop`: build, use, `into_cache`. Anything that must read the same instance that handled an event (actions.md's cursor probes) runs as an operation before `into_cache`.
- Actions that tasks sent through the channel are drained. `Action::Output` joins the message queue, and everything else is performed as described under [Runtime actions](#runtime-actions).
- Redraws are delivered by the rules under [Redraws](#redraws). A frame redraw repeats up to three times while it produces messages or changes layout, as winit does (`lib.rs:820` to `945`), then records the `State::Updated` fields: `redraw_request`, `input_method` and `mouse_interaction`. Drawing is on demand: `UserInterface::draw` still calls `overlay` on the root (`iced_runtime-0.14.0/src/user_interface.rs:520` to `530`), but iced's own widgets change no state while drawing, so the harness only draws when `render`, a trace frame, the headed viewer or `Draw::EveryFrame` asks.
- One tokio yield round runs. `tokio::task::yield_now` keeps the harness task runnable, so the runtime parks with a zero timeout and the paused clock moves by zero (`tokio-1.54.1/src/runtime/time/mod.rs:235` to `272`). Every ready task, instrumented or not, is polled in the round, and any action they send lands in the channel.

The app is settled when a turn has no input, no messages, no actions, no frame redraw due at the current instant, no instrumented task polled, no blocking work counted, no declared one-shot external source in flight ([effects.md](effects.md)), and `Handle::metrics().num_alive_tasks()` (stable) unchanged across two consecutive quiet rounds. The last check catches futures an app starts with `tokio::spawn` inside a task, which bypass `HarnessExecutor::spawn`; under `--cfg tokio_unstable` the harness uses `Builder::on_before_task_poll` and counts their polls exactly. `settle` never advances virtual time. Waiting for blocking work or an external one-shot is a wait for a condition, and only the hang detector bounds it.

`generation()` counts turns that could have changed what is on screen. The semantic tree is collected once per window per generation through `icedwright_semantics::collect`, and `tree()` returns the cached `Arc` until the generation moves.

`operate` takes any `Operation<T>`. `UserInterface::operate` only accepts `&mut dyn Operation` (that is, `Operation<()>`, `user_interface.rs:539` to `543`), so the harness wraps it in a forwarding operation that keeps the inner `finish()`, as `task::widget` does with `operation::map` (`iced_runtime-0.14.0/src/task.rs:423` to `434`). Operations must be `Send` (`iced_core-0.14.0/src/widget/operation.rs:20`).

### Virtual time

`advance_to(target)` alternates settling and sleeping:

```rust
loop {
    self.settle()?;
    if self.now() >= target {
        return Ok(());
    }
    let deadline = self.next_wake_up().map_or(target, |w| w.at.min(target));
    self.runtime.block_on(async {
        tokio::select! {
            biased;
            _ = self.actions.next() => {}
            _ = tokio::time::sleep_until(self.tokio_instant(deadline)) => {}
        }
    });
}
```

When every task is idle, tokio's auto-advance moves the paused clock straight to the earliest pending timer (`tokio-1.54.1/src/time/clock.rs:120`), which is either one of the app's (a `sleep`, an `interval`, a `time::every`) or the harness's own deadline for the next frame or the target. If an app timer fires first, its task sends an action, `select!` returns at that virtual instant, and the loop settles before going on. Time therefore moves only when nothing is runnable, and every timer fires at its exact instant. tokio does not expose its timer queue, so `next_wake_up` only knows the harness's own deadlines.

That is why "idle" for a retry loop is defined by doing, not by looking. `advance_until(deadline, condition)` runs the loop above with the condition checked after every settle and returns `Waited { at, idle_since, external }`, assertions.md's type with `I = VirtualInstant`. `idle_since` is the virtual instant after which no task was polled, no timer fired, no message was applied and no frame was delivered; widget timer and real-clock redraws ([Redraws](#redraws)) do not count. If nothing ran after the last evaluation, the loop jumps straight to the deadline and [assertions.md](assertions.md) reports "idle until the deadline". On a paused clock that costs no real time, and an app with a pending `tokio::time::sleep` is never mistaken for idle, because the sleep fires on the way.

Declared external sources ([effects.md](effects.md)) change one step. When the loop reaches its deadline while a declared source is live (it advances virtual time as usual until then, so tokio timers fire; "As built" says why), it does not stop: it calls `wait_for_external()`, which blocks the test thread until a foreign wake reaches a declared source's task, or that task ends, and returns `Delivered(id)`, `Ended(id)` or `NoneLive`. Virtual time does not move while it blocks. The loop then settles and evaluates again. A wait that has called `wait_for_external` at least once has a fixed real-time ceiling equal to `hang_after` (120 s by default), counted from when the wait began and reset by nothing: not by deliveries, not by the messages, tasks or frames they cause. A condition that never becomes true while a periodic source keeps delivering therefore ends, with `Hung { cause: ExternalSources { sources } }` naming the sources. That ceiling is the one real-time bound on `expect`, and it applies only while external sources are declared; it is set to a value no correct test reaches under any load, and `Waited::external` lists the sources it waited on. `wait_for_external` is public so [actions.md](actions.md) can use the same wait in actionability.

Two tasks woken at one instant are polled in the order tokio wakes them. tokio's wheel pushes new entries to the front of a slot (`runtime/time/wheel/level.rs:133`) and drains slots from the back (`wheel/mod.rs:241`), which gives registration order within a slot. tokio documents no such guarantee, so the harness pins the behaviour with a test, and [effects.md](effects.md) gives a way to fix the order explicitly when it matters.

`now()` reads `tokio::time::Instant::now()` and stores its offset from boot. `RedrawRequested`, `window::frames()` and `iced::time::every` under tokio all carry the matching `iced::time::Instant` (`to_iced(now())`), so an app that takes its time from those (as iced 0.14's `Animation::go(state, at)` and `is_animating(at)` expect) is fully deterministic. `wall_clock()` is `wall_clock_start` plus the virtual time since boot, and `icedwright_probe::time::{now, system_now}` return the same two values to app code running on the harness thread.

### Redraws

The harness delivers three kinds of redraw, and only the first is a frame:

| Kind | When | Delivered to | Counts as pending work | Broadcast, `generation()`, trace frame |
|---|---|---|---|---|
| frame | after a turn that changed state, at `NextFrame` requests, at frame boundaries `epoch + n * frame_interval` during `advance`, waits and `next_frame()` | widgets | until delivered | yes |
| widget timer | `RedrawRequest::At(t)` with `t` in the virtual domain, at `t`, or on the next frame boundary when `t` is not after now, or on the frame if the window is waiting for one; one asked for during a redraw is replaced by the next redraw's requests | widgets | no | only if it produced messages or changed layout |
| real-clock | `RedrawRequest::At(t)` with `t` before the virtual epoch | widgets, on the next frame | never | only if it produced messages or changed layout |

Frames land on the same instants in every run, so a snapshot mid-animation is the same picture each time. A widget timer redraw is how `text_input` blinks its caret: it requests `now + (500 - (now - updated_at) % 500)` ms, where `updated_at` came from the real clock (`text_input.rs:1336` to `1350`, `text_editor.rs:713` to `726`), so its instant varies by run. Delivering it to widgets without broadcasting it keeps `window::frames()` subscribers, the message log and the trace identical across runs, and since it never counts as pending work the caret cannot stop the harness settling. The redraw `text_input` asks for when it regains focus (`shell.request_redraw()`, `text_input.rs:1321` to `1327`) is `NextFrame`, so it is a frame; that is deterministic, but it means an explicit `render` that hides the caret by toggling focus changes what follows, which snapshots.md states.

A real-clock request is never delivered immediately, whatever its instant, so no outcome can depend on how long the `update` call that produced it took. It is delivered on the next frame, and adds a warning diagnostic.

The delayed-tooltip check runs at the end of every settled turn, not only after pointer actions, because a trigger can arrive under a resting pointer without any pointer action: a click deletes a row and the next row slides up, or a resolved task relayouts the view. The rule, as review.md rules it: after a settled turn, any tooltip trigger under the resting pointer whose overlay is not open is treated as delayed, and the harness sends `CursorLeft` as the turn's last event, before the next frame, recording it in the trace and in `real_clock_deadline(window)`. A zero-delay tooltip has opened by then, in the same event that put the pointer over it (`tooltip.rs:228` to `231`), so it is left alone. A tooltip with a non-zero delay is still `Hovered` (`tooltip.rs:233` to `236`), so it gets `CursorLeft`. `CursorLeft` returns a delayed tooltip to `Idle` whatever real time has passed (`tooltip.rs:237` to `239`), so it can never open. Asserting that a delayed tooltip appears is refused, at once and never retried into a pass, with an error pointing at upstream.md's `clock`. [actions.md](actions.md) shares the rule and owns what a pointer action reports when it happens.

### Clocks tokio does not own

| Source | What the harness does |
|---|---|
| iced built with `smol` and not `tokio`, so `iced::time::every` and `iced::time::repeat` are real timers | at build, `std::any::type_name::<iced_futures::backend::default::Executor>()` names `iced_futures::backend::native::smol::Executor` (a unit struct, `backend/native/smol.rs:5`) rather than a tokio runtime; matched on the module path. Feature unification means icedwright sees the app's iced features. `build` fails with `HarnessError::NonTokioTimeBackend`, naming the `[dev-dependencies]` line to add |
| a component that declares a real-time ticker through `icedwright_probe::time::real_timer(name)`, such as iced-cube's ticker without its `tokio` feature (`iced-cube/crates/iced-cube/src/ticker.rs:13`, see upstream.md's `cube-feature`) | the declaration is structural, so the step that creates the subscription fails with `HarnessError::RealTimer { component }` every run |
| work fed from a thread the harness does not own: a `std::thread` ticker, `smol::Timer`, a channel filled by a thread | a foreign wake is recorded as a diagnostic, never an error. Unless the source is declared ([effects.md](effects.md)), idle means idle; when a wait then times out with such tasks pending, the timeout message names the foreign wakes first. The docs say plainly that an undeclared foreign source makes a test non-deterministic and that icedwright cannot detect it reliably |
| a real-clock instant arriving in a redraw request or a time subscription's output | a warning diagnostic. Redraw requests are handled as in [Redraws](#redraws); a subscription instant before the epoch is passed through and noted |
| `Instant::now()` or `SystemTime::now()` in app logic that never reaches a redraw request, such as `if now - self.last_edit > 500ms` in `update` | cannot be intercepted. The docs say so, and ship a `clippy.toml` fragment with `disallowed-methods` for `std::time::Instant::now`, `std::time::SystemTime::now` and the `web_time` equivalents, pointing at `icedwright_probe::time`, which is a check that gives the same answer every run |
| `std::thread::sleep` or other slow work in `update`, `view` or a poll | a `SlowCall { what, real }` warning when a call takes over 100 ms of real time. Never an error |
| `tokio::task::block_in_place` | it panics on a current-thread runtime, and `Instrumented` catches the panic: `HarnessError::TaskPanicked` with a note saying why |
| `tokio::select!` without `biased;` in app tasks | not detectable. Its branch order uses tokio's runtime RNG, which only `Builder::rng_seed` fixes, and that needs `--cfg tokio_unstable` (`tokio-1.54.1/src/runtime/builder.rs:1462`). Documented; with `tokio_unstable` set the harness seeds the RNG from the test name |

Warnings are printed when the harness is dropped, which libtest shows only for failing tests or with `--nocapture`, and every failure message includes them.

The widget reads in iced 0.14 itself cannot be reached from outside iced. Each has a deterministic workaround or a refusal until upstream.md's `clock` lands:

| Read | Effect in a test | Until `clock` lands |
|---|---|---|
| `mouse::Click::new` (`mouse/click.rs:48`): consecutive presses within 6 px and 300 ms real time count as double or triple | a second click near the first becomes a double click | [actions.md](actions.md) keeps every press per button and moves a new one so that no two lie within 6 px in window coordinates or relative to any node containing both; where position matters, or no free point remains, it refuses. Double and triple clicks are refused with a fixed error on widgets that count through `Click::new` |
| `tooltip` delay (`tooltip.rs:223` to `241`) | a delayed tooltip opens on real time | the pointer never rests over its trigger, and asserting that it appears is refused; zero-delay tooltips work |
| caret blink in `text_input` (`text_input.rs:515` to `518`) and `text_editor` | caret visibility depends on real time since the last edit | caret redraws are widget timer redraws above; [snapshots.md](snapshots.md) hides or masks the caret |
| scroll transaction in `scrollable` (`scrollable.rs:600` to `616`) | whether a wheel event goes to the inner or outer scrollable depends on real time | actions.md ends every scroll gesture with `ButtonReleased(Other(u16::MAX))`, which clears the transaction |
| `combo_box` filter timestamp (`combo_box.rs:463` to `480`) | compared only for equality between states (`:480`), so no observable effect is known | none needed |

iced-cube reads the real clock in eight places and counts clicks through `Click::new` in four more; upstream.md's `cube-feature` and `cube-click-clock` route them through the probe clock. Patching `web-time` with a replaceable `Instant` was considered and does not work: `iced_futures`'s tokio backend returns `std::time::Instant` where `iced::time::Instant` is expected (`backend/native/tokio.rs:55`), so the two have to stay the same type.

Nothing in icedwright depends on an iced API that crates.io iced 0.14 lacks, so there is no feature for the hook. When a released iced carries upstream.md's `clock`, the pinned iced moves to it in its own change, the harness calls `iced_core::time::set_clock` on its thread with the virtual clock, and the workarounds in the table are deleted.

### The hang detector

Every wait is bounded in virtual time, which is the deterministic bound. Real time is used only to catch a process that has stopped, never to judge a slow one. The hang detector fails a step only when nothing has made progress for `HarnessConfig::hang_after`, 120 seconds of real time by default: no task polled to completion, no message applied, no frame delivered, no blocking job finished. Deliveries from declared external sources are not progress. A step that is slow but progressing, such as a long `advance` over an animation on a loaded machine or the first harness in a debug build loading fonts, never trips it, because each completed turn resets it.

Several cases reach it. A loop that keeps turning without progress (a task that yields forever) is normally stopped first by the deterministic bound: `settle` gives up after 100,000 turns with `HarnessError::NeverIdle` and the busiest task by poll count. A blocking job that never finishes gives `Hung { cause: BlockingWork }` with the guidance above. A wait on declared external sources is the one exception to "measured from the last progress": it has the fixed ceiling described under [Virtual time](#virtual-time), measured from the start of the wait, and ends with `Hung { cause: ExternalSources }`. A call into app code that never returns (a deadlock in `update`, a `recv()` on a channel nobody fills) cannot be interrupted from the same thread, so a watchdog thread, one per process, watches an atomic "last progress" stamp that the harness updates; it measures only while app code or a harness wait is running, never during font loading, rendering or trace encoding. Past the budget it prints "harness aborted: app call did not return", the step, the app call, the last message and every pending task to stderr, then calls `std::process::abort()`. `ICEDWRIGHT_WATCHDOG` sets the budget or turns it off for debugger sessions.

### Runtime actions

The harness performs every `iced_runtime::Action` (`iced_runtime-0.14.0/src/lib.rs:34`) itself. The test-facing fakes for clipboard, windows, theme and files are in [effects.md](effects.md); this table is what the loop does.

| Action | Harness behaviour |
|---|---|
| `Output(message)` | queued for `update` |
| `Widget(operation)` | run on every window's interface in `window::Id` order, following `Outcome::Chain`, as winit does (`lib.rs:1743` to `1761`) |
| `Clipboard(Read / Write)` | served by `FakeClipboard`, separately for `Kind::Standard` and `Kind::Primary` |
| `Window(Open)` | creates a window with the given settings and id, queues `Opened { position, size }`, then answers the channel, the order winit uses (`lib.rs:703` to `713`) |
| `Window(Close)` | queues `Closed`, broadcasts it, drops the window. An application (not a daemon) whose last window closes exits, as winit's `Destroyed` handling does (`lib.rs:1043` to `1056`) |
| `Window(Resize, Move, Maximize, Minimize, ToggleMaximize, SetMode, SetMinSize, SetMaxSize, SetResizable, SetResizeIncrements, ToggleDecorations, SetLevel, SetIcon, RequestUserAttention, GainFocus)` | applied to `WindowInfo`, with the events a window manager would send: `Resized`, `Moved`, `Focused` and `Unfocused` |
| `Window(Get*)` and `GetOldest` / `GetLatest` | answered from `WindowInfo`; `GetMonitorSize` from `HarnessConfig::monitor_size`; `GetRawId` with a stable per-window number |
| `Window(Drag, DragResize, ShowSystemMenu, Enable/DisableMousePassthrough, SetAllowAutomaticTabbing)` | recorded so a test can assert it was asked; no effect |
| `Window(Run(id, f))` | needs a real raw window handle, so `f` is dropped unrun and `UnsupportedAction("window::run")` is reported as a warning |
| `Window(Screenshot)` | rendered headlessly and returned as a real `window::Screenshot` |
| `Window(RedrawAll, RelayoutAll)` | marks every window for a frame redraw or relayout |
| `System(GetInformation)` | a fixed `Information` (`system_name: "icedwright"`, `graphics_backend: "tiny-skia"`) |
| `System(GetTheme, NotifyTheme)` | answered from and written to the fake system theme, broadcasting `SystemThemeChanged` on change |
| `Image(Allocate)` | passed to the window's renderer, as winit does (`lib.rs:1762` to `1773`) |
| `LoadFont` | loaded as [snapshots.md](snapshots.md)'s font rules say, answered `Ok(())` |
| `Reload` | every interface rebuilt from its cache, as at `lib.rs:1785` |
| `Exit` | the harness stops running tasks, `has_exited()` becomes true and later steps return `HarnessError::Exited` |

### Windows

Each window has its own `UserInterface` cache, renderer, cursor, logical size, scale factor, theme and recorded `State::Updated`. Input goes to the focused window unless a `WindowRef` or a handle scoped to a window says otherwise. Focus follows opening (a new window takes focus, as on most desktops), `GainFocus` and `WindowRef::focus`, each sending `Unfocused` to the old window and `Focused` to the new one.

`request_close` behaves like the user pressing the close button. If the window's settings have `exit_on_close_request`, it runs the `Close` action path; otherwise it queues `CloseRequested` for the app to handle, which is what an app listening to `window::close_requests()` expects before it saves and closes. `wait_for_window` advances virtual time until a window matching the predicate exists, for flows such as "Preferences opens in its own window".

### Size, scale and theme

The main window's logical size comes from `HarnessConfig::size`, then from `Program::window().size`, whose default is 1024 by 768 (`iced_core-0.14.0/src/window/settings.rs:106`). Physical size is logical size times the effective scale factor, which is the system factor from the config times `Program::scale_factor(state, window)`, the product winit's window state uses (`iced_winit-0.14.1/src/window/state.rs:68`).

`resize` acts as a user drag: it refuses a window whose settings say it is not resizable, clamps to the minimum and maximum size, sends `Resized` and relayouts. `force_size` skips those checks, as a tiling window manager would. `set_scale_factor` sends `Rescaled` (`conversion.rs:353`) and relayouts at the new logical size. Both are allowed mid-test, and the next `tree()` reflects them.

A window's theme is `Program::theme(state, window)` when that returns `Some`, and otherwise `<P::Theme as theme::Base>::default(system_theme)`, as in `window/state.rs:60`. `set_system_theme` updates the fake, broadcasts `SystemThemeChanged`, and re-resolves the theme of every window that follows the system.

### Fonts

The font system is a process-wide static (`iced_graphics-0.14.0/src/text.rs:116`), and cosmic-text fills it with the machine's own fonts when it is built (`cosmic-text-0.15.0/src/font/system.rs:400`). Text width decides wrapping, and wrapping decides where actions click, so fonts matter for every test, not only screenshots. [snapshots.md](snapshots.md) owns the rules: it settles from the cosmic-text source whether loading extra fonts can change text that names a bundled family. If it cannot, the font system is the union of every set requested and test order does not matter. If it can, visual snapshots require one process per test and fail with a fixed error outside nextest. The harness loads fonts at boot and on `LoadFont` exactly as those rules say, and `HarnessConfig::fonts` carries the choice.

### Environment variables

This table is the source for the docs site's "Environment variables" reference page. Each variable is parsed once per process by `EnvOverrides::from_env`, into the type named here, except where noted.

| Variable | Values | Type | Owner |
|---|---|---|---|
| `ICEDWRIGHT_OUT_DIR` | a directory; default `target/icedwright/` | `PathBuf` | this file. `traces/`, `snapshots-failed/` and `coverage/` go under it |
| `ICEDWRIGHT_WATCHDOG` | a duration such as `120s`, or `off` | `HangAfter` | this file |
| `ICEDWRIGHT_TRACE` | `off`, `on-failure` (default), `always` | `TraceMode` | [tooling.md](tooling.md) |
| `ICEDWRIGHT_TRACE_DIR` | a directory, overriding `traces/` under the out dir | `PathBuf` | tooling.md |
| `ICEDWRIGHT_TRACE_MAX_MB` | a size in MB | `u32` | tooling.md |
| `ICEDWRIGHT_HEADED` | `1`, or `step` to pause before every step | `Headed` | tooling.md |
| `ICEDWRIGHT_SLOW_MO` | a duration such as `250ms` | `std::time::Duration` | tooling.md |
| `ICEDWRIGHT_STUDIO` | path to the studio binary | `PathBuf` | tooling.md |
| `ICEDWRIGHT_SCREENSHOTS` | `off` to skip failure screenshots | `bool` | [assertions.md](assertions.md) |
| `ICEDWRIGHT_UPDATE` | `always` to write baselines and templates directly | `UpdateMode` | [snapshots.md](snapshots.md) |
| `ICEDWRIGHT_SEED` | a hex seed for exploration and property tests | `Seed` | [beyond.md](beyond.md) |
| `ICEDWRIGHT_COVERAGE` | `1` to write coverage files | `bool` | beyond.md |
| `ICEDWRIGHT_REMOTE` | `1` for the default socket, or a path; read by the app at start, not by `EnvOverrides` | `RemoteEndpoint` | [remote.md](remote.md) |

## Coming from iced_test

A typical `iced_test` 0.14 suite builds the app by hand, feeds server replies in as messages, and turns clicks into messages with a fresh `Simulator` each time. Written against the `notes` example, it looks like this:

```rust
#[test]
fn opening_a_note_shows_its_text() -> Result<(), iced_test::Error> {
    let (mut notes, _) = Notes::new(temp_store(), fake_api());
    let _ = notes.update(Message::ListLoaded(Ok(vec![summary("n1", "Garden plan")])));

    let mut ui = iced_test::simulator(notes.view());
    ui.click("Garden plan")?;
    for message in ui.into_messages().collect::<Vec<_>>() {
        let _ = notes.update(message);
    }
    let _ = notes.update(Message::NoteLoaded(Ok(note("n1", "Dig the beds."))));

    assert!(iced_test::simulator(notes.view()).find("Dig the beds.").is_ok());
    Ok(())
}
```

The tasks `update` returns are dropped, so the test never checks that clicking the note asks for it, and the `ListLoaded` and `NoteLoaded` replies arrive because the test says so, not because the app asked. With the harness, the app's own named tasks are held and answered when it asks ([effects.md](effects.md)), and the click runs through the real `update` and the real tasks. This uses only Core features:

```rust
#[test]
fn opening_a_note_shows_its_text() -> icedwright::Result {
    let dir = TempDir::for_test()?;
    let config = HarnessConfig::default().tasks(|t| {
        t.hold::<ListNotes>();
        t.hold::<OpenNote>();
    });
    let program = notes::program(Box::new(UnusedApi), Box::new(UnusedDesktop), dir.path().into(), Locale::EN_GB);
    let mut h = Harness::with_config(program, config)?;

    h.tasks().resolve::<ListNotes>(Ok(vec![summary("n1", "Garden plan")]))?;
    h.get_by_role(role::ListItem).name("Garden plan").click()?;
    h.tasks().resolve::<OpenNote>(Ok(note("n1", "Dig the beds.")))?;
    expect(h.get_by_text("Dig the beds.")).to_be_visible()?;
    Ok(())
}
```

The hand-fed `update` calls become replies to tasks the app actually started, and `resolve::<OpenNote>` fails with `NoTask` if the click never asked for the note. A later milestone adds routes and `deny_unrouted`, which answer every matching task without a line per reply. `find(..).is_ok()` becomes `expect(..).to_be_visible()`, which waits, and an `.is_err()` absence check becomes `expect(..).not().to_be_visible()`, which [assertions.md](assertions.md) can tell apart from "not yet".

## Edge cases and failure modes

| Situation | What the user sees |
|---|---|
| `Harness::new` inside `#[tokio::test]` | `HarnessError::InsideRuntime` |
| a helper returns `Harness<impl iced::Program<..>>` | methods do not resolve; the docs and the compile-fail test point at `impl TestProgram` |
| an app's `program()` returns `Application<impl Program<..>>` without `Renderer = ..` | `Harness::new` does not compile, with `Headless` named; the fix is naming the renderer |
| iced built with `smol` and not `tokio` | `HarnessError::NonTokioTimeBackend` from `build`, with the `[dev-dependencies]` line to add |
| a component declares a real-time ticker | `HarnessError::RealTimer` from the step that subscribed, naming the component and the feature that fixes it |
| a task panics | `HarnessError::TaskPanicked { task, message }` from the step that polled it, with the task's name or origin |
| `update` or `view` panics | the panic reaches the test thread unchanged; the harness's drop guard prints the last ten messages and the trace path |
| an app timer keeps firing with no end (a `time::every` refresh) | normal: `settle` does not advance time, so it still settles; `advance` fires the timer at each interval |
| a task that yields forever | `HarnessError::NeverIdle` after 100,000 turns, naming the busiest task |
| a wait hits its virtual timeout | the caller's timeout error (assertions or actions), with pending tasks listed, foreign wakes first |
| a blocking job that never returns, or waits for another blocking job | `Hung { cause: BlockingWork }` after the no-progress window, naming `spawn_blocking` and the two supported patterns |
| an `expect` that never passes while declared external sources keep delivering | `Hung { cause: ExternalSources }` after the no-progress window, naming the sources |
| app code that never returns | the "harness aborted" report and a process abort |
| `window::run` | `UnsupportedAction` warning; the closure never runs |
| pointing at a tooltip with a non-zero delay | the pointer is moved off it after the action; asserting the tooltip appears is refused, pointing at upstream.md's `clock` |
| real network or a socket in a task | runs, but tokio treats an I/O wait as idle and auto-advances, so the app's own timeouts fire at once. Tests should route the task or fake the service ([effects.md](effects.md)) |
| window resized to zero | allowed through `force_size`; winit skips drawing a zero-sized surface (`lib.rs:785`), and the harness does the same and reports the window as not visible to actions |
| two harnesses in one test | each has its own runtime and clock; they share the process-wide font system |
| `Program::scale_factor` changes in `update` | picked up after the update and the window relayouts, as winit does |

## Tests

Unit tests, no renderer and no iced program:

- `Scheduler::next_deadline` over hand-built windows: `NextFrame` lands on the next frame boundary from the epoch, a virtual `At(t)` lands at `t` as a widget timer, a pre-epoch `At(t)` lands on the next frame whatever its value, `Wait` contributes nothing, the minimum across windows wins.
- Redraw kinds: a widget timer redraw that produces no message is not broadcast and does not move `generation()`; one that produces a message does.
- The tooltip rule: after a settled turn, a trigger under the resting pointer with its overlay closed gets `CursorLeft`; one with its overlay open does not. The check runs after a turn with no pointer action too.
- The window state machine as a pure reducer over `window::Action` values: open then close emits `Opened` and `Closed`; resize clamps to min and max and refuses non-resizable windows; closing the last window of an application sets exit, of a daemon does not; focus moves on open and on `GainFocus`; operations visit windows in `Id` order.
- The settled test over a fake task set: a round with a poll is not settled; counted blocking work is not settled; an unchanged alive-task count over two quiet rounds is.
- Blocking count: a task calls `spawn_blocking` and the count is non-zero when `spawn_blocking` returns, checked synchronously in the same poll; two queued jobs keep it at one until the second finishes; it is zero after `on_thread_stop`.
- The hang detector with `MockRealClock`: a call that makes steady progress for 600 s of fake real time does not trip it, matching testing.md; 120 s with no progress returns `Hung`; deliveries from a declared external source do not reset it; `NeverIdle` fires at the turn bound with the clock untouched.
- A blocking job that waits on a channel fed by a later blocking job gives `Hung { cause: BlockingWork }`, with `spawn_blocking` named in the message; the same pattern with the worker on the app's own thread, declared as an external source, passes.
- The external-source ceiling with `MockRealClock`: a wait whose source delivers every fake second, each delivery causing a message and a finished task, ends at exactly `hang_after` after the wait began.
- `Instrumented`: a panic inside a poll becomes `TaskPanicked`; a wake from a spawned and joined `std::thread` is recorded as a foreign-wake diagnostic and the step still passes; a wake from inside the runtime is not recorded.
- The backend check maps `type_name` strings for tokio, `iced_futures::backend::native::smol::Executor`, thread-pool and null to the right result.
- `MessageRecord` keeps the value and its `Debug` text, with origin and frame. `Messages` derived on a generic four-variant enum with one `#[messages(nested)]` child gives `variants()` in declaration order with the child's paths flattened, and the right `variant()` for each value.
- `Error`: every wrapped error converts with `From`; `io::Error` and `serde_json::Error` convert with `?`; `Error::other` wraps an app error and keeps its source; `Debug` prints the report.
- `VirtualInstant`'s `Debug` prints `@+1.250s` for 1.25 s after boot, the same in two harnesses started at different real times.
- `EnvOverrides::from_env` over a fake environment: each documented variable parses into its type; an unparseable value gives `ConfigError::Invalid` naming the variable and the accepted forms; an undocumented `ICEDWRIGHT_` variable gives a warning, not an override.
- `ScaleFactor::new` rejects zero, negatives and NaN; `Logical * ScaleFactor` rounds physical sizes the way winit does.
- `wait_for_external` against a fake source delivered from a joined thread returns `Delivered` with the clock unchanged.

Compile-fail tests live in `crates/icedwright/tests/compile_fail/*.rs` with their `.stderr`, run by the crate's single `compile_fail` test target on the pinned toolchain ([testing.md](testing.md)), plus the `icedwright-types` cases in that crate's own directory:

- `std_instant_as_virtual.rs`: passing `std::time::Instant::now()` to `advance_to` fails.
- `no_virtual_now.rs` (in `icedwright-types`): `VirtualInstant::now()` does not exist, and neither does a public constructor.
- `logical_physical_mix.rs` (in `icedwright-types`): adding a `Logical` to a `Physical` fails, and so does passing `Physical<Size>` to `resize`.
- `raw_scale_factor.rs`: `set_scale_factor(2.0)` with a bare `f32` fails.
- `opaque_program.rs`: a helper returning `Harness<impl iced::Program<State = S, Message = M>>` and calling `settle` fails; the same with `impl TestProgram` is in the passing tests.
- `message_not_clone.rs`: `Harness::new` on a program whose message is not `Clone` fails with E0277 on `TestProgram`.
- `coverage_without_derive.rs`: `h.coverage()` on a message type without `Messages` fails.
- `messages_on_struct.rs` (in `icedwright-probe-macros`): `#[derive(Messages)]` on a struct fails with the derive's own message.
- `config_wrong_program.rs`: a `HarnessConfig<A>` passed to `Harness::with_config` for program `B` fails.
- `unused_must_use.rs`, compiled with `#![deny(unused_must_use)]`: dropping a `Harness`, a `HarnessBuilder`, a `HarnessConfig` method's result, a `WindowRef` or an `ExternalWait` without using it fails.

End-to-end tests drive the apps in `examples/` through each app's `common::harness()` ([testing.md](testing.md) owns the catalogue and the list of milestone tags). Each carries, in brackets, the milestone of the latest feature it uses; untagged tests are Core:

- `counter`: boot shows the initial value; a button click runs `update` and the next `tree()` shows the new value; `dispatch` of a message does the same; `state()` matches; `messages()` holds the typed message.
- `motion`: `time::every(1 s)` ticks three times after `advance(3 s)` and none after `settle`; the sliding panel is at the same position after `advance(150 ms)` in twenty fresh harnesses in one test (frame hash equal); the toast leaves at exactly 4 s, not 3.99; the spinner keeps `advance` stepping frames and `settle` returns at once.
- `notes`: the 500 ms save debounce fires after `advance(500 ms)` and not after 499 ms; the draft restored at boot appears before the first frame; with the editor focused and a frame subscription running, `advance(3 s)` in twenty harnesses gives equal message logs, which pins the caret rule.
- `blocking`: the two `spawn_blocking` reads and the `tokio::fs` read are all done when `settle` returns, and their results appear in spawn order in twenty fresh harnesses.
- `windows` [Tasks, fakes and iced-cube]: `wait_for_window` finds Preferences by title, handles scoped to it work, closing it returns focus to the main window, closing the main window exits only when it is the last; `resize` mid-test reflows the responsive layout.
- `windows` [Visual snapshots and the matrix]: `set_scale_factor(ScaleFactor::TWO)` doubles the physical size of `render` and leaves logical bounds unchanged; `set_system_theme(Dark)` changes the window whose `theme` returns `None` and not the one that returns `Some`.
- `widget-zoo`: hovering its zero-delay `tooltip` opens it in twenty fresh harnesses with no deadline recorded.
- `leaky`, its own Cargo workspace under `examples/leaky` because building it in the main workspace would unify iced's `tokio` feature in: built with iced's `smol` feature, `build` returns `NonTokioTimeBackend`. With `tokio` and its thread-fed channel, the test starts and joins the thread before the step, and the step passes with a foreign-wake diagnostic naming the task.
- `leaky`'s 500 ms tooltip: clicking its button and hovering it both leave the pointer moved off the trigger, the tooltip never opens, and asserting that it appears is refused with the `clock` message, in every run.
- `leaky`'s 500 ms tooltip arriving under a resting pointer: a dispatched message relayouts so the trigger moves under the pointer with no pointer action; the turn ends with `CursorLeft`, and in twenty runs under `cargo xtask burn` the tooltip is never in the tree.
- `leaky` [Tasks, fakes and iced-cube]: the thread-fed channel declared as an external source, with a condition that never holds and a source whose every delivery produces a message and a finished task, fails with `Hung { cause: ExternalSources }` at the 1 s `hang_after` ceiling counted from the start of the wait, and does not run for ever.
- Hang detector: `leaky`'s `update` that blocks on a channel runs as a child process with `ICEDWRIGHT_WATCHDOG=1s`; the parent waits for the child to exit (timeout 30 s) and asserts the abort status and the "harness aborted" report.

## Docs

Pages from docs-site.md's navigation:

- "How it works": the harness, the turn, settled, virtual time.
- "Time": virtual time, frames, `advance`, the three kinds of redraw, the probe clock, the clippy fragment, and what icedwright cannot intercept.
- "Running in CI": the hang detector, fonts, nextest and `cargo test`.
- "Coming from iced_test": the before and after above, from compiled code in `examples/notes`.
- Reference "Harness": `TestProgram`, `Harness`, `HarnessBuilder`, `HarnessConfig`, `WindowRef`, windows, sizes, scale factors and themes, the time and unit types.
- Reference "Errors": `Error`, `HarnessError` and every diagnostic, generated.
- Reference "Environment variables": generated from the table above.

## Interfaces

What this part provides:

- `TestProgram`, `Harness<P: TestProgram>` and `HarnessConfig<P>`, always written with the parameter.
- `icedwright::Error` (implementing `std::error::Error`, `From` for every part's error, `std::io::Error` and `serde_json::Error`, and `Error::other`), `HarnessError`, `HangCause` and `icedwright::Result<T = (), E = Error>`.
- In `icedwright-types`: `VirtualInstant`, `VirtualDuration`, `Logical`, `Physical`, `ScaleFactor` (with `ONE`, `X1_25`, `X1_5`, `TWO`, `THREE` and a `const fn new`, which beyond.md's matrix uses), the `iced` feature with the `From` conversions, and the `Messages` trait in its function form with `VariantPath`. `icedwright` re-exports them under `time` and `units`.
- `MessageRecord<M>` and `MessageOrigin`. tooling.md's serialised form is `TraceMessage`, holding only the `Debug` text.
- `locate<R: RoleKind>(impl IntoLocator<R>)` and the `get_by_*` constructors returning `Handle<'_, P, R>`.
- `StepObserver<P>`, in `HarnessConfig::observers`, with callbacks for input events and statuses, messages with their origin, actions performed, task lifecycle ([effects.md](effects.md)), settle points, rendered frames and diagnostics.
- `Diagnostic { severity, kind, at: VirtualInstant, step: u64 }`, `advance_until` returning `icedwright_check::Waited<VirtualInstant>`, `wait_for_external() -> ExternalWait`, the fixed real-time ceiling for waits on external sources, `WakeUp`, `RealDeadline`, `Clock`, `MessageCoverage<M>` and `Harness::coverage()`.
- `render_with(window, &RenderOptions)`, `send_to_widgets` and `variant()` for [snapshots.md](snapshots.md); `render(window)` is `render_with` with default options. Both return `Frame`.
- `tree() -> Arc<SemanticTree>`.
- `ConfigError`, `EnvOverrides` and the environment variable table.

What this part assumes:

- [semantics.md](semantics.md): `RoleKind`, `RoleType`, `AnyRole`, the capability table, `icedwright_semantics::collect(ui, renderer, window) -> SemanticTree`, and `HitProbe` in the probe under `semantics`.
- [effects.md](effects.md): the `Instrumented` task record, `TaskRules<P>`, `ExternalSource`, `FakeClipboard`, `Platform`, `TaskId<N>`, `UntypedTaskId` and `TaskState`.
- `icedwright-probe`: `time::{now, system_now, real_timer}` in every feature set, the hidden `time::install` under `control`, and the `Messages` derive re-exported from `icedwright-probe-macros`.
- [assertions.md](assertions.md): `expect(handle)`, the harness expectation methods, `icedwright_check::{CheckError, Waited}`, and "idle until the deadline" from `Waited::idle_since`.
- [snapshots.md](snapshots.md): `Frame`, `RenderOptions { theme, scale, caret, outline }`, `Variant`, and the font rules.
- [actions.md](actions.md): the geometric click rule, the multi-click refusal, the `CursorLeft` sent after every settled turn to a tooltip trigger under the resting pointer whose overlay is not open, and the delayed-tooltip refusal.
- [beyond.md](beyond.md): `TempDir`, and a test macro that applies `Environment` to a `HarnessConfig<P>` or `HarnessBuilder<P>` and calls `h.finish()`.
- [tooling.md](tooling.md): `TraceConfig` and `TraceMessage`.
- [upstream.md](upstream.md): `clock`, `cube-feature` and `cube-click-clock`.

## Open questions

- How far ahead should the virtual epoch start? One day keeps real and virtual instants apart for any test run shorter than a day, and caret arithmetic in `text_input` stays in range. Recommendation: one day, as a constant, not configurable.
- Should `settle` deliver `NextFrame` redraws until animations stop? That would make `settle` advance time, which breaks the rule that only waits move the clock. Recommendation: no; one frame per change at the current instant, and animations move only under `advance` or a wait.
- Should the harness draw every frame, as winit does, or only on demand? A widget that panics in `draw` would only be caught on demand. Recommendation: on demand, with `Draw::EveryFrame` in the `motion` and `windows` example tests.
- Should the probe clock hook be per thread or per process? Per process with a per-thread answer works today because tokio's `Instant::now()` reads the calling thread's runtime. Recommendation: keep it, and ask for a per-thread hook in upstream.md's `clock` so parallel tests cannot see each other's clocks.

## As built

The first implementation departs from the text above in these places, each for the reason given:

- An app's `program()` does not have to name its renderer. `iced::application` returns `Application<impl Program<State, Message, Theme>>`, which hides the renderer, so `Renderer = iced::Renderer` in the return type does not compile; but `iced_program::Program` already bounds its renderer by `iced_program::Renderer`, which includes `Headless`, so the opaque type satisfies `TestProgram` as it is. `TestProgram` also asks for `Theme: 'static` and `Renderer: 'static`, which every real program meets and which the probe root needs to build an `Element`.
- The task an `update` returns is spawned, not polled once inline with a no-op waker. Every public step settles before returning, so the actions it performs at once (a focus operation, say) still apply before the next step; only events inside one `send` batch could tell the difference.
- A frame delivered because state changed at an instant that already had a broadcast frame still reaches the widgets, but is not broadcast to subscriptions again. Without this, an app that answers `window::frames()` with a state change would loop at one instant and never settle.
- `Waited` is `icedwright_check::Waited`, which also carries `ceiling_reached`. `advance_until` fails with `Hung { cause: ExternalSources }` at the ceiling; `Harness::wait(deadline)`, one wait for `icedwright_check::Driver::wait`, never blocks on sources, so it takes no `began`; `Harness::wait_external(began)` reports `ceiling_reached` instead. `real_now()` reads the injected real clock for `began`.
- For actions: `send_probed(window, events) -> Probed` returns the tree and the per-layer cursor readings (`LayerCursors`, from the probe root's `LayerCursor` reports) recorded in the interface that handled the events; `layer_cursors(window)` and `previous_tree()` are there too. `Handle` keeps `harness`, `locator` and `window` crate-visible, with `resolve`, `count` and the `Scope` methods.
- The delayed-tooltip rule works from the semantic tree: a node under the resting pointer, or an ancestor, with a known `tooltip` whose text is not shown by any overlay node is treated as delayed. iced's own `tooltip` reports nothing through `operate`, so a trigger is only known when it is annotated (iced-cube's components and `semantic(..).tooltip(..)` do this).
- The hang detector runs on the injected `RealClock` wherever the harness blocks: blocking work, in-flight external one-shots and waits on declared sources, rechecking every 50 ms.
- The watchdog (`src/watchdog.rs`) does not watch a "last progress" stamp. Each call into app code (`boot`, `update`, the `view` and interface build, and each runtime round, which polls the app's tasks) registers itself with the process-wide watchdog and deregisters when it returns or unwinds, so only app code is ever measured; harness waits are already bounded by the hang detector, which returns `Hung` on the test thread. The watchdog thread waits on a condition variable for the earliest deadline or a change, never on a fixed delay, and past the budget prints the report (test, step as the test's source line, app call, the message being applied, every live task) and calls the abort hook, `std::process::abort()` in a test process. `Watchdog::new(clock, abort)` takes both injected, and the unit tests drive `poll()` with a hand-moved clock, never the thread. The budget is `ICEDWRIGHT_WATCHDOG`, else 120 s; a harness's own `hang_after` does not shorten it, because tests give the hang detector a fake clock and a one-second window that the real-time watchdog must not inherit, but `HangAfter::Off` in the configuration turns it off. The end-to-end test runs its test binary again as a child with `ICEDWRIGHT_WATCHDOG=1s` and an `update` blocked on a channel nobody sends on, and waits up to 30 s for the abort.
- `StepObserver<P>` (`src/observer.rs`) has empty default methods for `step_started`, `event` (with its status), `message`, `task` (a `TaskChange` from one `TaskState` to another, found by comparing task states after each turn), `settled`, `frame` (every render, including trace and snapshot frames), `diagnostic` and `step_ended` (a `StepRecord` with the `StepKind`, location, instants and error). Observers are added with `.observer(..)` before boot, so boot's own settle is observed, run on the test thread in the order given, and need not be `Send`. The trace recorder stays a separate value inside the harness rather than an observer, because it needs to render frames and read the tree, which a callback cannot do without a handle on the harness. Only the outermost step is reported.
- Headed mode's harness side lives in `src/headed.rs`; tooling.md's As built describes it.
- The headed end-to-end tests once hung CI for the whole job timeout. GitHub Actions sets `CI`, which turned headed mode off even though the tests named their own stand-in socket, so the harness never connected; the stand-in thread sat in `accept` and the test sat in `join` for ever. Neither wait belongs to the harness, so the hang detector and watchdog could not see them. `CI` now turns off only headed mode that would reach for studio's default socket, the stand-in is released by an empty connection once the harness has dropped so a harness that never connected fails on the missing hello, and the harness's own waits on studio for a step are bounded by the hang window (tooling.md). nextest's default profile kills any test still running after five minutes, for waits nothing else bounds. The tests also no longer depend on the environment: the socket falls back to `/tmp` when `TMPDIR` would pass the 108-byte Unix socket path limit, and the slow-motion comparison finds its traces wherever `ICEDWRIGHT_OUT_DIR` or `ICEDWRIGHT_TRACE_DIR` sends them.
- Traces are kept as plain values and handed to `TraceWriter` only when one is written. Every mode renders and keeps a frame for every step the same way (a step whose window did not change reuses the frame before it, so nothing is drawn twice), which is what tooling.md asks for and what a failing trace needs to be stepped through; `on-failure` and `always` record identical traces. Frames stay raw while the test runs, so a passing test never encodes one, until the raw bytes pass the trace's size cap; then the oldest are encoded to PNG, which bounds memory and, since encoding is pure, never changes the trace. A test counts as failed when it is panicking or its last traced step returned an error. A relative output directory under `target/` is resolved against the target directory the test binary was built into, read from the binary's path in both cargo's original layout and the newer build directory layout, so `CARGO_TARGET_DIR` is honoured whatever directory cargo runs the test from. Messages from `dispatch` or the boot task are recorded with task ordinal 0, since the trace format has no origin for them.
- `HarnessConfig` has no `fonts` or `renderer` fields yet; `system_fonts` is snapshots.md's opt-in, and `observers`, `headed`, `slow_mo`, `headed_socket` and `headed_link` are tooling.md's. It has `variant`, set with `.variant(Variant)`, which also writes the system theme, size and scale factor; `Harness::variant()` reads it back. `render_with` and `RenderOptions` live in `icedwright::snapshot`. `fonts::ensure_loaded()` runs at the top of `with_config`, and fonts in `Settings::fonts` and `LoadFont` actions go through snapshots.md's rules: a font outside the bundled set fails `build`, or the step that ran the task, with `FontsNeedProcessPerTest` unless nextest runs a process per test, and a second harness in one test with another set fails with `FontSetChanged`.
- `render` delivers a `RedrawRequested` at the virtual instant before drawing, as `Simulator::snapshot` does, because `button` and `text_input` choose their status on a redraw and draw as disabled on a fresh widget without one. Messages from that redraw are dropped.
- For audits: `cursor(window)` returns the window's `mouse::Cursor`, and `tree_window(window)` and `window_of(WindowId)` map between iced window ids and the tree's.
- `WindowRef::info` and `requests` return `Result`, since the window can close while a test holds its id. `HarnessError` also has `NoWindow`, `Renderer`, `NotResizable`, `UnknownTask`, `RejectedPayload` and `HeldAtEnd`, and `NeverIdle` names the turn bound. `Error` has `Check(CheckError)`; the action, snapshot and expectation variants arrive with those parts.
- `EnvOverrides::from_env()` parses the process environment once and returns `&'static EnvOverrides`; `EnvOverrides::from_vars` is the testable form. Unknown `ICEDWRIGHT_` variables become `UnknownVariable` diagnostics.
- The `tokio_unstable` paths (seeding the runtime RNG, `on_before_task_poll`) are not used.
- `wait_once` never blocks on external sources. tokio keeps its timer queue private, so the harness cannot know whether the app has a `tokio::time::sleep` or an `iced::time::every` armed; blocking whenever no frame or widget timer was due starved those timers until the ceiling. `advance_until` and the `Driver` wait now advance virtual time as they do without sources, and only at the deadline, with the condition still false and a source live, block on the source with the clock still. Deliveries from a declared subscription source are held until then (effects.md, "As built"), so the instant they land at does not depend on the sending thread. `Harness::wait` reports the live sources in `Waited::external` and never blocks on them; `Harness::wait_external(began)` is the block, with the ceiling reported as `ceiling_reached`.
- The probe's wall clock is kept per runtime, keyed by `tokio::runtime::Id`, so `system_now()` reads the virtual wall clock on every thread the harness's runtime owns, including its blocking thread, and two live harnesses on one thread each keep their own whatever order they drop in. Code outside any runtime, such as the test body, reads the most recently built live harness on its thread. `Harness::wall_clock` reads its own start.
- A widget timer asked for while handling a redraw lasts only until the next redraw, which replaces it with whatever the widgets ask for then; one asked for while handling input is kept until it falls due, as before. iced keeps a window's last `redraw_at` until it fires (`iced_winit-0.14.1/src/window.rs:200` to `208`), and the harness used to do the same, which let the determinism check catch a flake in `todo`'s audit test: a field focused by `fill` asks for its caret blink on every redraw at `now + (500 - (now - updated_at) % 500)` ms, with `updated_at` from the real clock, and when a click elsewhere unfocused it the last request stayed behind. Every later action saw a widget timer pending, so its stability check (`animating` in `actions/engine.rs`) waited a frame, until virtual time passed that instant; how many clicks took the extra frame therefore depended on the caret's real-clock phase. A widget that still wants a timer asks again on every redraw (the caret, `sensor`, iced-cube's tappable, context menu and select list all do), so dropping a redraw's timer at the next redraw loses nothing, and a timer whose widget has stopped asking can no longer hold a decision open. `a_widget_timer_ends_when_its_widget_stops_asking_whatever_its_instant` pins it with three injected offsets.
- A widget timer of a window that is already waiting for a frame is delivered on that frame, not at its own instant. Anything that advances on every redraw splits a step at each one: `scrollable`'s autoscroll scrolls and emits `on_scroll` on every redraw (`scrollable.rs:1004` to `1078`), so a timer redraw between frames, whose instant can come from the real clock, added a message and moved the offsets by float rounding. A window with no frame pending, such as one with only a blinking caret, still gets its timers at their instants. A timer at or before the current instant is delivered on the next frame boundary, as iced draws a redraw due in the past as soon as it can; delivered at once, a widget that asks for a redraw at the instant it was drawn would spin with the clock still and never settle (`a_widget_asking_for_a_redraw_at_its_own_instant_waits_for_the_next_frame`). `a_widget_timer_between_frames_never_splits_an_autoscroll_step` autoscrolls beside a widget that asks for a timer on every pointer move, at three injected phases, and expects identical messages.
- No turn and no runtime round starts while blocking work is in flight. tokio's `on_thread_start` gate covers only a new thread, and a job queued behind another runs on the same thread without it, so each turn, and each round after `update` and `view`, first waits for the blocking count to reach zero under the hang detector. Dropping a harness waits the same way before shutting the runtime down, and prints the hang if a job never finishes, so no job runs on into the next test.
- The `on_thread_start` gate is closed by default and open only while the harness waits for the blocking count to reach zero (before each turn, after the turn's app calls and before its round, while waiting on owned work, on drop), and during `Harness::block_on` and a fixture's `RuntimeRef::block_on`, whose futures may await their own blocking work. A gate that opened only outside rounds let a `spawn_blocking` made directly in `update` start at once and run beside the turn's later `update` and `view` calls; now it waits for the drain after them (`blocking_work_started_by_update_waits_for_the_turns_app_calls`). The bare runtime of a test with no `app` has nothing to drain it, so its gate is always open.
