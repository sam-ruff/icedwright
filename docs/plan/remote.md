# Remote: driving a real running binary

An app built with `icedwright-probe`'s `remote` feature and started with `ICEDWRIGHT_REMOTE` set opens a Unix socket under `$XDG_RUNTIME_DIR/icedwright/`, and `icedwright-remote` drives it through that socket with the same locators, actions and `expect` as the harness. iced 0.14 gives an outside process no way in: the winit shell's `Proxy` only carries runtime `Action`s (`iced_runtime-0.14.0/src/lib.rs:35`), and none of them delivers an input event. So the probe wraps the app's `Program` and puts a root widget around every window's view; the root widget delivers synthetic events to the app's widgets, and runtime tasks iced already has (`task::widget` and `window::screenshot`) collect the semantic tree and the pixels. But one class of input cannot be reached this way: key presses the app listens to through a subscription, such as `keyboard::listen` or iced-cube's `keys::subscription()`. Those need a small upstream change to `iced_winit`, listed in [upstream.md](upstream.md), and until it lands, the fallbacks described below. Windows is not supported yet: the transport sits behind a trait, Unix sockets come first, and named pipes follow in a later milestone. `icedwright-mcp` puts the same client behind an MCP server so an agent can use a running app the way Playwright MCP uses a browser.

## Crates

| Crate | Holds | Depends on |
|---|---|---|
| `icedwright-types` | shared types, not defined here: `Role`, role markers and capabilities, units, geometry, virtual time, `Frame`, the chord grammar | nothing, optional `serde` |
| `icedwright-protocol` | the `Request` trait and one type per request, `Notification`, `WireEvent`, `Guard`, `TaskChange`, `PROTOCOL`, the types a live app sends out (`RawTree` and its nodes, `RawWindowInfo`) using `icedwright-types` geometry, the frame header and `ProtocolError` | `icedwright-types` with `serde`, serde, `thiserror` |
| `icedwright-check` | the pure functions over a tree and a frame: actionability, assertion evaluation, `retry` and its `Driver`, chords, `Gesture` | `icedwright-semantics`, `icedwright-locator` |
| `icedwright-probe` with `remote` | the endpoint, `Root`, `dispatch` | `icedwright-protocol`, `serde_json`, `iced_program`, `iced_winit`, `rustix`, `futures` |
| `icedwright-remote` | `RemoteApp`, `AsyncRemoteApp`, the client transport, and `HarnessConnection` behind a `harness` feature | `icedwright-protocol`, `icedwright-check`, `icedwright-semantics`, `icedwright-locator`, `serde_json`, tokio |
| `icedwright-mcp` | the MCP server | `icedwright-remote` |

`icedwright-remote` and `icedwright-mcp` never link the harness. Only `HarnessConnection`, used in studio's and MCP's own tests, needs `icedwright`, and it is off unless a dev-dependency turns on `icedwright-remote/harness`.

## Public API

### In the app

```rust
// icedwright_probe::remote, behind the "remote" feature, Unix only for now
pub fn run<P>(program: P) -> Result<(), iced_winit::Error>
where
    P: iced_program::Program + 'static,
    P::Theme: iced_core::theme::Base;

pub fn attach<P: iced_program::Program>(program: P) -> Remote<P>;

pub struct Remote<P> { /* the app's program and the endpoint config */ }

impl<P: iced_program::Program> iced_program::Program for Remote<P> {
    type State = RemoteState<P::State>;
    type Message = Wrapped<P::Message>;
    type Theme = P::Theme;
    type Renderer = P::Renderer;
    type Executor = P::Executor;
    // boot, update, view, subscription wrap the app's; title, theme, style,
    // scale_factor, settings and window pass through; presets are empty.
}

pub enum Wrapped<M> {
    App(M),
    Probe(ProbeMessage),
}

/// For apps that cannot use `attach`: three calls instead of one.
pub struct Probe { /* endpoint state */ }

impl Probe {
    pub fn from_env() -> Option<Self>;
    pub fn subscription(&self) -> Subscription<ProbeMessage>;
    pub fn update(&mut self, message: ProbeMessage) -> Task<ProbeMessage>;
    pub fn root<'a, M: 'a, Theme: 'a, R: iced_core::Renderer + 'a>(
        &'a self,
        window: window::Id,
        content: impl Into<Element<'a, M, Theme, R>>,
        on_probe: fn(ProbeMessage) -> M,
    ) -> Element<'a, M, Theme, R>;
}
```

`run` exists so the app does not need its own `iced_winit` dependency at the version iced resolved. Opting in takes a feature and a few lines in `main`:

```toml
[features]
remote = ["icedwright-probe/remote"]
```

```rust
fn main() -> iced::Result {
    let app = iced::application(App::new, App::update, App::view)
        .title(App::title)
        .subscription(App::subscription);
    #[cfg(feature = "remote")]
    return icedwright_probe::remote::run(app).map_err(iced::Error::from);
    #[cfg(not(feature = "remote"))]
    app.run()
}
```

This works because `iced::Application<P>` implements `Program` (`iced-0.14.0/src/application.rs:459`), `Application::run` only adds devtools or the tester on top of `iced_winit::run` (`application.rs:186` to `215`), and `iced::Error` converts from the shell's error (`iced-0.14.0/src/error.rs:21`). Fonts and window settings travel through `Program::settings` and `Program::window`, which `Remote` passes through. With the feature off, none of `icedwright_probe::remote` is compiled. As the README sets out, `remote` turns on the probe's `semantics` and `control` features and adds the IPC dependencies above, all pure Rust and pinned to the workspace's iced 0.14. The OS keyboard fallback is a separate feature, `os-keyboard`, so `remote` alone pulls in no D-Bus code.

On a target without Unix sockets, `remote` is a `compile_error!` saying the Windows transport is planned and naming the roadmap milestone, so a Windows build fails clearly instead of silently opening nothing. The Windows CI job builds the probe without `remote` and says why ([ci-release.md](ci-release.md)). The client side builds there: `UnixTransport` and the Unix launcher are behind `cfg(unix)`, `launch` and `connect` return `RemoteError::Unsupported { what }` naming the named-pipe milestone, and a `Launched` app cannot be built, so `icedwright-remote`, `icedwright-mcp` and studio run their unit tests against the mocked transport.

Adding the feature changes the app's own `Cargo.toml` and `main`. That is a production change the app's owner decides on; the "Driving a running app" guide says so and keeps the change to these lines.

### In a test or tool

```rust
// icedwright_remote
/// Synchronous, like `Harness`: each call blocks on the client's own
/// current-thread tokio runtime, and building one inside a runtime is refused.
pub struct RemoteApp { /* AsyncRemoteApp plus its runtime */ }

impl RemoteApp {
    pub fn launch(command: std::process::Command, config: RemoteConfig) -> Result<Self, RemoteError>;
    pub fn connect(socket: &Path, config: RemoteConfig) -> Result<Self, RemoteError>;
    pub fn with_connection(connection: Box<dyn Connection>, config: RemoteConfig) -> Self;

    // The same shapes as Harness, returning RemoteHandle where Harness returns Handle.
    pub fn get_by_role<R: RoleType>(&mut self, role: R) -> RemoteHandle<'_, R>;
    pub fn get_by_text(&mut self, text: impl Into<TextMatch>) -> RemoteHandle<'_>;
    pub fn get_by_label(&mut self, label: impl Into<TextMatch>) -> RemoteHandle<'_>;
    pub fn get_by_test_id(&mut self, id: impl IntoTestId<'_>) -> RemoteHandle<'_>;
    pub fn locate<R: RoleKind>(&mut self, locator: impl IntoLocator<R>) -> RemoteHandle<'_, R>;

    pub fn keyboard(&mut self) -> RemoteKeyboard<'_>;   // press(Chord), type_text(&str)
    pub fn settle(&mut self) -> Result;
    pub fn tree(&mut self) -> Result<&SemanticTree>;
    pub fn render(&mut self, window: WindowOrdinal) -> Result<Frame>;
    pub fn windows(&mut self) -> Result<Vec<RawWindowInfo>>;
    pub fn tasks(&mut self) -> RemoteTasks<'_>;
    pub fn close(self) -> Result<ExitStatus>;
}

/// A `Locator` bound to a connection, as `Handle<'h, P, R>` is bound to a harness.
#[must_use = "a handle does nothing until it is acted on or passed to expect"]
pub struct RemoteHandle<'c, R: RoleKind = AnyRole> { /* &'c mut AsyncRemoteApp, Locator<R> */ }

// Scoping comes from the shared `Scope` trait in the prelude (name, get_by_role, filter, nth,
// and `into_role` gated `where Self::Role: Untyped`, checked when the handle resolves), implemented
// for Locator, Handle and RemoteHandle, so the builder methods are written once.
impl<'c, R: RoleKind> Scope for RemoteHandle<'c, R> { type Role = R; type With<R2: RoleKind> = RemoteHandle<'c, R2>; /* map */ }

impl<'c, R: RoleKind> RemoteHandle<'c, R> {
    // every role; actions take &mut self, so one handle can act twice
    pub fn click(&mut self) -> Result<ActionReport>;
    pub fn hover(&mut self) -> Result<ActionReport>;
    pub fn focus(&mut self) -> Result<ActionReport>;
    pub fn drag_to<A: RoleKind>(&mut self, target: impl IntoLocator<A>) -> Result<ActionReport>;
    pub fn render(&mut self) -> Result<Frame>;

    // gated by semantics.md's capability table, with method-level where clauses,
    // so misuse is E0277 on the capability trait and shows its on_unimplemented message
    pub fn fill(&mut self, text: &str) -> Result<ActionReport> where R: Editable;
    pub fn check(&mut self) -> Result<ActionReport> where R: Checkable;
    pub fn uncheck(&mut self) -> Result<ActionReport> where R: Checkable;
    pub fn select_option(&mut self, option: impl Into<TextMatch>) -> Result<ActionReport> where R: Selectable;
    pub fn expand(&mut self) -> Result<ActionReport> where R: Expandable;
    pub fn collapse(&mut self) -> Result<ActionReport> where R: Expandable;
    pub fn set_value(&mut self, value: f64) -> Result<ActionReport> where R: RangeValue;
}

impl<'c> RemoteTasks<'c> {
    // effects.md's shapes, so recorder output moves between harness and remote unchanged
    pub fn hold<N: TaskName>(&mut self) -> Result<RuleId>;
    pub fn remove(&mut self, rule: RuleId) -> Result;
    pub fn next<N: TaskName>(&mut self) -> Result<TaskId<N>>;
    pub fn release_task<N: TaskName>(&mut self, id: TaskId<N>) -> Result;
    /// Only for outputs that can cross the wire.
    pub fn resolve_task<N: TaskName>(&mut self, id: TaskId<N>, output: N::Output) -> Result
    where
        N::Output: Serialize + DeserializeOwned;
    pub fn fail_task<N: Fallible>(&mut self, id: TaskId<N>, error: N::Err) -> Result
    where
        N::Err: Serialize + DeserializeOwned;
}

/// This crate's own `expect`, over `icedwright-check`'s pure evaluation and retry policy.
/// Matchers return `Result<(), RemoteError>`; capability-gated matchers use the same table.
pub fn expect<R: RoleKind>(subject: RemoteHandle<'_, R>) -> RemoteExpect<'_, R>;

/// One error type for the crate. With the `icedwright` feature on, it converts into
/// `icedwright::Error` through `From`, so mixed tests use one `?`.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum RemoteError {
    #[error(transparent)] Check(#[from] icedwright_check::CheckError),
    #[error(transparent)] Protocol(#[from] icedwright_protocol::ProtocolError),
    #[error(transparent)] Io(#[from] std::io::Error),
    #[error(transparent)] Json(#[from] serde_json::Error),
    #[error("the app exited with {status}")] AppExited { status: ExitStatus, stderr_tail: String },
    #[error("the app made no progress for {idle:?} (last generation {generation:?})")] NoProgress { idle: Duration, generation: Generation },
    #[error("window not ready: {reason}")] NotReady { reason: String },
    #[error("another client is driving window {window:?}")] Busy { window: WindowOrdinal },
    #[error("the endpoint did not accept within {waited:?} at {socket}")] NotListening { socket: PathBuf, waited: Duration, stderr_tail: String },
    #[error(transparent)] Other(Box<dyn std::error::Error + Send + Sync>),
}

impl RemoteError {
    pub fn other(error: impl std::error::Error + Send + Sync + 'static) -> Self;
}

pub type Result<T = (), E = RemoteError> = std::result::Result<T, E>;

// Re-exported so a crate depending only on icedwright-remote can write them:
pub use crate::macros::{sel, chord};   // declarative wrappers passing $crate to icedwright-macros

// The prelude carries `expect` only while the `icedwright` feature is off. A test that also
// globs `icedwright::prelude::*` would otherwise get E0659 on a bare `expect`; such mixed
// tests call `icedwright_remote::expect(..)` by path.

/// The async core, used by icedwright-mcp and studio, which already run in a runtime.
pub struct AsyncRemoteApp { /* Box<dyn Connection>, latest tree, config */ }

/// What the MCP handlers take, so they can be tested against a mock.
#[cfg_attr(test, mockall::automock)]
pub trait RemoteClient: Send + Sync {
    fn snapshot(&self, app: AppId) -> BoxFuture<'static, Result<SemanticTree, RemoteError>>;
    fn act(&self, app: AppId, locator: Locator, action: RemoteAction) -> BoxFuture<'static, Result<ActionReport, RemoteError>>;
    fn expect(&self, app: AppId, locator: Locator, assertion: Assertion) -> BoxFuture<'static, Result<(), RemoteError>>;
    fn render(&self, app: AppId, node: Option<Locator>) -> BoxFuture<'static, Result<Frame, RemoteError>>;
    // launch, attach, close, wait_for
}

/// A builder with typed fields; `from_env` overrides only `ICEDWRIGHT_REMOTE_TIMEOUT`.
#[must_use]
#[derive(Debug, Clone)]
pub struct RemoteConfig { /* private fields */ }

impl RemoteConfig {
    pub fn timeout(self, per_call: Duration) -> Self;        // actions and expect, default 30 s, condition-based
    pub fn launch_timeout(self, until_accepting: Duration) -> Self; // default 30 s
    pub fn hang_after(self, no_progress: Duration) -> Self;  // default 120 s, the harness's hang rule
    pub fn exclusive_pointer(self, exclusive: bool) -> Self; // ignore the real pointer while driving, default true
    pub fn os_keyboard(self, enabled: bool) -> Self;         // needs the app's os-keyboard feature
}
```

Method shapes, arguments and error messages match the harness. `expect` mirrors the harness's: `icedwright-check` holds the pure `Assertion` evaluation and the retry policy, generic over its `Driver` trait with associated `Error`, `Instant` and `Duration` types, and each driver crate has its own `expect` over it. `RemoteApp`'s driver sets `Error = RemoteError`, `Instant = std::time::Instant` and `Duration = std::time::Duration`; the check crate's `CheckError` folds into `RemoteError` with `From`. So `expect(app.get_by_role(role::CheckBox)).to_be_checked()` compiles and `expect(app.get_by_role(role::Button)).to_be_checked()` is E0277 on `Checkable`. Code the recorder writes for the harness becomes a remote test by swapping the harness parameter for a `RemoteApp` and the prelude import.

No type is defined twice. The runtime `Role`, the role marker types, `RoleKind`, `RoleType`, `AnyRole` and the capability traits, `Frame`, the pixel units, geometry, the virtual time types and the chord grammar come from `icedwright-types`; `ActionReport` and `CheckError` from `icedwright-check`; `RuleId`, `TaskId<N>`, `TaskName` and `Fallible` from the probe. Remote durations are `std::time::Duration` because the app runs on the real clock, and nothing in `icedwright-remote` accepts or returns `VirtualInstant` or `VirtualDuration`.

A test against the `remote-demo` example ([testing.md](testing.md)):

```rust
#[test]
#[ignore = "starts the real binary under a display"]
fn adding_an_item_in_the_real_app() -> Result<(), RemoteError> {
    let data = tempfile::tempdir()?;
    let mut command = std::process::Command::new(env!("CARGO_BIN_EXE_remote-demo"));
    command.env("XDG_DATA_HOME", data.path()); // launch sets ICEDWRIGHT_REMOTE to a fresh socket path
    let mut app = RemoteApp::launch(command, RemoteConfig::default())?;

    app.get_by_role(role::TextBox).name("New item").fill("Milk")?;
    app.keyboard().press(chord!(Enter))?;
    expect(app.get_by_role(role::ListItem).name("Milk")).to_be_visible()?;
    app.get_by_test_id(remote_demo::Ids::Clear).into_role::<role::Button>().click()?;

    app.close()?;
    Ok(())
}
```

The test imports `icedwright_remote::prelude::*`, which brings `role`, `expect` (while the `icedwright` feature is off), `Scope`, `sel!` and `chord!`. `remote_demo::Ids` is `remote-demo`'s `#[derive(TestId)]` enum, which the test imports from the app's library target, so a misspelt id does not compile. Ids built at run time still take a `&str`.

## How it works

### Choosing the input mechanism

Three ways in were studied.

OS-level input injects events at the display server. On X11 the XTest extension does this with no consent prompt. On Wayland there is no global injection: a client has to go through the RemoteDesktop portal (`org.freedesktop.portal.RemoteDesktop`), which asks the user to approve each session, and then send events over libei. Pointer events also need screen coordinates, and a Wayland client cannot learn where its own window is (winit 0.30.13 `platform_impl/linux/wayland/window/mod.rs:263`, `outer_position` returns `NotSupportedError`). It moves the user's real pointer, needs the window focused and on screen, and cannot be scoped to one app. AT-SPI was the third option, but iced 0.14 publishes no accessibility tree, so AT-SPI sees one opaque window and adds nothing over XTest. OS-level input is kept only as a keyboard fallback.

A root wrapper widget can deliver events to the widgets, and only it can, since nothing else in the program sees the widget tree during an update. A `Program` wrapper is needed for the rest: adding the probe's subscription, handling its messages, and returning the tasks that collect trees and screenshots. The probe uses both: `attach` builds the `Program` wrapper, which puts the root widget around every window's view itself. iced's own `tester` feature has the same structure (`iced_tester::attach` plus a `Recorder` root widget, see [tooling.md](tooling.md)), which is some evidence the approach suits 0.14.

What neither reaches is the runtime's event broadcast. After the widgets handle a batch, `iced_winit` sends each winit event to subscriptions as `subscription::Event::Interaction` with its status (`iced_winit-0.14.1/src/lib.rs:1186` to `1213`). `keyboard::listen`, `event::listen_with` and iced-cube's `keys::subscription()` (`iced-cube/crates/iced-cube/src/keys.rs:82` to `108`) all read that broadcast, and a synthetic event delivered by the root widget never enters it. [upstream.md](upstream.md) has the fix, a window action that pushes events into the shell's pending `events` vector, which `run_action` already receives (`iced_winit-0.14.1/src/lib.rs:1351`) and which is drained through the same path as real input (`lib.rs:1135` to `1213`). Once it lands, the probe hands events to that action and drops its own routing.

Until then, keys the widgets did not capture are covered two ways. The probe republishes every key event a root delivers, with its status, as a stream, `icedwright_probe::remote::synthetic_keys()`, which a key subscription can merge; the iced-cube keys bridge in upstream.md merges it into `keys::subscription()` for any app using iced-cube shortcuts. For other apps, the `os-keyboard` feature sends uncaptured key events through the OS: XTest through `x11rb` on X11, and libei through `reis` after a RemoteDesktop portal session opened with `ashpd` on Wayland, all pure Rust. Keyboard events need no coordinates, only focus, which the probe requests first with `window::gain_focus`. This path is used only when the client asks for `os_keyboard: true` in its hello, because it types into whatever has focus if the window loses it.

### The root widget

`Root` wraps a window's content and implements `iced_core::Widget`. It needs only `iced_core`.

The probe state in `RemoteState` holds the synthetic events waiting for each window, each with a sequence number. `view` passes a shared reference to that state into `Root`, and `Root`'s own tree state stores the last sequence it delivered. There is no shared mutable state between them: the queue changes only in `update`, and the root reports what it delivered by publishing a message.

Delivery runs like this:

- A request arrives on the socket. The probe's subscription yields `ProbeMessage::Request`, and `Remote::update` appends the events to the window's queue.
- Because a message was handled, `iced_winit` rebuilds the interfaces and requests a redraw of every window (`iced_winit-0.14.1/src/lib.rs:1215` to `1255`).
- The redraw sends `window::Event::RedrawRequested` through `UserInterface::update` (`lib.rs:815` to `836`), so `Root::update` runs.
- `Root` delivers each queued event with a higher sequence number than it has delivered, then publishes `ProbeMessage::Delivered { window, through, statuses, cursors }`.
- Messages published during a redraw are handled in the same frame by the loop at `lib.rs:828` to `870`, so the app's own messages from the synthetic click are processed before the frame is drawn.

Delivery therefore needs a redraw, and winit produces one only for a window that is mapped and has a non-zero size (`iced_winit-0.14.1/src/lib.rs:785` to `788`), and on Wayland only when the compositor sends a frame callback. Before queueing input the probe checks `window::is_minimized` (`iced_runtime-0.14.0/src/window.rs:357`) and the last size it saw, and answers `not_ready` with the reason for a minimised or zero-sized window. A window that is mapped but occluded, so the compositor sends no frame callbacks, cannot be detected from inside; the client sees the `frame` counter stand still and its error says the window drew no frames during the wait and may be hidden.

`Root` routes each event the way `UserInterface::update` does (`iced_runtime-0.14.0/src/user_interface.rs:184` to `330`). It asks its content for an overlay, wraps it in `iced_core::overlay::Nested` (`iced_core-0.14.0/src/overlay/nested.rs:10`), and offers the event to the overlay first. If the overlay captures it, the content never sees it. Otherwise the cursor passed to the content becomes `Cursor::Unavailable` when the overlay reports a mouse interaction under the pointer, as at `user_interface.rs:270` to `290`. If an event invalidates the layout, `Root` stops, calls `shell.invalidate_layout()` and `shell.request_redraw()`, and delivers the rest on the next pass, so every event meets a fresh layout as it would in `UserInterface`.

`Root` also keeps a synthetic cursor. While a client is driving, `update`, `draw` and `mouse_interaction` pass the synthetic cursor to the content instead of the window's, so hover styles show where the test pointer is. With `exclusive_pointer` on, `Root` drops real pointer events before they reach the content, and wraps the content's overlay in a filter that does the same, so someone moving the mouse over the window cannot break a test. Keyboard events from the real keyboard are dropped too while a client holds the window.

For the covered-target check, `Root` and its overlay wrapper record the cursor kind each layer was handed, in `update` and for mouse events only, during the delivery itself, and return the readings in that delivery's `Delivered`. Nothing is carried across view rebuilds, which is the same rule the harness's probe root follows (semantics.md, actions.md). The client then judges a remote click with `icedwright-check`'s covered check exactly as the harness judges one. The cursor-recording root is one widget in the probe, shared by `Root` and the harness.

The same widget serves the inspector and recorder in [tooling.md](tooling.md). In pick mode `Root` draws an outline over the bounds of the node under the real pointer, taken from the last collected tree, and consumes the click that picks it. While recording it publishes every real event it receives, with the current generation, as `ProbeMessage::Observed`.

### Collecting the semantic tree

The tree is built in the two stages semantics.md describes: `RawRecorder` in the probe records a `RawTree` (an `icedwright-protocol` type) from the operation callbacks and answers annotation `Ask`s, and `icedwright_semantics::infer(&RawTree) -> SemanticTree` runs in the client. semantics.md owns the recording and inference rules; this file only says how the probe runs the first stage in a live app. Keeping inference out of the probe follows from `icedwright-semantics` depending on the probe, and it means the harness and the remote client build trees with the same code.

`Remote::update` answers a `snapshot` request with `iced_runtime::task::widget(RawRecorder::default())` (`iced_runtime-0.14.0/src/task.rs:422` to `434`), which wraps the `Operation<RawTree>` with `operation::map` into the `Operation<()>` the shell runs, and maps the output to `ProbeMessage::Collected(RawTree)`. The shell runs the operation over every window's interface (`iced_winit-0.14.1/src/lib.rs:1743` to `1760`), and `UserInterface::operate` visits overlays after the base tree (`user_interface.rs:539` to `570`).

Under the harness, `collect` runs per window. In a live app the shell hands one operation to every window, so `Root::operate` first reports a `WindowMarker(window::Id)` through `operation.custom`, as semantics.md's Interfaces describe, and `RawRecorder` splits its output at each marker. The window ids are mapped to ordinals in order of first appearance before the tree is sent, so remote trees and harness trees name windows the same way.

### Screenshots of a live window

`window::screenshot(id)` exists in iced 0.14 (`iced_runtime-0.14.0/src/window.rs:481`) and yields an `iced_core::window::Screenshot` with RGBA bytes, the size in physical pixels and the scale factor (`iced_core-0.14.0/src/window/screenshot.rs:10` to `18`). The shell fills it by asking the compositor to render the window (`iced_winit-0.14.1/src/lib.rs:1638` to `1652`). The picture is the iced surface only: no decorations, no other windows on top. This works on Wayland, where a client cannot capture the screen, because the app renders its own pixels.

The probe sends raw RGBA in a binary frame and the client encodes PNG and crops, so the app does not link an image encoder. A 1280 by 820 window at scale 1 is 4.2 MB per screenshot, which a local socket moves without trouble. If the window has no compositor yet (`lib.rs:1639` to `1640` skips the reply when `compositor` is `None`), the oneshot is dropped and the probe answers `not_ready`.

### Named tasks remotely

Named tasks, started in app code with `SaveNote::task(future)`, the one form `task_name!` generates ([effects.md](effects.md)), consult the probe's hidden `Controller` when `control` is on. Under the harness the controller is the harness's; with `remote`, the endpoint installs its own `Controller` at startup. It sends each start, finish and failure onto a process-wide channel that the probe's subscription drains, and it can hand a task a `Gate` so its future waits until the client releases it. The client API has effects.md's shapes and is typed by task name: `hold::<N>()` installs a rule and returns an untyped `RuleId`, `next::<N>()` waits for the next task of that name and returns `TaskId<N>`, `release_task` lets it go, `resolve_task` completes it with a value of `N::Output`, and `fail_task` with `N::Err` for a name whose output is a `Result` (`Fallible`). On the wire a task is identified by `N::NAME`; the type parameter keeps a `TaskId<Load>` from being passed where a `TaskId<Save>` is wanted, and `resolve_task` compiles only when `N::Output` is `Serialize + DeserializeOwned`, since the probe has to rebuild the value inside the app. The probe checks the received value deserialises to the task's output type and answers `bad_request` naming the task if not. `remote-demo` declares `task_name!(pub Load: String)` and starts it with `Load::task(read_gate(path))`, so a test sees a loading state on demand:

```rust
let rule = app.tasks().hold::<remote_demo::Load>()?;
app.get_by_role(role::Button).name("Load").click()?;
let task = app.tasks().next::<remote_demo::Load>()?;
expect(app.get_by_role(role::ProgressIndicator).name("Loading")).to_be_visible()?;
app.tasks().resolve_task(task, "Loaded".to_owned())?;
app.tasks().remove(rule)?;
expect(app.get_by_role(role::ListItem).name("Loaded")).to_be_visible()?;
```

Unnamed tasks are invisible to the probe, because `Task` gives no hook for them once the shell owns the stream.

### Waiting without virtual time

The harness owns the clock. A running binary does not: its timers are real and its tokio runtime is the app's. So every remote wait is real time, and every wait still ends on a condition, never on a fixed delay or a polling interval:

- The probe keeps a `generation` that rises whenever `update` handles a message or `Root` delivers an event, and a `frame` count that rises on each `RedrawRequested`, and pushes both as `Generation` notifications.
- `snapshot { after: g }` is a long poll: the probe replies as soon as `generation > g`, or with `unchanged` when the client's deadline passes.
- `RemoteApp` implements `icedwright-check`'s `Driver`, so `expect` runs the same `retry` loop as in the harness: `settle` fetches the latest tree, `next_wake_up` is the deadline, `now` is real time, and `advance_to(t)` is the long poll, returning when the generation rises or `t` passes.
- Actionability needs stillness, which in the harness means unchanged bounds across two settled frames. Remotely it means the same bounds in two snapshots at least one `frame` apart.
- `wait_for_idle` resolves when no named task is in flight, no message is queued, and the last frame did not request another. Apps without named tasks get a weaker idle, and the docs say so.

Each action and `expect` has `timeout`, 30 seconds by default, and `launch` has `launch_timeout`, also 30 seconds. A wait ends as soon as its condition holds, so the generous default costs nothing on a fast machine, and a cold-started debug binary under a software compositor on a loaded runner still makes it. When a wait does expire, the error says which of two things happened. If the generation or frame moved during the wait, the condition was not met in time, and the message carries the nearest match. If nothing moved at all, the error says the app made no progress, with the last generation seen and for how long, which points at a blocked event loop or a hidden window rather than a wrong locator. Calls with no condition of their own, such as `close` waiting for the process to exit, are bounded by `hang_after`, the harness's hang rule: they fail only when nothing has progressed for 120 seconds.

### Wire protocol

`icedwright-protocol` defines everything on the wire. A frame is a 4-byte little-endian length, a 1-byte kind (0 for JSON, 1 for binary) and the payload; `WireFrame` and its header encoding are in the protocol crate, and both ends encode JSON with `serde_json`. A JSON frame that carries an attachment says so with `"attachment": { "bytes": n, "media": "image/x-rgba" }` and the binary frame follows it immediately. Frames over 64 MiB are refused.

The first exchange is a handshake:

```json
{ "id": 1, "method": "hello", "params": { "protocol": [1, 0], "client": "icedwright-remote 0.1.0", "os_keyboard": false } }
{ "id": 1, "result": { "protocol": [1, 0], "app": "remote-demo", "pid": 4242, "iced": "0.14.0", "semantics": true,
  "windows": [{ "id": 0, "title": "Remote demo", "size": [1280, 820], "scale_factor": 1.0 }] } }
```

Requests carry a client-chosen `id`; responses carry the same `id`; notifications carry `event` and no `id`. Several requests may be in flight; input requests on one window are applied in the order they arrive. Window ids on the wire are the ordinals described above.

Each request is its own type, tied to its response type and method name, so a client cannot send a request and read the wrong kind of answer:

```rust
// icedwright_protocol
pub trait Request: Serialize + DeserializeOwned + sealed::Sealed {
    type Response: Serialize + DeserializeOwned;
    const METHOD: &'static str;
}

/// `(major, minor)`, compiled into both binaries.
pub const PROTOCOL: (u16, u16) = (1, 0);

/// Run-time check of the peer's version in the handshake.
pub fn accepts(peer: (u16, u16)) -> Result<(), VersionMismatch>;

#[derive(Debug, Serialize, Deserialize)]
pub struct Hello { pub protocol: (u16, u16), pub client: String, pub os_keyboard: bool }
impl Request for Hello { type Response = Welcome; const METHOD: &'static str = "hello"; }

#[derive(Debug, Serialize, Deserialize)]
pub struct Snapshot { pub after: Option<Generation>, pub wait: Option<WireDuration> }
impl Request for Snapshot { type Response = SnapshotReply; const METHOD: &'static str = "snapshot"; }

#[derive(Debug, Serialize, Deserialize)]
pub enum SnapshotReply { Tree { generation: Generation, frame: FrameCount, windows: Vec<RawTree> }, Unchanged }

#[derive(Debug, Serialize, Deserialize)]
pub struct Input { pub window: WindowOrdinal, pub events: Vec<WireEvent>, pub guard: Option<Guard> }
impl Request for Input { type Response = Delivered; const METHOD: &'static str = "input"; }

#[derive(Debug, Serialize, Deserialize)]
pub struct Screenshot { pub window: WindowOrdinal }
impl Request for Screenshot { type Response = ScreenshotHeader; const METHOD: &'static str = "screenshot"; } // RGBA follows as an attachment

// Also: Windows, Focus, Drive, Release, Inspect, Record, HoldTask, RemoveRule,
// NextTask, ReleaseTask, ResolveTask, Bye, each with its own response type.

#[derive(Debug, Serialize, Deserialize)]
pub struct Guard { pub generation: Generation, pub path: String, pub bounds: Rect }

/// Newtypes so a generation, a frame count, a window ordinal and a task id cannot be swapped.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Generation(pub u64);
// FrameCount, WindowOrdinal, WireTaskId, WireRuleId likewise

/// The one envelope type; `Call<R>` only exists for `R: Request`.
#[derive(Serialize, Deserialize)]
pub struct Call<R> { pub id: RequestId, pub method: Cow<'static, str>, pub params: R }
```

The client's single entry point is generic over the request, so the response type follows from the request type:

```rust
impl FramedConnection {
    pub fn call<R: Request>(&self, request: R) -> BoxFuture<'static, Result<R::Response, ProtocolError>>;
}
```

The probe dispatches on `METHOD`, deserialises `params` into that request type and serialises that type's `Response`. Every request type is listed once, in a `requests!` invocation inside the protocol crate that generates both the `Request` impls and the probe's dispatch table, so a request cannot be added without a response type or a handler. The same macro emits a `const` assertion comparing every pair of method names, so two requests with one `METHOD` fail to compile; that check works only because the list is central.

The version check is a run-time handshake between two binaries, so a constant is all it needs. The client sends `PROTOCOL` in `Hello`, the probe answers with its own, each side calls `accepts`, and a different major closes the connection with `protocol_mismatch` naming both. Minor bumps only add optional fields, so readers ignore unknown fields and default missing ones (`#[serde(default)]`). A client built against a newer major therefore fails at the handshake with a precise error, never at the first request whose shape changed.

Notifications are one enum, since the probe pushes them unasked:

```rust
#[derive(Serialize, Deserialize)]
#[serde(tag = "event", content = "data", rename_all = "snake_case")]
pub enum Notification {
    Generation { generation: Generation, frame: FrameCount },
    Hovered { path: String, tree: RawTree },
    Observed { generation: Generation, window: WindowOrdinal, event: WireEvent, status: WireStatus },
    Task { name: String, task: WireTaskId, change: TaskChange },
    WindowOpened(RawWindowInfo),
    WindowClosed { window: WindowOrdinal },
}

#[derive(Debug, Serialize, Deserialize)]
pub enum TaskChange { Started, Held, Released, Resolved, Finished, Failed { error: String } }

/// One error type for the crate: framing, JSON and version errors, and error replies.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum ProtocolError {
    #[error("frame of {0} bytes is over the 64 MiB limit")] FrameTooLarge(u64),
    #[error("malformed frame: {0}")] Malformed(String),
    #[error(transparent)] Version(#[from] VersionMismatch),
    #[error("{code}: {message}")] Reply { code: ErrorCode, message: String },
}
```

`ProtocolError` is exposed by `icedwright-protocol`, which does not depend on `serde_json`, so its JSON errors are carried as text; `icedwright-remote` converts it with `From` into `RemoteError`. `ErrorCode` is an enum, not a string.

Trees travel typed: `RawTree` is defined in `icedwright-protocol` with `icedwright-types` geometry and owned strings, the probe depends on the protocol under `semantics` and converts iced's `Rectangle` and `Point` once at the collection boundary, and `Collected` and `Hovered` carry the `RawTree` itself. Paths travel as `NodePath`'s stable `Display` string, since `NodePath` belongs to `icedwright-semantics`. `WireEvent` is a serde mirror of the parts of `iced_core::Event` the probe accepts: mouse moves, buttons and wheel, keyboard presses and releases with `key`, `modified_key`, `physical_key`, `location`, `modifiers` and `text`, and window focus. The probe converts it to `iced_core::Event` and back, with a round-trip test for every variant. Traces use the same `WireEvent` ([tooling.md](tooling.md)).

Locator resolution and actionability happen in the client, which has the tree; the app never links `icedwright-locator`, and selector strings cross the wire only in the MCP `expect` tool, traces and recorder output. The client sends concrete input with a guard: the generation it decided on, the node path and its bounds. Before applying a guarded input the probe collects a fresh tree; if the node at that path has moved or gone, it answers `stale` and the client retries within the same deadline. This closes the gap between deciding where to click and the click landing.

Error replies are `{ "id": n, "error": { "code": "stale", "message": "..." } }` with `ErrorCode` values `protocol_mismatch`, `bad_request`, `no_such_window`, `stale`, `not_ready` (with a reason), `busy` (another client holds the window), `refused` and `internal`.

### Transport and IPC behind traits

Every socket call sits behind a trait annotated `#[cfg_attr(test, mockall::automock)]`, and the logic around it is in pure functions tested against the mock. The transport is its own trait on both sides, so named pipes on Windows are a new implementation, not a redesign.

```rust
// icedwright_remote
/// `'static` futures so mockall can generate `MockTransport`; implementations own their
/// stream halves behind `Arc<tokio::sync::Mutex<..>>`.
#[cfg_attr(test, mockall::automock)]
pub trait Transport: Send + Sync {
    fn send(&self, frame: WireFrame) -> BoxFuture<'static, std::io::Result<()>>;
    fn recv(&self) -> BoxFuture<'static, std::io::Result<WireFrame>>;
}

pub struct UnixTransport { /* Arc<Mutex<OwnedReadHalf>>, Arc<Mutex<OwnedWriteHalf>> */ }     // first
// pub struct PipeTransport { .. }                       // Windows, later milestone

/// Object-safe and mockable: one method name and its JSON params in, JSON out.
#[cfg_attr(test, mockall::automock)]
pub trait Connection: Send + Sync {
    fn call_raw(&self, method: &'static str, params: serde_json::Value) -> BoxFuture<'static, Result<serde_json::Value, ProtocolError>>;
    fn notifications(&self) -> BoxStream<'static, Notification>;
}

/// The typed layer every caller uses; blanket-implemented, so the raw call is never written by hand.
pub trait ConnectionExt: Connection {
    fn call<R: Request>(&self, request: R) -> BoxFuture<'static, Result<R::Response, ProtocolError>>;
}
impl<C: Connection + ?Sized> ConnectionExt for C { /* serialise R, call_raw(R::METHOD, ..), deserialise R::Response */ }

/// Id matching and notification fan-out over any transport.
pub struct FramedConnection { /* Box<dyn Transport>, pending ids */ }

/// The orchestration, over any connection.
pub async fn act<R: RoleKind>(connection: &dyn Connection, locator: &Locator<R>, action: &RemoteAction, config: &RemoteConfig) -> Result<ActionReport>;
pub async fn expect_until(connection: &dyn Connection, subject: &Subject, assertion: &Assertion, config: &RemoteConfig) -> Result<()>;

// icedwright_probe::remote
#[cfg_attr(test, mockall::automock)]
pub trait Listener: Send {
    fn accept(&mut self) -> std::io::Result<Box<dyn Socket>>;
}

#[cfg_attr(test, mockall::automock)]
pub trait Socket: Send {
    fn read_frame(&mut self) -> std::io::Result<WireFrame>;
    fn write_frame(&mut self, frame: &WireFrame) -> std::io::Result<()>;
    fn peer_is_same_user(&self) -> std::io::Result<bool>;
}

/// Pure: what the probe does with one request, given its current state.
/// The table maps each METHOD to a handler `fn(&mut ProbeState, ClientId, R) -> Outcome<R::Response>`.
pub fn dispatch(state: &mut ProbeState, client: ClientId, method: &str, params: serde_json::Value) -> Vec<Effect>;
```

Methods return boxed futures so `mockall` can mock them without `async fn` in traits. The probe's socket thread is plain `std::os::unix::net`, feeding a bounded `futures::channel::mpsc` channel that the subscription drains in batches with `ready_chunks`, following the iced-cube channel pattern. It does not need tokio, so it works with whatever executor the app picked.

`HarnessConnection`, behind `icedwright-remote`'s `harness` feature, is a `Connection` backed by an in-process `Harness` running the probe's `dispatch` against a `Remote<P>`. Studio's inspector and recorder tests and `icedwright-mcp`'s tests use it, so they run on virtual time with no display.

### Security

- The socket lives in `$XDG_RUNTIME_DIR/icedwright/`, created with mode 0700. If `XDG_RUNTIME_DIR` is unset the endpoint does not start; it never falls back to `/tmp`. An explicit path in `ICEDWRIGHT_REMOTE` is accepted only if its directory is owned by the user and not writable by group or others.
- The socket is named `<app>-<pid>.sock` and set to 0600. Binding inside the 0700 directory closes the window between `bind` and `chmod`.
- Every connection's peer uid is read with `SO_PEERCRED` through `rustix` and compared with the app's uid. A mismatch is closed without a reply.
- Nothing is compiled without the feature: every item in `icedwright_probe::remote` is behind `#[cfg(feature = "remote")]`. CI builds an example in release without the feature and checks its symbol table has no `icedwright_probe::remote` symbols.
- With the feature on, the endpoint opens only when `ICEDWRIGHT_REMOTE` is set at run time (to `1` for the default path, or to a path).
- In a release profile (`cfg!(debug_assertions)` false) the endpoint refuses to start, and logs why, unless the `remote-in-release` feature is also on. A release binary for remote tests then takes a deliberate second flag, and a shipped release never opens a socket by accident.
- One client at a time may drive a window (`drive`); others can read trees and screenshots but get `busy` for input. Studio and an MCP agent can watch the same app without fighting over it.
- Clipboard, file dialogs and the network stay real. A remote test against a real backend does real things, so it should work only in data it creates and deletes.

### icedwright-mcp

`icedwright-mcp` is a binary that speaks MCP (JSON-RPC 2.0 over stdio) and drives one or more apps through `icedwright-remote`. Its tools follow Playwright MCP's: the agent takes a snapshot, reads element refs from it, and acts on refs.

| Tool | Arguments | Result |
|---|---|---|
| `app_launch` | `command` (must be in the allowlist), `args`, `env` | app id, windows |
| `app_attach` | `socket` or `app` name | app id, windows |
| `app_close` | `app` | exit status |
| `snapshot` | `app`, optional `window` | the semantic tree as YAML with refs |
| `click` | `element` (human description), `ref`, optional `button`, `modifiers` | new snapshot |
| `fill` | `element`, `ref`, `text`, optional `submit` | new snapshot |
| `press` | `key` such as `Control+S` | new snapshot |
| `hover`, `drag` | `element`, `ref`, and `target_ref` for drag | new snapshot |
| `screenshot` | optional `ref` to crop to that node | PNG image content |
| `expect` | `locator` (selector syntax) or `ref`, `assertion`, `value` | pass, or the failure message with nearest match |
| `wait_for` | `text`, `text_gone`, or `locator` with `state`, `timeout_ms` | the snapshot when it held |
| `generate_test` | `app`, `style` (`harness` or `remote`) | Rust code for the session so far |

The snapshot is semantics.md's `yaml::write` output with its `refs` option, which puts a `ref` on every node an agent can act on. For `remote-demo`:

```yaml
- window "Remote demo" [ref=w1]:
  - textbox "New item" [ref=e2]
  - button "Add" [ref=e3]
  - list "Items":
    - listitem "Milk" [ref=e5]
  - combobox "Sort" [ref=e6]
  - button "Load" [ref=e7]
```

Refs belong to one snapshot. Each ref maps to a node path and the snapshot's generation, and acting on a ref sends a guarded input, so a ref from an old snapshot either still points at the same node or fails with "the app changed, take a new snapshot". Every action returns the next snapshot, as Playwright MCP does, so the agent rarely needs to ask.

`app_launch` only runs commands listed by `--allow` on the server's command line (or in `icedwright-mcp.toml` next to the project's `Cargo.toml`) and always sets `ICEDWRIGHT_REMOTE`. An MCP client config:

```json
{ "mcpServers": { "my-app": { "command": "icedwright-mcp",
  "args": ["--allow", "target/debug/my-app"] } } }
```

An agent's input is untyped JSON, and it is turned into typed values at exactly one boundary. Each tool has a `#[derive(Deserialize, JsonSchema)]` argument struct with `#[serde(deny_unknown_fields)]`, and the tool list sent to the agent is generated from those schemas, so the advertised arguments and the parsed ones cannot drift. A second step, `ToolCall::validate`, turns the parsed struct into typed requests: a `ref` must exist in the snapshot it names, a key goes through the run-time chord parser, a selector through `Locator::parse`, an assertion name through `AssertionKind::from_str`, and the role in a selector through `TryFrom<Role> for AnyRole`, checked against the assertion (`to_be_checked` on a ref whose role is not checkable). Each failure is a `ToolError` with the argument's JSON path, what was expected and what arrived, returned to the agent as an MCP tool error with `isError: true`, for example `click.ref: no element e9 in snapshot 4 (it has e1 to e8); take a new snapshot`. Past that boundary everything is the typed client API.

The handlers take `&dyn RemoteClient`, so the MCP layer is a pure mapping from validated tool calls to client calls plus snapshot rendering, tested against `MockRemoteClient`. It uses the `rmcp` crate for the protocol if it builds statically with no C dependencies; otherwise icedwright implements the stdio JSON-RPC it needs, which is small.

### Testing an app against a live backend

The pattern for an app with a real server is a separate ignored test that seeds its own data through the app's API client, launches the binary with that data directory, drives it, and checks the result through the API again. `remote-demo` stands in for such an app: its `load` task reads from a Unix socket named in `REMOTE_DEMO_GATE`, which the test serves, so the test plays the server and decides when it answers without any timing:

```rust
#[test]
#[ignore = "starts the real binary under a display"]
fn loading_through_the_real_window() -> Result<(), Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    let gate = std::os::unix::net::UnixListener::bind(dir.path().join("gate"))?;

    let mut command = std::process::Command::new(env!("CARGO_BIN_EXE_remote-demo"));
    command.env("XDG_DATA_HOME", dir.path()).env("REMOTE_DEMO_GATE", dir.path().join("gate"));
    let mut app = RemoteApp::launch(command, RemoteConfig::default())?;

    app.get_by_role(role::Button).name("Load").click()?;
    expect(app.get_by_role(role::ProgressIndicator).name("Loading")).to_be_visible()?;

    let (mut server, _) = gate.accept()?;
    std::io::Write::write_all(&mut server, b"Loaded\n")?;
    expect(app.get_by_role(role::ListItem).name("Loaded")).to_be_visible()?;

    app.close()?;
    Ok(())
}
```

`gate.accept()` blocks until the app connects, which happens only after the click; it is a wait for a condition. In a real app the same shape uses the app's API client in place of the gate, and only works in data the test created, since nothing on that side is faked.

## Edge cases and failure modes

- The app exits or crashes mid-call: the connection closes, every pending request fails with `RemoteError::AppExited { status }`, and `launch`ed apps have their stderr tail attached.
- The app never opens the socket: `launch` waits for the socket file to appear and accept, up to `launch_timeout`, then fails with the command, the expected path, and the stderr tail. The usual causes (feature off, `ICEDWRIGHT_REMOTE` unset, release profile without `remote-in-release`) are listed in the message.
- The app is busy in a long `update` or blocks its event loop: requests queue, the wait expires with "no progress", and the error gives the last generation seen and how long ago.
- The window is minimised or zero-sized: `not_ready` with that reason. Occluded with no frame callbacks: the wait expires and says no frames were drawn.
- A window closes while targeted: `no_such_window`. A modal window opens: it appears in `windows` and in the next snapshot.
- Synthetic input on a window that has lost focus still reaches the widgets through `Root`. The OS keyboard fallback does not, and returns `refused` if focus cannot be gained.
- Input methods: synthetic `text` bypasses the IME, so composing text is out of scope remotely; the harness's IME fake covers it.
- Double clicks: in a live app the widgets' real clock is the right clock, so two clicks sent in one request on the same point are read as a double click; the harness's refusal does not apply remotely.
- Animations that never settle: stillness never holds, and the actionability error says the bounds kept changing, with the last two values.
- Real pointer moved by the user while `exclusive_pointer` is off: the test may misbehave, and the docs say to leave it on.
- A probe from a newer protocol major: the handshake fails with both versions named.
- Stale guard every time (a list reordering on each frame): the action fails at its deadline with the number of stale retries.

## Tests

Unit tests:

- Framing (`icedwright-protocol`): round-trip of JSON and binary frames, a JSON frame with an attachment, a truncated frame, a length over the 64 MiB frame limit refused.
- Handshake and versions: same major with a higher minor accepted, different major refused, unknown fields ignored.
- `WireEvent` to `iced_core::Event` and back for every variant.
- `dispatch` with a hand-built `ProbeState`: input appends to the right window's queue, `drive` by a second client returns `busy`, guarded input with a moved node returns `stale`, input for a minimised window returns `not_ready` with the reason, `snapshot { after }` with an unchanged generation is parked and answered when the generation rises, hold, next and release of a named task.
- The release refusal: the decision function takes `debug_assertions`, the `remote-in-release` flag and the environment as arguments, and refuses exactly when it should. Socket path validation rejects a group-writable directory and a missing `XDG_RUNTIME_DIR`.
- Peer check with `MockSocket` reporting a different user: the connection is closed without a reply.
- Client orchestration against `MockConnection`, with a skipped path for each function: `act` whose guard already matches sends one input and no retry; `act` retries on `stale` and succeeds when the next snapshot agrees; `expect_until` already satisfied by the first tree sends no long poll; it waits for a `Generation` notification and passes on the next tree; it fails at the deadline with the nearest match; with no generation or frame change it fails with "no progress"; `AppExited` mid-wait gives the exit status; `busy` is reported, not retried.
- `FramedConnection` over `MockTransport`: responses matched to request ids out of order, notifications fanned out, a closed transport failing every pending request.
- `Root` routing with a test renderer and iced-cube's menu in an overlay: a synthetic click inside the open overlay is captured by it and never reaches the content; a click outside reaches the content; an event that invalidates layout defers the rest of the batch; real pointer events are dropped while driving exclusively; cursor readings come from the delivery's own `update` and are empty for a rebuilt view.
- Live collection: `RawRecorder` through a `task::widget`-style map over two hand-built windows with markers gives two `RawTree`s, and `infer` on each equals the harness's `collect` for the same view.
- MCP against `MockRemoteClient`: tool argument parsing, ref mapping, a stale ref producing the "take a new snapshot" error, the allowlist refusing an unlisted command, an unknown argument field, a bad chord and a bad selector each giving a `ToolError` with the right JSON path, and `to_be_checked` on a button ref refused before any request is sent. The generated tool schemas are kept as an `insta` snapshot so a change to an argument struct shows in review.
- Typed requests: every request type round-trips through `ConnectionExt::call` against `MockConnection`, which asserts the `METHOD` it receives; a reply of the wrong shape gives `ProtocolError::Malformed` naming the method; `accepts` against a table of peer versions, which is a run-time check and has no compile-fail case.
- Compile-fail tests, in each crate's `tests/compile_fail/*.rs` with its `.stderr`, run by that crate's single `compile_fail` test target as testing.md sets out. In `icedwright-remote`: `fill` on a `RemoteHandle<'_, role::Button>` (E0277 on `Editable`, showing its `on_unimplemented` message); `expand` on a `role::CheckBox` handle; `check` on an `AnyRole` handle without `into_role`; `into_role` on a handle that already has a role; `expect(..).to_be_checked()` on a button handle; `release_task` given a `TaskId<Save>` where `TaskId<Load>` is wanted; `resolve_task::<Load>` with a value of the wrong output type; `resolve_task` on a task whose output is not `Serialize`; `fail_task` on a name whose output is not a `Result`, and with an error of the wrong type; `get_by_test_id(Ids::Sav)` for a missing variant; `chord!(Ctrl + Nope)` and `sel!("role=buton")` in a crate that depends only on `icedwright-remote`, which also proves the `$crate` paths resolve; and an unused `RemoteHandle` or `RemoteConfig` failing under `#![deny(unused_must_use)]`. In `icedwright-protocol`: implementing `Request` outside the crate (sealed), and two entries with one `METHOD` in `requests!`. A matching `tests/compile_pass/` file shows each allowed form compiles, including `get_by_text(..)` returning `RemoteHandle<'_>` with the default `AnyRole`.

End-to-end tests are display tests ([testing.md](testing.md)). They need `examples/remote-demo`, a binary built with the `remote` feature and the tiny-skia renderer only, so it runs on runners without a GPU. It must contain: two windows; a text input labelled "New item", a list, and an Add button; an iced-cube dropdown menu; a shortcut through iced-cube `keys::subscription()`; a named task `load`, started by a Load button, whose future reads a line from the Unix socket named in `REMOTE_DEMO_GATE`; and a progress indicator named "Loading" while `load` runs. Every test uses the default 30 second, condition-based waits.

Every test below uses the remote endpoint, so each carries the Remote and MCP milestone tag that testing.md's table lists.

- [Remote and MCP] Launch, add an item with `fill` and Enter, expect it in the list, close: exit status 0.
- [Remote and MCP] Open the dropdown, click an item inside it, expect the chosen value: proves overlay routing.
- [Remote and MCP] Press the iced-cube shortcut and expect its effect: proves the key bridge.
- [Remote and MCP] Click Load, expect the indicator, answer on the gate, expect the result and `wait_for_idle` to resolve.
- [Remote and MCP] Hold `Load` from the client, click, take it with `next`, expect the indicator, resolve it, expect the result.
- [Remote and MCP] Screenshot the second window and compare it with a stored visual snapshot using the snapshots.md diff.
- [Remote and MCP] Connect a second client and get `busy` on input while reading a snapshot succeeds.
- [Remote and MCP] `icedwright-mcp` as a child process over stdio: `app_launch` the demo, `snapshot`, `fill` by ref, `press Enter`, `wait_for` the text, `screenshot`, `generate_test`, and compile the generated test in the suite.
- [Remote and MCP] The same client and MCP tests through `HarnessConnection`, so that logic is also covered without a display.
- [Remote and MCP] `notes` built with its `remote` feature gives the same `SemanticTree` through the endpoint as through the harness for the same view.
- [Remote and MCP] A release build of the demo without `remote-in-release` and with `ICEDWRIGHT_REMOTE=1` starts, logs the refusal, and opens no socket.

ci-release.md runs these under a headless Wayland compositor and under Xvfb on the self-hosted pool, since the OS keyboard fallback differs between them, and runs the release symbol check.

## Docs

Pages in docs-site.md's navigation:

All are [Remote and MCP] pages.

- Guide "Driving a running app": enabling the feature, the `run` change and that it is the app owner's decision, `RemoteApp` and the differences from the harness (real time, weaker idle, the shortcut limitation and its fixes, Unix only for now), security of the endpoint, and the live-backend pattern above, included from `remote-demo`'s tests.
- Guide "Agents and MCP": installing `icedwright-mcp`, the allowlist, the tools, and an example agent session.
- Reference "Remote protocol": every request, response, notification and error code, for anyone writing a client in another language.
- Reference "MCP tools": each tool's arguments and results.
- Reference "Environment variables": `ICEDWRIGHT_REMOTE`, in harness.md's table.
- Project "Status": that `remote` is Unix only until the named pipe transport lands.

## Interfaces

What this part provides: `icedwright_probe::remote::{run, attach, Remote, Wrapped, Probe}` and the `os-keyboard` feature; the endpoint's `Controller` implementation for effects.md; `icedwright-protocol` with the sealed `Request` trait, `requests!`, one type per request, `PROTOCOL` and `accepts`, the id newtypes, `RawTree`, `RawWindowInfo` and `ProtocolError`; `icedwright_remote::{RemoteApp, RemoteHandle<'c, R: RoleKind = AnyRole>, RemoteTasks, expect, RemoteExpect, AsyncRemoteApp, RemoteClient, Transport, Connection, ConnectionExt, FramedConnection, HarnessConnection, RemoteConfig, RemoteError, Result, RemoteAction, prelude, sel!, chord!}`, with `From<RemoteError> for icedwright::Error` behind the `icedwright` feature; and `icedwright-mcp` with its `ToolError`. `RemoteApp::launch` returns only once the endpoint accepts, which is the readiness testing.md asked for.

What this part assumes from others:

- README: the crate table rows for `icedwright-types`, `icedwright-protocol` and `icedwright-check`, and the probe features including `remote-in-release` and `os-keyboard`.
- `icedwright-types` (each part owned as review.md says): `Role`, the role markers, `RoleKind`, `RoleType`, `AnyRole` and the sealed capability traits (semantics.md's table: `Checkable`, `Editable`, `Selectable`, `Expandable`, `RangeValue`, `Pressable`, `HasValue`), the units and geometry, `VirtualInstant` and `VirtualDuration` (harness.md), `Frame` (snapshots.md), and the chord grammar with `FromStr` (actions.md).
- semantics.md: `RawRecorder` (producing the protocol's `RawTree`), `infer`, `WindowMarker`, `NodePath`'s stable `Display` and `FromStr`, and `yaml::write` with a `refs` option.
- locators.md: `Locator<R: RoleKind = AnyRole>`, `IntoLocator<R>`, the `Scope` trait shared by `Locator`, `Handle` and `RemoteHandle`, `TextMatch`, `Filter`, `resolve`, `diagnose`, `Locator::parse` and `Display`; resolution is client side.
- The probe: `#[derive(TestId)]` and `IntoTestId`, which `&str` also implements; `task_name!`, `TaskName`, `Fallible`, `RuleId` and `TaskId<N>`.
- `icedwright-macros`: the `sel!` and `chord!` proc macros taking a `$crate` path, which `icedwright-remote` wraps in declarative macros and re-exports.
- actions.md and assertions.md, through `icedwright-check`: actionability and the covered check over a tree and recorded layer cursors, the `Mouse` and `Keyboard` devices turning gestures into events, `ActionReport`, pure `Assertion` evaluation, the retry policy, `CheckError`, and the `Driver` trait with associated `Error`, `Instant` and `Duration` types.
- harness.md: the method shapes `RemoteApp` copies, refusal inside a tokio runtime, the hang rule's 120 second default, the cursor-recording probe root shared with `Root`, a way for `HarnessConnection` to run `Remote<P>` inside a harness, and `icedwright::Error` as the `#[non_exhaustive]` enum the `From<RemoteError>` impl targets.
- effects.md: `task::<N>`, the hidden `Controller`, `Gate` and `Finish`, the `Tasks` method shapes copied above, and a way for the endpoint's controller to complete a gated task from a deserialised `N::Output` or its `Fallible` error.
- snapshots.md: PNG encoding on the client side and the visual diff used in the screenshot test.
- tooling.md: the inspector and recorder use `Inspect`, `Record`, `Hovered` and `Observed`; traces reuse `WireEvent`.
- testing.md: `remote-demo` as specified above.
- ci-release.md: a headless Wayland compositor and Xvfb on the self-hosted pool, the release symbol check, and the Windows job building the probe without `remote`.
- [upstream.md](upstream.md): the iced window action for simulated events and the iced-cube keys bridge.

## As built (protocol)

- `SnapshotReply::Tree` carries one `tree: RawTree`, whose `windows` already lists every window, instead of a `Vec<RawTree>`.
- Requests that only succeed or fail answer `Done`, which serialises as `null`. `Windows` answers `WindowList`. `Drive` carries `exclusive_pointer`.
- `ResolveTask` carries a `TaskOutput` (`Value` or `Error`) holding JSON text, since the protocol has no JSON library and only the probe can rebuild the task's output type. Failing a task is `ResolveTask` with `TaskOutput::Error`.
- `requests!` generates `METHODS`, `AnyRequest` (with `from_params` over any serde `Deserializer` and an exhaustive match for the probe's dispatch) and `AnyResponse`. The duplicate-method check is a `const` assertion over `__private::methods_unique(METHODS)`; the compile-fail case calls that function on a list with a repeat, because the macro itself stays private.
- `WireFrame::decode` returns `Ok(None)` for a truncated buffer so a reader can wait for more bytes; `ProtocolError` is `Clone` and `PartialEq`.
- `WaitIdle` (`wait_idle`, answered `Done`) is the request behind `wait_for_idle`. The probe parks it until it is idle, as a long poll is parked.
- `Hovered` carries `picked: bool`, true for the click that picks a node, and its `path` is the node's raw path (the window index, then each child index, joined by `.`), which the client maps with `SemanticTree::by_raw`, because the probe has no inference to name a `NodePath`.

## As built (probe endpoint, client and MCP)

Where the design above could not be built as written on unmodified iced 0.14, or where building it showed a better shape, the code does this instead.

The probe's `remote` feature:

- `Probe` takes four calls rather than three: `subscription`, `update` for its own messages, `root` around each view, and `observe` for each of the app's own messages, because only `update` sees the app's messages and the generation must rise with them or long polls never wake. It cannot read the program's titles, so `set_title` supplies them, and named tasks reach it only when the app also runs on `RemoteExecutor` (`.executor::<RemoteExecutor<iced::executor::Default>>()`). `Remote` and `Probe` share one core, so both answer requests the same way. `Remote::run` opens the endpoint and calls `iced_winit::run`.
- `iced_winit` polls every new task once inside `Executor::enter`, on the event loop's thread, before it spawns what is left (`iced_winit-0.14.1/src/lib.rs:1314` to `1333`). `RemoteExecutor::enter` therefore installs the controller too; without that, a task whose future is ready at once, or a held one, was never seen.
- `iced_winit` is a dependency with its default features (the X11 and Wayland backends, the same as iced's defaults), because winit does not compile with no backend and the probe must build on its own under `--features remote`.
- The probe's `Controller` is installed per thread, and a live app polls its tasks on the executor's worker threads. `Remote<P>::Executor` is therefore `RemoteExecutor<P::Executor>`, which wraps every spawned future so the endpoint's controller is installed around each poll and each drop. All of them share one process-wide `TaskHub`.
- `resolve_task` needs the probe to rebuild `N::Output` from JSON, which it cannot do from a `TypeId`. An app lists the names clients may resolve with `attach(app).resolvable::<Load>()`, which needs `N::Output: DeserializeOwned`; resolving any other name answers `bad_request` saying so. A `TaskOutput::Error` is read as `{"Err": ..}` of the output, so failing a task needs no second registration.
- Removing a rule lets go of every task no remaining rule holds, so a test that forgets `release_task` does not leave the app hanging.
- The probe has no inference, so it cannot follow a guard's node path. A guarded input whose generation is current is applied at once; otherwise the probe collects a fresh tree and applies it only if the window still has a raw node with the guard's bounds (within half a pixel), and answers `stale` if not. The client therefore sends the node's raw bounds, before scrolling, as the guard's bounds.
- The probe sets no timers. A long-poll `snapshot { after }` is parked until the generation rises, and the client gives up on it at its own deadline; the `wait` field is sent but not read. `next_task` likewise.
- A tree is answered with the generation its collection read, not the one current when the recording comes back. The shell runs a collection on the views it has, and an app message already queued at that moment is handled before the recording returns, so labelling the tree with the later generation would make a client wait for a change it has in fact not seen yet. The generation sits in an atomic the collection reads as it runs; this is exact because generations rise only in `update` and the shell rebuilds every view after each `update`.
- The frame count is an atomic the window roots increment on each `RedrawRequested`, so counting frames publishes no message and cannot start a redraw loop.
- Windows are learnt from `window::events()`. A window first met in a collection, whose `Opened` event came before the subscription ran, is asked its size with `window::size`; until a size arrives its `info` is left out of trees (so inference does not clip everything to a zero-sized window) and input to it is not refused as zero-sized.
- `is_minimized` is not consulted; only a reported zero size answers `not_ready`.
- `Inspect` turns pick mode on for one window: the root reports each real pointer move and swallows the left click (press and release), in the base layer and in overlays alike; the probe collects a tree, finds the node drawn last under the pointer, outlines it in a layer above the content, and pushes `Hovered`. `Record` makes the root and its overlay wrapper publish every real pointer and keyboard event with its status, pushed as `Observed`; an overlay reports the events it captures and the root the rest, since only those reach it. Both stop when their client says `bye` or disconnects.
- The OS keyboard fallback is the `os-keyboard` feature, X11 only. `Hello { os_keyboard: true }` is refused without the feature, and on Wayland, where a client can inject keys only through the RemoteDesktop portal: that needs a person to approve each session, which no headless test can do, so neither `ashpd` nor `reis` is used and the iced action in upstream.md remains the Wayland answer. On X11, an input from that client made only of key events goes through XTest over `x11rb`'s pure-Rust connection rather than through `Root`, and `Root` lets real keyboard events through while that client drives. `window::gain_focus` asks the window manager through `_NET_ACTIVE_WINDOW` (winit 0.30.13 `platform_impl/linux/x11/window.rs:1757`), which a bare Xvfb has none of, so the probe reads the window's X id with `window::run` and calls `SetInputFocus` itself before the keys. Keysyms come from the wire key (the unmodified character, or a table of named keys) and are mapped to keycodes from the server's keyboard mapping; the reply's statuses are all `ignored`, because the OS delivers the keys later. `os_keys` and `inject` are pure functions over a mocked `KeyInjector`.
- `synthetic_keys() -> BoxStream<subscription::Event>` is a stream rather than a `Subscription`, because iced-cube's `keys::subscription()` runs every event through one stateful `Tracker` inside its recipe's stream, and a subscription's `map` cannot carry that state; `Subscription::run(synthetic_keys)` gives a subscription for apps that want one. `ProbeState::delivered` publishes each delivered keyboard event, with its status, on a process-wide `KeyHub`, and pointer events are left out. Each stream is an unbounded channel the hub drops once its receiver is gone. `ProbeState::with_keys` swaps in a hub of its own for unit tests.
- The probe writes `icedwright-remote: listening on <path>` to stderr once the socket accepts, and `icedwright-remote: refused: <reason>` when it will not open. `RemoteApp::launch` waits for that line on the child's stderr, which is a wait for a condition and gives the stderr tail for errors; it never polls for the socket file.
- With `ICEDWRIGHT_REMOTE_EXIT_ON_BYE=1`, which the launcher sets, the app exits once its last client says `bye`, so `close` can report a clean exit status.
- Socket and channel threads use an unbounded `futures` channel drained with `ready_chunks(64)`.
- The remote feature's compile-time guarantee, `resolvable::<N>()` needing `N::Output: DeserializeOwned`, has its trybuild case in `tests/compile_fail/remote/`, which runs when the `remote` feature is on.
- `wait_idle` is answered once the hub has no named task running and the probe has no queued, guarded or pending input and no collection in flight. The probe cannot see iced's message queue or whether the last frame asked for another, and a finished task's message may still be on its way to `update`, so an `expect` after `wait_for_idle` is what waits for the task's effect.

`icedwright-remote`:

- `Connection::call_raw` returns `Result<RawReply, RemoteError>`, where `RawReply` carries the reply's `result` and the attachment that followed it, so a closed socket stays an I/O error (which `RemoteApp` turns into `AppExited` when the child has exited) and screenshots reach the caller.
- `RemoteApp::with_connection` takes an `Arc<dyn Connection>` and returns a `Result`, since it says hello. A `FramedConnection` needs a runtime for its reader and comes from `connect` or `launch`.
- `close` returns `Result<Option<ExitStatus>>`: `None` for an app the client connected to rather than launched.
- The driver's clock is `tokio::time::Instant` rather than `std::time::Instant`: it is the real clock in use, `std::time::Instant::now` is a disallowed method in this workspace, and unit tests pause tokio's clock so the 30 second defaults are exercised exactly and at once.
- The no-progress rule: every `settle` takes a plain snapshot bounded by `timeout`; an event loop that does not answer within it gives `NoProgress`. An app that answers but never meets the condition fails with the matcher's own error and nearest match at the deadline.
- An action takes a fresh tree, checks actionability with `icedwright-check`, and sends one `Input` per frame of the gesture, the first guarded. `NotStable` takes another snapshot at once; other retryable states wait for the generation to rise. `stale` is planned again on a fresh tree; for a `Target::Node` from an MCP snapshot it fails with "the app changed, take a new snapshot".
- An action scrolls its target into view first, as the harness does: `icedwright-check`'s `scroll_into_view` gives the offsets, and the client sends, unguarded, the pointer to the middle of each scrollable's viewport and a pixel wheel delta of the distance negated, since iced's scrollable moves by the negated pixel delta. The probe has no `scroll_to` request, so a scrollable whose middle is covered by a nested scrollable gets the wheel in the inner one; up to three rounds are made before the target is checked anyway, and the steps are in `ActionReport::scrolls`.
- `HarnessConnection`, behind the dev-only `harness` feature, answers the protocol from an in-process `Harness` on a thread of its own (a harness is not `Send`). `answer` is the pure mapping onto a mockable `HarnessTarget`. Long polls, `next_task` and `wait_idle` advance virtual time to each wake-up in turn and give up when nothing is left to wake, so nothing waits on the real clock. Windows are numbered in the order they opened, like the probe's ordinals. Releasing or resolving a task by name needs the name registered with `.task::<N>()` or `.resolvable::<N>()`, since the harness's task calls are typed; `inspect`, `record` and the OS keyboard are refused, since a harness has no real pointer and delivers keys to subscriptions itself. It needed two public hooks in `icedwright`: `Harness::raw_tree`, the recording before inference, and `Tasks::typed::<N>`, a typed id from an untyped one. `RemoteHub::add_connection` drives any connection as one more app, which is how `icedwright-mcp`'s tests use it.
- The `icedwright` feature gives `From<RemoteError> for icedwright::Error`: `Check`, `Protocol`, `Io` and `Json` map onto the variants of the same name, and every other variant is kept whole as the source of `icedwright::Error::Other`, so its message and a `downcast_ref::<RemoteError>()` both survive. The `harness` feature turns it on, since it links `icedwright` anyway.
- The prelude carries `expect` whether or not the `icedwright` feature is on. Feature unification would otherwise remove it from every crate in a workspace where one crate turned the feature on; a test that globs both preludes calls `icedwright_remote::expect(..)` by path.
- `focus` clicks the node, and is refused on roles without the `Editable` capability, since a click would activate them.
- `set_value` refuses a value outside the node's reported range or off its step, sends nothing when the node already reads it, and clicks the track at the value's fraction of the range. The protocol has no request to focus a widget, so that click is also what gives a focusable slider the keys: when the node reports a focusable and does not read the value afterwards, as on a timeline placing its steps by time, the client walks it with `icedwright-check`'s `slider::KeyWalk`, the same walk the harness runs ([actions.md](actions.md)). Each arrow, Home or End goes through `keys`, the path `press` uses, so it reaches the widgets through the window root or, for an `os_keyboard` client, through the OS keyboard. After a press the widgets captured, or any press through the OS keyboard, whose statuses are all `ignored` and whose keys arrive after the reply, the client long-polls until the value moves or the per-call timeout passes; a press the widgets ignored is read once. When the walk gets stuck, the track is clicked at the value's point again and the report carries a warning. A spin button (`Editable`) is only clicked, never walked, since its arrows move the caret; the harness fills it instead. The client does not wait for the click itself to show, because the probe replies to an input only after the app has handled the messages it produced. Unlike the harness, `set_value` does not fail when the value is not read back at the end.
- `select_option` clicks the combo box, then the `role=option` with the given name.
- Characters the keyboard layout cannot type would need an input method commit, which `WireEvent` does not carry; typing them is refused.
- `RemoteTasks::next` is `next_task`, because clippy's `should_implement_trait` rejects an inherent `next`. `RemoteExpect::not()` is `std::ops::Not`, for the same reason; the prelude brings the trait into scope.
- `RuleId` and `TaskId<N>` are the client's own types, because the harness's live in the `icedwright` crate, which this crate does not link.
- `RemoteClient` is mocked as `MockRemoteClient` under `cfg(test)` and the `mock` feature, so `icedwright-mcp`'s tests can use it. Its methods are `launch`, `attach`, `close`, `snapshot`, `act` (on a `Target`, a locator or a node from a snapshot), `press`, `expect` and `render`; `wait_for` is `expect` with a timeout. `RemoteHub` implements it for any number of apps.
- `AsyncRemoteApp::expect` runs the blocking retry loop with `block_in_place`, so it needs a multi-thread runtime and refuses otherwise.

`icedwright-mcp`:

- The stdio JSON-RPC is implemented in the crate, one message per line, behind a mockable `LineIo`. Schemas come from `schemars`, parse errors from `serde_path_to_error`, so a bad argument names its JSON path (`click.ref`, `press.key`, `click.modifiers[0]`), and the tool list is an `insta` snapshot.
- Every tool takes an optional `app`, defaulting to the latest app launched or attached.
- An `expect` on a `ref` is turned into a locator of the node's role and exact name, so the node must have a name. An assertion that needs a capability is checked against a ref's role, or a locator's last `role=` step, before anything is sent.
- `generate_test` writes Rust from the recorded steps, with the agent's `element` text as a comment above each action; compiling generated tests in the suite is not wired up yet.
- The stdio session test also runs without a display, against `remote-demo` in a harness through `HarnessConnection`, behind a `RemoteClient` whose `app_launch` adds that connection to a `RemoteHub`.

`remote-demo`, as the display tests found it:

- With one item the list and the item have the same bounds; `stack-annotations` keeps annotations with different roles apart, so the `listitem` exists without any layout change.
- Its main calls `attach(app).resolvable::<Load>().run()`, so clients can resolve `load`, whose name is `remote_demo::gate::Load`. The `os-keyboard` feature builds it with the probe's.
- The demo's `remote` feature also turns on iced-cube's `icedwright-remote`, which turns on its `icedwright` feature, so the binary the display tests launch reports the dropdown's items as menu items and the tests click them by role. The in-process `harness_demo` tests click the item by its text, which works whether or not iced-cube's feature is on in that build. The shortcut is Ctrl+K and adds "Shortcut"; one test sends it through the OS keyboard on X11 and expects the refusal on Wayland, and a second sends it through the window root on either display server and expects the item, which arrives because `cube-keys` merges `synthetic_keys()` into `keys::subscription()`. Every crate in the workspace that uses iced-cube turns its `icedwright` feature on for its tests, so an `--all-features` build unifies nothing the suites did not already expect.

## Open questions

- Should `attach` be the only way in? `Probe` with three calls exists for apps that build their own `Program` or need the probe's messages in their own type. Recommendation: document `attach` and `run` first and keep `Probe` for those cases, since both share `Root` and `dispatch`.
- Can the probe find a window's position for an OS pointer fallback on X11? It can through `window::position`, but on Wayland it cannot. Recommendation: keep the OS fallback keyboard-only on both, so behaviour does not differ between display servers.
- Should the probe encode screenshots as PNG to cut socket traffic? Recommendation: no; raw RGBA keeps the app free of an encoder, and the traffic is local.
- Should `remote-in-release` be allowed at all? A tester may want to drive the exact optimised binary that ships. Recommendation: yes, but it logs a warning at every start, and CI's release job fails if a published artefact was built with it.
- `icedwright-protocol` now carries `RawTree`, which changes whenever annotations gain a field. Should it follow the probe's version line? Recommendation: yes, version it with the probe, since the probe depends on it under `semantics` and a mismatch would split types the same way two probe copies would.
