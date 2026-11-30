---
title: Harness
description: Harness, HarnessBuilder, HarnessConfig<P>, TestProgram, WindowRef, Handle actions and devices.
---

# Harness

`Harness<P>` runs one iced 0.14 program headlessly on its own current-thread tokio runtime, whose clock is paused and starts one virtual day ahead of the real one. Every call blocks the test thread until the app has settled, so a test is a plain `#[test]` function returning `icedwright::Result`. The crate's API is on [docs.rs](https://docs.rs/icedwright); this page covers the types a test meets first and lists where the rest of the crate root is documented.

```rust
--8<-- "todo/tests/first_test.rs:add"
```

## Building a harness

`Harness::new(program)` boots with the default configuration. `Harness::builder(program)` returns a `HarnessBuilder<P>` with one setter per configuration field, and its `build` boots the harness. `Harness::with_config(program, config)` takes a ready `HarnessConfig<P>`, which is what `#[icedwright::test(config = ..)]` hands over.

```rust
--8<-- "windows/tests/common/mod.rs:builder"
```

`TestProgram` is the bound every harness API uses. It is implemented for every `iced_program::Program` whose renderer is headless and whose `Message` is `Clone + Debug + Send + 'static`, so an app's own `program()` function, returning `iced::Application<impl Program<..>>`, qualifies as it is. A helper can return `Harness<impl TestProgram<State = S, Message = M>>`.

`HarnessConfig<P>` has a public field and a builder method of the same name for each setting:

| Setting | Default | What it does |
|---|---|---|
| `size` | the program's own | the main window's logical size |
| `scale_factor` | `ScaleFactor::ONE` | the system scale factor, multiplied by `Program::scale_factor` |
| `max_widget_scale` | `ScaleFactor::ONE` | the largest scale a widget may float at; presses are kept 6 px times this apart |
| `system_theme` | light | the system theme at boot |
| `monitor_size` | 1920 by 1080 | what `window::monitor_size` answers |
| `wall_clock_start` | 2026-01-01T00:00:00Z | the wall-clock time at boot |
| `frame_interval` | 16.667 ms | the virtual time between frames |
| `default_timeout` | 5 s | how long waits wait, in virtual time |
| `hang_after` | `HangAfter::After(HangWindow::DEFAULT)`, 120 s | the real-time hang detector's window, a `HangWindow` that is never zero (`from_secs` and `from_millis` take a `NonZeroU64`, `new` checks a `Duration`), or `HangAfter::Off` |
| `real_clock` | `SystemClock` | the `RealClock` the hang detector reads |
| `platform` | `Platform::X11` | platform quirks the fakes follow; under `Platform::Wayland` winit delivers no file drops |
| `preset` | none | a `Program::presets()` entry to boot from |
| `draw` | `Draw::OnDemand` | `Draw::EveryFrame` draws after every frame, so a widget that panics in `draw` fails the step that showed it |
| `tasks` | none | `TaskRules` that apply from boot |
| `external_source` | none | declares an `ExternalSource` |
| `clipboard` | empty | the `FakeClipboard` at boot |
| `trace` | on failure | the trace configuration |
| `out_dir` | `target/icedwright` | where traces, screenshots and failed snapshots go |
| `variant` | none | the theme, size and scale combination, which also sets the three fields it varies |
| `observer` | none | adds a `StepObserver`, below |
| `headed` | `Headed::Off` | streams steps to studio, below |
| `slow_mo` | none | how long studio shows each headed frame |
| `headed_socket` | `$XDG_RUNTIME_DIR/icedwright/studio.sock` | studio's headed socket |
| `headed_link` | none | a `HeadedLink` to use instead of the socket |

A few environment variables override these once per process, parsed by `EnvOverrides`; [Environment variables](environment-variables.md) lists them. A value that cannot be used is a `ConfigError`. `HarnessConfig` has no `observers`, `fonts` or `renderer` fields yet.

## Moving the app along

`settle` runs every runnable task, message and frame until nothing is left that does not need time to pass. `advance(by)`, `advance_to(at)` and `next_frame` move virtual time, and `advance_until` waits for a condition; [Time](../guides/time.md) explains each. `dispatch(message)` sends a message to `update` as if a task had produced it, and `send(events)` and `send_to(window, events)` deliver raw iced events. `operate` runs a widget operation, `block_on` runs a future on the harness's runtime, and `finish` ends the test, failing if a named task is still held or a soft expectation failed. A harness dropped without `finish` still reports soft failures.

`state()` borrows the program's state, `messages()` returns every `MessageRecord` with its `MessageOrigin`, `diagnostics()` returns each `Diagnostic` (a `Severity` and a `DiagnosticKind`, such as a foreign wake or an unknown variable) and `has_exited()` says whether the app asked to exit. `now()` is the current `VirtualInstant`.

A step that stops making progress for the hang window fails with `HarnessError::Hung`, whose `HangCause` says what it was waiting for. While external sources are declared, `wait_for_external` returns an `ExternalWait`. App code that never returns at all, such as an `update` blocked on a channel nobody fills, cannot be interrupted on the test thread, so a watchdog thread, one per process, aborts the process after `ICEDWRIGHT_WATCHDOG` (120 s by default) and prints "harness aborted: app call did not return" with the test, the step's source line, the app call, the message being applied and every live task. Set `ICEDWRIGHT_WATCHDOG=off` in a debugger session.

## Observing a test

`HarnessConfig::observer(..)` adds a `StepObserver<P>` before boot. Its methods all have empty defaults: `step_started` and `step_ended` (a `StepRecord` with the step's kind, source line, instants and error) for each public step, `event` with the status the widgets returned, `message` before `update` sees it, `task` with a `TaskChange` from one `TaskState` to the next, `settled`, `frame` for every render, and `diagnostic`. Observers run on the test thread in the order they were added.

`HarnessConfig::headed(Headed::Watch)`, or `ICEDWRIGHT_HEADED=1`, streams every step and the frame after it to `icedwright-studio headed` on `$XDG_RUNTIME_DIR/icedwright/studio.sock`; `Headed::Step`, or `ICEDWRIGHT_HEADED=step`, also waits for studio's Continue before each step. `slow_mo(..)`, or `ICEDWRIGHT_SLOW_MO=250ms`, asks studio to hold each frame that long before it acknowledges it. The harness waits for studio's answers and never for a fixed time, and virtual time is unaffected, so a headed run traces the same as a headless one. `headed_socket(path)` picks another socket and `headed_link(..)` takes any `HeadedLink`. With `CI` set, or nothing listening, the test runs headless and says so in one line. In step mode studio can also step into nested steps, and pause a running test before its next step.

`Harness::attach(name, bytes)` adds a file to the test's trace, which studio lists under Attachments. The name must be a plain file name; without a trace the call does nothing. `stop_tracing` drops the trace for the rest of the test and `is_tracing` says whether one is being recorded.

## Finding widgets

`get_by_role`, `get_by_text`, `get_by_label`, `get_by_placeholder`, `get_by_tooltip`, `get_by_test_id` and `get_by_widget_id` return a `Handle<'_, P, R>`: a `Locator` bound to the harness. `locate(locator)` binds any value that implements `IntoLocator`. A handle's `resolve` returns `Resolved`, whose `node` is the matching node of the current `SemanticTree`; `count` counts matches. Actions and `expect` take the handle; [Finding widgets](../guides/finding-widgets.md) and [Locator](locator.md) cover the rest. `tree()` and `tree_of(window)` give the whole tree, and `send_probed` returns `Probed`, the tree and per-layer cursor readings from the interface that handled some events. `page()` is a `Handle<'_, P, role::Window>` on the focused window's root, so `expect(h.page())` and a semantic snapshot of it take the whole window and `h.page().get_by_role(..)` searches inside it; with no window focused it searches every window. `WindowRef::page()` is a named window's root.

## Windows

`windows()` lists open windows, `focused()` the focused one, and `main_window()` or `window(id)` give a `WindowRef`. `wait_for_window(predicate)` waits for a window whose `WindowInfo` matches, and fails with `HarnessError::NoMatchingWindow`, naming the open windows, at the default timeout.

```rust
--8<-- "windows/tests/windows.rs:resize"
```

A `WindowRef` has `id`, `info` (a `WindowInfo` with title, logical and physical size, scale factor, position, mode, focus and theme mode), `requests` (each `WindowRequest` the app made, such as a drag), and the actions `resize`, `force_size`, `set_scale_factor`, `move_to`, `focus`, `request_close`, `hover_files`, `leave_files` and `drop_files`. Its `get_by_role`, `get_by_text`, `get_by_test_id` and `locate` return handles scoped to that window. [Multiple windows](../guides/multiple-windows.md) shows them together; `set_system_theme` changes the system theme for every window that follows it. `render(window)` draws a window into a `Frame`.

## Devices

Most input goes through handles, but `mouse()`, `keyboard()` and `ime()` drive the devices directly. `Mouse` has `move_to`, `down`, `up`, `click`, `wheel`, `leave` and `position`. `Keyboard` has `press(chord)`, `down` and `up` for one `Keystroke`, `type_text`, `insert_text`, `layout(KeyboardLayout)` and `held`, the `ModifierSet` currently down. `Ime` has `open`, `preedit`, `commit`, `close`, `compose` and `requested`; each sending method fails with `ActionFailure::ImeNotEnabled` until a widget in the focused window has enabled the input method, as winit requires. The options types `Click`, `MouseClick`, `ClickCount`, `Drag`, `Hover`, `Type` and `OptionMatch`, and the results `Done`, `ActionReport`, `ActionError`, `ActionFailure` and `Blocker`, are on [Clicking and typing](../guides/clicking-and-typing.md).

## Errors

`Result<T = ()>` is `std::result::Result<T, Error>`. `Error` is `#[non_exhaustive]` and wraps every crate's error with `From`: `HarnessError`, `ConfigError`, action, expectation, locator, snapshot, trace and unit errors among them. `Error::other` wraps anything else that implements `std::error::Error`. [Errors](errors.md) lists the variants and their messages.

## The prelude

`use icedwright::prelude::*;` brings in what most tests use: `Harness`, `HarnessConfig`, `HangAfter`, `Handle`, `TestProgram`, `Result`, `Error`, `expect`, `Locator`, `AnyRole`, `Scope`, `TextMatch`, `role`, `Role`, `Checked`, `has_text`, the free locator constructors `get_by_role`, `get_by_text`, `get_by_label`, `get_by_placeholder`, `get_by_tooltip`, `get_by_test_id`, `get_by_widget_id` and `page`, the macros `sel`, `chord`, `keystroke`, `message`, `task_name` and `assert_semantic_snapshot`, the action options `Click`, `ClickCount`, `Drag`, `Hover`, `Type` and `OptionMatch`, `Chord` and `ModifierSet`, the task types `TaskName`, `NamedTask`, `Fallible`, `TaskId`, `UntypedTaskId`, `TaskState` and `ExternalSource`, `MessageRecord` and `MessageOrigin`, `FakeClipboard`, the snapshot types `Screenshot`, `SemanticOptions`, `Caret` and `Variant`, `NodeMatcher`, `NodeView` and `Outcome` for custom matchers, the test-macro types `Environment`, `Fixture`, `FixtureError`, `Mount`, `Seed`, `TempDir` and `TestOutcome`, `VirtualDuration`, `VirtualInstant`, `Logical` and `ScaleFactor`. It also imports `std::ops::Not` so `.not()` works on expectations.

## Units and geometry

`icedwright::units` re-exports the unit and geometry types from `icedwright-types`, which every icedwright crate shares. `Logical<T>` is a value in logical pixels, the unit of layout and the semantic tree, and `Physical<T>` one in physical pixels, the unit of a `Frame`. The only way between them is multiplying or dividing by a `ScaleFactor`, for any `Scalable` value (`f32`, `Point`, `Vector`, `Size`, `Rect`), so mixing the two does not compile. `Logical::get` and `Physical::get` unwrap the value; `Physical::new` marks one that really is physical; `to_physical_pixels` and `to_logical` round a window size the way winit does.

`ScaleFactor::new(f32)` accepts finite factors from 0.5 to 4.0 and returns `InvalidScaleFactor`, whose `factor` is the rejected value, for anything else; `ScaleFactor::ONE`, `X1_25`, `X1_5`, `TWO` and `THREE` are constants, and `get` reads the factor. `Ratio::new` takes a value from 0 to 1, failing with `InvalidRatio` and its `value`.

`Point`, `Vector`, `Size` and `Rect` are plain `f32` geometry, each built with `new`. `Point::distance` and `Vector::length` measure, `Size::area` and `Rect::area` give areas, and a `Rect` has `position`, `size`, `center`, `contains(point)`, `intersection(other)` and `is_within(other)`.

## Shared types

The `icedwright-types` crate root re-exports the types several crates need, each documented with its topic: `Role`, `ParseRoleError` and `RoleMismatch`, and the states `StateName`, `StateValue`, `Checked`, `CursorSeen` and `ParseStateError`, on [Roles and states](roles-and-states.md); `Chord`, `ChordError`, `Keystroke` and `ModifierSet` on [Clicking and typing](../guides/clicking-and-typing.md); `VirtualInstant` and `VirtualDuration` on [Time](../guides/time.md); `Frame` and `FrameError` on [Snapshots](snapshots.md); `Messages` and `VariantPath` on [Tasks](tasks.md); and the units above, `Logical`, `Physical`, `ScaleFactor`, `Ratio`, `InvalidScaleFactor`, `InvalidRatio`, `Point`, `Vector`, `Size` and `Rect`.

## The rest of the crate root

The crate root re-exports everything a test can name. Each item is documented with its topic:

| Items | Page |
|---|---|
| `Locator`, `AnyRole`, `RoleKind`, `RoleType`, `IntoLocator`, `IntoTestId`, `TestId`, `Scope`, `TextMatch`, `role`, `Role`, `Checked`, `SemanticTree` | [Locator](locator.md), [Roles and states](roles-and-states.md) |
| `Mouse`, `Keyboard`, `KeyboardLayout`, `Ime`, `Click`, `ClickCount`, `Drag`, `Hover`, `Type`, `OptionMatch`, `Done`, `ActionReport`, `ActionError`, `ActionFailure`, `Blocker`, `Chord`, `Keystroke`, `ModifierSet` | [Clicking and typing](../guides/clicking-and-typing.md) |
| `expect`, `Expect`, `ExpectError`, `Soft`, `SoftMessages`, `Mark`, `MessagePattern`, `MessagesExpect`, `ClipboardExpect`, `TasksExpect`, `WindowsExpect`, `StateExpect`, `NodeMatcher`, `NodeView`, `Outcome`, `ValueMatch` | [Expect](expect.md) |
| `Tasks`, `TaskRules`, `TaskInfo`, `TaskState`, `TaskId`, `UntypedTaskId`, `RuleId`, `Spawn`, `ExternalSource`, `TaskName`, `NamedTask`, `Fallible`, `Named`, `task_name` | [Tasks](tasks.md) |
| `FakeClipboard`, `ClipboardWrite`, `Writer`, `WindowRequest`, `Platform` | [Fakes](fakes.md) |
| `MessageRecord`, `MessageOrigin`, `MessageCoverage`, `CoverageFile` | [Exploring and coverage](../guides/exploring-and-coverage.md) |
| `Screenshot`, `RenderOptions`, `Caret`, `Variant`, `SnapshotError`, `Frame`, `fonts` | [Snapshots](snapshots.md) |
| `test`, `suite`, `matrix`, `Fixture`, `FixtureError`, `FixtureSet`, `Environment`, `TempDir`, `Seed`, `TestOutcome`, `RuntimeRef` | [Test macro](test-macro.md) |
| `Mount`, `MountProgram` | [Component tests](../guides/component-tests.md) |
| `Harness`, `HarnessBuilder`, `HarnessConfig`, `TestProgram`, `Handle`, `Resolved`, `Probed`, `WindowRef`, `WindowInfo`, `Diagnostic`, `DiagnosticKind`, `Severity`, `ExternalWait`, `HangAfter`, `HangCause`, `Draw`, `RealClock`, `SystemClock`, `EnvOverrides`, `Error`, `HarnessError`, `ConfigError`, `Result` | this page |
