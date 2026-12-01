---
title: Driving a running app
description: Attach to a real binary through the probe's remote endpoint, and its security.
---

# Driving a running app

`icedwright-remote` drives a real, running iced binary from another process with the same locators, actions and `expect` the harness has. The app opts in with the probe's `remote` feature and three lines in `main`; the test launches the binary, which opens a Unix socket under `$XDG_RUNTIME_DIR/icedwright/`, and every call then travels over that socket.

This is real time, not the harness's virtual clock. Every wait still ends on a condition (a new tree, a node becoming visible), bounded by `RemoteConfig::timeout`, 30 seconds by default. The endpoint is Unix only: on Windows the `remote` feature is a `compile_error!` naming the planned named-pipe transport, and `icedwright-remote` builds but returns `RemoteError::Unsupported` from `launch` and `connect`. The OS keyboard fallback, behind the probe's `os-keyboard` feature, types into X11 only, and is refused on Wayland.

## Opt in from the app

Add a feature to the app's `Cargo.toml` that turns on the probe's:

```toml
[features]
remote = ["icedwright-probe/remote"]
```

Then wrap the program in `main`. This is the `remote-demo` example's whole `main.rs`:

```rust
--8<-- "remote-demo/src/main.rs"
```

`attach` wraps the program in `Remote`, a `Program` whose state is `RemoteState` and whose messages are `Wrapped`: either the app's own message or a `ProbeMessage` from the endpoint. `Remote::run` opens the endpoint and calls `iced_winit::run`, so the app needs no `iced_winit` dependency of its own. The free function `run` is `attach(program).run()` for apps with nothing to register. `resolvable::<N>()` lists a named task whose output a client may supply, which needs `N::Output: DeserializeOwned`; resolving any other task name answers `bad_request`.

With the feature off, nothing from `icedwright_probe::remote` is compiled. This is still a change to production code, and whether to make it is the app owner's call.

### Apps that build their own `Program`

An app that cannot hand its program to `attach`, because it builds its own `Program` or wants the probe's messages inside its own message type, uses `Probe` instead. `Probe::from_env()` returns `None` when the endpoint stays closed, with the reason on stderr. Otherwise it takes four calls from the app:

- `probe.subscription()` in the app's subscription, mapped into the app's message type.
- `probe.update(message)` for each `ProbeMessage`, returning a task to run.
- `probe.observe()` for each of the app's own messages, so clients waiting for the app to change learn that it did.
- `probe.root(window, view, on_probe)` around each window's view.

`Probe` cannot read the program's window titles, so `set_title` supplies them. Named tasks reach it only when the app also runs on `RemoteExecutor`, for example with `.executor::<RemoteExecutor<iced::executor::Default>>()`. `Remote` and `Probe` share one core, so both answer every request the same way.

## Drive it from a test

A test builds a `std::process::Command` for the binary and hands it to `RemoteApp::launch` with a `RemoteConfig`. `launch` sets `ICEDWRIGHT_REMOTE` to a fresh socket path and `ICEDWRIGHT_REMOTE_EXIT_ON_BYE=1`, then waits for the app to print `icedwright-remote: listening on <path>` to stderr; it never polls for the socket file. `RemoteApp::connect(socket, config)` attaches to an app that is already listening instead.

The calls mirror the harness. `use icedwright_remote::prelude::*` brings in `RemoteApp`, `RemoteConfig`, `RemoteError`, `RemoteHandle`, `Result`, `expect`, `role`, `Scope`, `Locator`, `AnyRole`, `TextMatch`, `TaskName`, `Fallible` and the `sel!`, `chord!` and `keystroke!` macros. This compile-checked case uses most of them:

```rust
--8<-- "icedwright-remote/tests/compile_fail/pass_remote.rs"
```

`app.get_by_role(role::TextBox)` returns a `RemoteHandle`, a `Locator` bound to the connection, whose role type gates its actions exactly as `Handle` does in the harness: `fill` needs `Editable`, `check` needs `Checkable`, and the error is the same E0277 with the capability trait's message.

```text
--8<-- "icedwright-remote/tests/compile_fail/fill_on_button.stderr"
```

`app.keyboard()` is a `RemoteKeyboard` with `press(chord)` and `type_text(text)`. `app.tasks()` is `RemoteTasks`: `hold::<N>()` returns a `RuleId`, `next_task::<N>()` waits for the next task of that name and returns a `TaskId`, and `release_task`, `resolve_task`, `fail_task` and `remove` act on them. `resolve_task` only compiles when the output can cross the wire. `app.wait_for_idle()` returns once no named task is in flight and no input is queued, up to the per-call timeout. The probe cannot see unnamed tasks, or a finished task's message on its way to `update`, so this idle is weaker than the harness's: an `expect` after it is what waits for the task's effect. `app.tree()`, `app.render(WindowOrdinal(1))` and `app.windows()` read the latest `SemanticTree`, a `Frame` of one window, and each window's `RawWindowInfo`. `app.close()` says goodbye and returns the exit status, or `None` for an app the test connected to rather than launched.

The `remote-demo` app's `Load` task waits for a line on a socket the test serves, so a test can play the server and decide when it answers:

```rust
--8<-- "remote-demo/src/gate.rs:load-task"
```

Those end-to-end tests open real windows, so they are `#[ignore = "display: ..."]` and run under `scripts/with-display.sh` with `--run-ignored only`.

## How a remote action works

An action takes a fresh tree, checks actionability with `icedwright-check` (the same pure check the harness runs), and sends one input request per frame of the gesture. The first request carries a guard: the generation it decided on and the node's bounds. If the node moved or went before the input landed, the probe answers `stale` and the client plans again on a new tree within the same deadline.

Before it acts, the client scrolls the node into view, as the harness does. `icedwright-check` works out each scrollable's offset, and the client moves the pointer to the middle of that scrollable's viewport and sends a wheel scroll of that distance. The protocol has no request to set a scroll offset directly, so a scrollable whose middle is covered by a nested one gets the wheel in the inner one; the client makes up to three rounds before it checks the node anyway, and lists each scroll in `ActionReport::scrolls`.

`focus` clicks the node and is refused on roles without `Editable`, and `select_option` clicks the combo box and then the option with that name. Characters the keyboard layout cannot type are refused, because the wire has no input method commit.

`set_value` refuses a value outside the slider's range or off its annotated step, then clicks the track at the point the value maps to evenly. On a slider whose steps sit unevenly, such as iced-cube's timeline placing steps by time, that point belongs to another step. The protocol cannot focus a widget directly, but the click gives a focusable slider the keys, so the client then walks it the rest of the way with the arrow keys, reading the value back after each press, with the same walk the harness uses. A test needs nothing extra: `app.get_by_role(role::Slider).name("Moments").set_value(3.0)?` lands on step 3 of remote-demo's timeline, where the click alone would land on step 4.

The keys travel the way `keyboard().press` sends them: through the window root, or through the OS keyboard for a client that asked for it, in which case each press is waited on until the value moves, since the OS delivers keys after the probe replies. If the keys do nothing or overshoot, the track is clicked at the value's point again and the report carries a warning. A slider that cannot take focus, and a spin button, whose arrows move its caret, are only clicked. Unlike the harness, which focuses without a click, drags rather than clicks, fills a spin button and fails when the value is not read back, the remote `set_value` returns once its input is sent, so follow it with `expect(..).to_have_value(..)`.

Two clicks in one place are a real double click here, since a live app's widgets read the real clock. Keys a subscription reads rather than a widget (iced's `keyboard::listen`, iced-cube's `keys::subscription()`) never see input the probe delivers through the window root, because iced 0.14 only broadcasts real input to subscriptions. An app can merge the probe's copy of those keys into its own subscription, as the next section shows, and on X11 the OS keyboard fallback reaches them too. Everything else waits for `window-simulate` to land upstream, and the [Status](../status.md) page tracks it.

`RemoteError` says which way a wait failed. `NoProgress` means the event loop did not answer a snapshot within the timeout, which points at a blocked `update` or a hidden window rather than a wrong locator. `AppExited` carries the exit status and the tail of stderr, and is what `launch` gives for an app that dies before it listens, `NotReady` a minimised or zero-sized window, `Busy` another client holding the window, and `NotListening` an app that never printed its listening line, with the usual causes in the message.

A test that drives a harness and a remote app together can return `icedwright::Result` and use one `?` for both. Turn on `icedwright-remote`'s `icedwright` feature, which gives `From<RemoteError> for icedwright::Error`: `Check`, `Protocol`, `Io` and `Json` become the variants of the same name, and every other `RemoteError` is kept whole inside `icedwright::Error::Other`, where `downcast_ref::<RemoteError>()` finds it. Both preludes export `expect`, so a test that globs both calls `icedwright_remote::expect(..)` by path.

## Keys for subscriptions

`icedwright_probe::remote::synthetic_keys()` is a stream of every key press, release and modifier change a client sends through a window, each after the widgets had it and with the status they gave it. Its items are `subscription::Event::Interaction`s, the same type a subscription recipe reads from its `EventStream`, so a shortcut subscription can merge it into the stream it already reads. Batch `Subscription::run(synthetic_keys)` beside an app's own subscriptions for a plain subscription of the same events. Outside a remote session it yields nothing, and keys sent through the OS keyboard are not repeated in it.

iced-cube apps need no code for this. iced-cube's `icedwright-remote` feature (`cube-keys` on the [Status](../status.md) page) merges the stream inside `keys::subscription()`, ahead of the tracker that turns raw events into shortcuts, so a remote Ctrl+K arrives as the same `keys::Event` a real one would. From iced-cube 0.0.22 its `icedwright` and `icedwright-remote` features depend only on the probe line, so they work with any icedwright release. Only its `icedwright-locators` feature, which adds the component locators in `iced_cube::testing`, pins a matching `icedwright-locator`.

Turn it on with the feature that turns on the endpoint, so a release build carries neither. `remote-demo` does this, and its Ctrl+K shortcut test sends the chord through the window root with no OS keyboard:

```toml
[features]
remote = ["icedwright-probe/remote", "iced-cube/icedwright-remote"]
```

`icedwright-remote` turns on iced-cube's `icedwright` feature too, so the running app's tree has the components' roles and states, the same tree its in-process tests see.

## The OS keyboard

The probe's `os-keyboard` feature sends key events through the operating system instead of the window root, so subscriptions see them. Build the app with it, and set `RemoteConfig::os_keyboard(true)`, which the client asks for when it says hello. Only key input from that client goes this way; clicks still go through the root.

On X11 the keys go through XTest over a pure-Rust X11 connection. The probe gives the window input focus itself first, because a bare Xvfb has no window manager to do it, and every status in the reply is `ignored`, since the OS delivers the keys after the reply is sent. On Wayland the probe refuses the hello: a client can inject keys there only through the RemoteDesktop portal, which asks a person to approve each session, and no unattended test can do that. Without the feature, the hello is refused on both.

## Picking and recording

`AsyncRemoteApp::inspect(window, true)` turns on the probe's pick mode for one window. The window outlines the node under the real pointer and swallows the click that picks it, and each move and pick arrives on `notifications()` as a `Notification::Hovered`. `record(true)` sends every real pointer and keyboard event, with the status the widgets returned, as `Notification::Observed`. Both stop when the client says goodbye or disconnects. Studio's inspector and recorder are built on these two calls.

## Without a display

`HarnessConnection` answers the protocol from an in-process `Harness` on virtual time, so code written against `Connection`, such as the MCP server and studio's inspector, can be tested with no window and no socket. It is behind the dev-only `harness` feature, which also turns on the `icedwright` feature. `HarnessConnection::builder(name, || Harness::new(program()))` returns a `HarnessConnectionBuilder`; `.task::<N>()` lets clients release tasks named `N`, `.resolvable::<N>()` also lets them resolve those tasks with a value, and `.spawn()` starts the harness on a thread of its own, since a harness is not `Send`. Wrap the result in an `Arc<dyn Connection>` and pass it to `RemoteApp::with_connection`.

Each request is answered by `answer`, a pure mapping onto a `HarnessTarget`, which is unit tested against `MockHarnessTarget`; `Served` is what the connection remembers between requests. Long polls, `next_task` and `wait_idle` advance virtual time to each wake-up in turn and give up when nothing is left to wake, so nothing waits on the real clock. `inspect`, `record` and the OS keyboard are refused, because a harness has no real pointer and delivers keys to subscriptions itself.

## Configuration

`RemoteConfig` is a builder. `timeout` bounds each action and `expect` (30 s), `launch_timeout` bounds `launch` (30 s), `hang_after` bounds calls with no condition of their own (120 s), `exclusive_pointer` drops real pointer and keyboard events while a client drives a window (on by default; leave it on), and `keyboard_layout` picks the layout typing is planned against. `os_keyboard` asks for key events to go through the OS rather than the window root, so subscriptions such as `keyboard::listen` see them; the probe refuses it unless the app was built with the `os-keyboard` feature. `RemoteConfig::from_env()` reads one variable, `TIMEOUT_ENV`, which is `ICEDWRIGHT_REMOTE_TIMEOUT` in milliseconds.

## Security

The endpoint is closed unless every one of these holds, and each rule is in `icedwright_probe::remote::decide`, a pure function over a `Startup` value with a unit test per branch:

- The binary was built with the `remote` feature. Without it no endpoint code exists in the binary.
- `ICEDWRIGHT_REMOTE` is set at run time, to `1` for the default path or to a socket path.
- The build has debug assertions, or the probe's separate `remote-in-release` feature is on. A release build without it refuses with `Refusal::Release` and says why on stderr. Never turn `remote-in-release` on for a build you ship.
- For `1`, `XDG_RUNTIME_DIR` is set. The probe never falls back to `/tmp`.

The socket is `$XDG_RUNTIME_DIR/icedwright/<app>-<pid>.sock`, in a directory created with mode 0700, and the socket itself is set to 0600. An explicit path is accepted only if `check_dir` finds its directory owned by this user and not writable by group or others; otherwise the refusal (`NotOwned`, `Writable`) names the directory and its mode. Every connection's peer uid is read with `SO_PEERCRED` and compared with the app's; a peer running as another user is closed without a reply.

One client at a time may drive a window. Others can still read trees and screenshots, and get `busy` if they send input. Clipboard, file dialogs and the network stay real, so a remote test against a real backend should work only in data it creates and deletes.

## Building on the client

`RemoteApp` blocks on its own current-thread runtime, as the harness does, and refuses to start inside another runtime. `AsyncRemoteApp` is the async core, which studio uses; its `expect` needs a multi-thread runtime. `RemoteExpect` is what `expect(handle)` returns, with `not()` from `std::ops::Not`, `timeout(..)` and the matchers; `Assertion` and `ValueMatch` are the check crate's pure assertion types it evaluates, and `ActionReport` is what every action returns.

Underneath, a `Transport` sends and receives frames (`UnixTransport` is the one implementation), a `Connection` makes raw calls and returns a `RawReply` with any attachment, and `ConnectionExt::call` is the typed layer, so `connection.call(Snapshot::default())` can only yield a `SnapshotReply`. `FramedConnection` matches reply ids and fans out notifications over any transport; its `Generation` is the probe's change counter. `RemoteClient` is the object-safe interface the MCP server uses, with `launch`, `attach`, `close`, `snapshot`, `act`, `press`, `expect` and `render`; `RemoteHub` implements it for many apps at once, keyed by `AppId`, describing each with `AppInfo` and starting them from a `LaunchSpec`. A `TreeSnapshot` is a tree with its generation, a `Target` is a locator or a node from a snapshot, and a `RemoteAction` is the action to perform on it. `MockRemoteClient` is generated under the `mock` feature for tests of code built on the client. The crate re-exports `RoleKind`, `RoleType`, `IntoLocator`, `Chord`, `Frame`, `WindowOrdinal` and `RawWindowInfo` so a test needs only this one dependency.

## Inside the endpoint

These types are public so the endpoint's logic can be unit tested with the network mocked, and are of interest only if you are working on the probe. `Root` is the widget wrapped around every window's view; it delivers synthetic events, keeps the synthetic cursor and records which cursor each layer saw. `dispatch` is the pure handler for one request over `ProbeState`, keyed by `ClientId`, returning `Effect`s, and reads each window's queue through a `FeedView`. The socket side is a `Listener` that accepts `Socket`s (`UnixEndpoint` and `UnixSocket` in production), and `serve` runs one connection, sending replies through an `Outbox` and passing `Inbound` items to the app. `decide` returns a `Decision` (`Off`, or `Listen` with a `SocketPlan`) from `Startup` facts, and `check_dir` takes `DirFacts`. Named tasks report to a process-wide `TaskHub` as `TaskEvent`s; `RemoteExecutor` wraps the app's executor so the endpoint's task controller is installed around every poll, and a `Resolver` rebuilds a task's output from JSON for each name `resolvable` registered. Each key event a root delivers is published on the process-wide `KeyHub`, which `synthetic_keys` subscribes to; `ProbeState::with_keys` points a state at a hub of its own for tests. `to_iced` and `from_iced`, in the probe's `wire` module, convert between `WireEvent` and iced's `Event`.

The OS keyboard fallback is in the same module. `os_keys` turns wire key events into X11 keysym presses and releases (`OsKey`), and `inject` sends them through a `KeyInjector`, which under the `os-keyboard` feature is XTest over a pure-Rust X11 connection. `choose_backend` picks the `Backend` from the environment winit used: with `WAYLAND_DISPLAY` set it refuses, because Wayland has no client-side injection and its RemoteDesktop portal asks a person to approve each session; with only `DISPLAY` set it is `X11`.

The wire format these use is on the [Remote protocol](../reference/remote-protocol.md) page, and an agent can drive the same endpoint through [icedwright-mcp](agents-and-mcp.md).
