# Upstream changes

icedwright needs nine changes in iced and four in iced-cube. None of them blocks a release. Each has a stated behaviour until it lands, and that behaviour is either a deterministic workaround or a refusal with a fixed error that names the change; no interim behaviour gives an outcome that depends on real time, thread scheduling or machine load. iced-cube is maintained by the same owner as icedwright, so its changes can go in first and in parallel. The iced changes go to the iced maintainers in the order below, smallest and most self-contained first, because a first pull request that is easy to accept makes the larger ones easier to discuss.

Every change has a stable id. roadmap.md refers to changes only by id, and `upstream.toml` at the repository root holds one entry per id with its state and two user-facing sentences ([docs-site.md](docs-site.md), "The Status page and upstream changes"). `cargo xtask docs-check` fails if the ids here and in `upstream.toml` differ.

| Order | Id | Change | Repository | Size | Removes |
|---|---|---|---|---|---|
| 1 | `cube-feature` | the `icedwright` feature and clock injection | iced-cube | medium | missing component roles and states; real-clock reads in iced-cube widgets and the toast timer |
| 2 | `cube-click-clock` | a click counter fed by the app clock | iced-cube | small | the multi-click refusal on iced-cube components |
| 3 | `clock` | replaceable clock behind `iced_core::time::now()` | iced | small | every real-clock workaround in harness, actions and snapshots |
| 4 | `track-caller` | `#[track_caller]` on `Task` constructors | iced | small | anonymous unnamed tasks |
| 5 | `widget-id-as-str` | `widget::Id::as_str` | iced | small | parsing `Id`'s `Debug` form |
| 6 | `overlay-operate` | `Overlay::operate` for iced's overlays | iced | small | invisible pick list and combo box options, tooltips, floats |
| 7 | `operation-transform` | transformations in `Operation::container` | iced | small | the scale bound on click nudges inside scaled `float`s |
| 8 | `role-reports` | role, state and value reports in built-in `operate` | iced | medium | weak inference for buttons, checkboxes, togglers, radios, sliders, text inputs |
| 9 | `window-simulate` | `window::simulate` | iced | small | the remote driver's keyboard fallbacks |
| 10 | `cube-keys` | keys bridge for remote sessions | iced-cube | small | uncaptured keys in remote sessions, before `window-simulate` |
| 11 | `cube-timeline` | `timeline` and `image_compare` components | iced-cube | medium | studio's private stand-ins |
| 12 | `button-focus` | keyboard focus for buttons, checkboxes and togglers | iced | large | the `keyboard-reachable` audit failing every plain button |
| 13 | `accesskit` | AccessKit | iced | large | inference as the main source for plain iced apps |

Each iced change is offered first as an issue describing the problem with a failing test, then as a pull request. Nothing in icedwright, its CI or its examples builds against an unreleased or patched iced: the workspace depends on crates.io iced 0.14 only, and code that uses a change is written when a released iced carries it.

## iced

### Replaceable clock (id `clock`)

The change, in `iced_core/src/time.rs`:

```rust
thread_local! {
    static CLOCK: Cell<Option<fn() -> Instant>> = const { Cell::new(None) };
}

/// The current instant, from the clock installed on this thread or the system's.
pub fn now() -> Instant {
    CLOCK.with(|clock| clock.get().map_or_else(Instant::now, |now| now()))
}

/// Installs a clock for the current thread, returning the previous one.
pub fn set_clock(clock: Option<fn() -> Instant>) -> Option<fn() -> Instant> {
    CLOCK.with(|slot| slot.replace(clock))
}
```

Every widget read of the real clock then calls `time::now()`, and every `.elapsed()` on a stored instant becomes `time::now() - at`:

- `iced_core-0.14.0/src/mouse/click.rs:48`, click counting.
- `iced_widget-0.14.2/src/tooltip.rs:223`, and the `at.elapsed()` calls at `:240` and `:241`, tooltip delay.
- `iced_widget-0.14.2/src/text_input.rs:726`, `:891` to `:1325` and `:1512`, the caret's `updated_at`.
- `iced_widget-0.14.2/src/text_editor.rs:547`, `:708` and `:904`, the same for the editor.
- `iced_widget-0.14.2/src/scrollable.rs:1578`, and the `elapsed()` calls at `:609` and `:611`, the scroll transaction.
- `iced_widget-0.14.2/src/combo_box.rs:463` to `:476`.

Why: these are the only places iced 0.14 reads time other than from `RedrawRequested(now)`, so with the hook set to a virtual clock a headless test of any iced widget is deterministic. The hook is per thread so parallel tests in one process cannot see each other's clocks, and an unset hook costs one thread-local read. The winit shell keeps calling `Instant::now()` for its own redraw instants (`iced_winit-0.14.1/src/lib.rs:726` and `:816`), which is right for a real window.

Before it lands ([harness.md](harness.md) has the full table):

- Separate single clicks: [actions.md](actions.md) keeps every press per button and moves a new one so that no two lie within 6 px in window coordinates or relative to the bounds origin of any node containing both; where position matters (text boxes, selectable text), or no free point remains, it refuses with an error explaining that iced would read the press as a double click. The rule is geometric, so it also covers `mouse_area` and other unannotated widgets.
- Double and triple clicks on widgets that count through `Click::new` are refused with a fixed error. They work on widgets that take time from the app clock.
- A tooltip with a non-zero delay: after every settled turn, the harness checks whether the pointer rests over a trigger waiting on real time and, if so, sends `CursorLeft` before the next frame, whether or not a pointer action put it there; asserting that the tooltip appears is refused at once. A zero-delay tooltip works.
- The caret: its redraws are delivered to widgets without reaching subscriptions, the message log or the trace, and [snapshots.md](snapshots.md) hides or masks it.
- The scroll transaction: every scroll gesture ends with a button release that clears it.
- `combo_box`'s timestamp is only compared for equality (`combo_box.rs:480`), so nothing changes in a test. It is in the change so that every widget clock read goes through one function.

After a released iced carries it: icedwright moves its pinned iced to that release in a change of its own, the harness calls `set_clock` on its thread with the virtual clock, and the workarounds above are deleted, each with the test that pinned it turned into a test that the workaround is gone. There is no feature flag for this in the meantime, because nothing may depend on an API crates.io iced 0.14 lacks.

### `#[track_caller]` on `Task` constructors (id `track-caller`)

The change, in `iced_runtime/src/task.rs`: `Task` gains `location: Option<&'static Location<'static>>`; `Task::perform`, `run`, `future`, `stream`, `sip`, `done` and the crate's `oneshot` and `effect` helpers become `#[track_caller]` and record `Location::caller()`; `map`, `then`, `chain`, `discard` and `abortable` keep the source's location; `batch` keeps the first non-empty one; `Task::location()` reads it.

Why: `Task` holds only a boxed stream and a unit count (`iced_runtime-0.14.0/src/task.rs:21`), so a harness listing pending tasks cannot say where an unnamed one came from. iced's own debugging tools would benefit too, which is the argument to lead with.

Before it lands: unnamed tasks are identified by the `Debug` text of the message whose `update` returned them, their start instant and the messages they produced ([effects.md](effects.md)); `TaskInfo::location()` is `None`. `TaskName::task` records the location for named tasks, and their names are module paths from `task_name!`.

### `widget::Id::as_str` (id `widget-id-as-str`)

The change, in `iced_core/src/widget/id.rs`: `pub fn as_str(&self) -> Option<&str>`, returning the name of a `Custom` id and `None` for a `Unique` one.

Why: `Id` has `PartialEq` and `Debug` but no accessor (`iced_core-0.14.0/src/widget/id.rs:8`), so the semantic tree cannot record the id a widget reports without parsing text meant for humans ([semantics.md](semantics.md)).

Before it lands: the probe's recorder parses the `Debug` form, `Id(Custom("name"))` or `Id(Unique(3))`, where the counter is a `usize` (`id.rs:40`). A unit test pins both forms, so an iced upgrade that changes them fails that test before any user sees a wrong id.

### `Overlay::operate` for iced's overlays (id `overlay-operate`)

The change: `operate` implementations for `iced_widget::overlay::menu::Menu` (`overlay/menu.rs:238`), reporting each option as `text` with its bounds and the hovered option through `custom`; the tooltip bubble (`tooltip.rs:450`), forwarding to its content; `float`'s floating content (`float.rs:276`); and `lazy`'s forwarded overlay (`lazy.rs:352`). `Overlay::operate` already exists and defaults to nothing (`iced_core-0.14.0/src/overlay.rs:41`), and `overlay::Group` already traverses its children (`overlay/group.rs:123`), so this is additive.

Why: a pick list's open menu, a tooltip and floated content are invisible to every operation, so neither `focus_next` nor icedwright's collector can see them ([semantics.md](semantics.md)).

Before it lands: `select_option` against a bare `pick_list` fails with a message naming this change and pointing at the probe's `semantic::options` annotation and iced-cube's select ([actions.md](actions.md)). Tooltip text is absent from the tree, and `get_by_tooltip` says so.

### Transformations in `Operation::container` (id `operation-transform`)

The change: `Operation` gains `fn transform(&mut self, transformation: Transformation, operate: &mut dyn FnMut(&mut dyn Operation<T>))` with a default that calls `operate` unchanged, and `float` calls it around its content. Existing operations keep compiling through the default.

Why: a widget inside a `float` scaled above 1 sees press positions multiplied by the scale (`impl Mul<Transformation> for Click`, `iced_core-0.14.0/src/mouse/click.rs:94`), so a 6 px nudge in window coordinates can be under 6 px for that widget, and operations report bounds without the scale.

Before it lands: [actions.md](actions.md) nudges by 6 px times `HarnessConfig::max_widget_scale`, a `ScaleFactor` that defaults to `ScaleFactor::ONE` and which an app with scaled floats raises. A nudge that cannot fit inside the node at that scale is refused with the same error as any other press that would merge.

### Role, state and value reports (id `role-reports`)

The change, in iced's built-in `operate` implementations:

- `button` (`iced_widget-0.14.2/src/button.rs:257` to `264`) calls `operation.custom` with a small public marker type, `widget::operation::Role::Button { enabled }`, before its container call.
- `checkbox` (`checkbox.rs:464`), `toggler`, `radio` and `slider` report their value through the same marker type (`Checkbox { checked }`, `Toggler { on }`, `Radio { selected }`, `Slider { value, range }`), alongside the label text checkbox already reports.
- The `TextInput` operation trait (`iced_core-0.14.0/src/widget/operation/text_input.rs`) gains `value(&self) -> &str` and `placeholder(&self) -> &str`, since `text` returns the placeholder when the value is empty (`iced_widget-0.14.2/src/text_input.rs:1568`).

Why: inference is the only source for an app that does not annotate, and in 0.14 a button is indistinguishable from a container and a toggler reports nothing ([semantics.md](semantics.md)). A marker type through `custom` asks for no new `Operation` method, which keeps every existing operation compiling. This is the change most likely to need design discussion, so it follows the small ones.

Before it lands: unannotated widgets have the roles and states inference can see and nothing more. Assertions on a state iced does not report fail with `ExpectError::StateUnknown` naming the annotation that would supply it ([assertions.md](assertions.md)), and `to_have_value` on an empty text input says the text may be its placeholder.

### `window::simulate` (id `window-simulate`)

The change, as [remote.md](remote.md) sketches it: `iced_runtime::window::simulate(id, events) -> Task<T>` and `window::Action::Simulate(Id, Vec<Event>)`, which `iced_winit`'s `run_action` appends to its pending `events` (`iced_winit-0.14.1/src/lib.rs:1351`), so synthetic input takes the same path as real input, including the subscription broadcast at `lib.rs:1186` to `1213`.

Why: a probe inside a running app can deliver events to widgets through its root widget, but nothing it does reaches subscriptions, so shortcuts handled by `keyboard::listen` or iced-cube's `keys::subscription()` cannot be driven remotely. The in-process harness does not need this, because it performs the broadcast itself.

Before it lands: iced-cube apps get `cube-keys`; other apps can merge the probe's `synthetic_keys()` into their key subscriptions or opt into OS-level keyboard input on X11. Without either, a key that only a subscription handles reaches the widgets and nothing else, and the guide says so.

### Keyboard focus for buttons, checkboxes and togglers (id `button-focus`)

The change: `button`, `checkbox` and `toggler` keep a focus state, call `operation.focusable` with it, draw a focus indicator, and activate on Space (and Enter for buttons). In 0.14 they have no focus state at all, so `operation.focusable` cannot be called with anything truthful (`iced_core-0.14.0/src/widget/operation/focusable.rs:7` needs `is_focused`, `focus` and `unfocus`).

Why: without it, Tab cannot reach a plain iced button, and the `keyboard-reachable` audit in [beyond.md](beyond.md) fails every one. This changes behaviour and styling for every iced app, so it is proposed as an issue first and only after `role-reports` has landed.

Before it lands: the audit fails plain buttons with a message naming this change and iced-cube's focusable controls (`iced-cube/crates/iced-cube/src/focus.rs`), which already pass. Apps on plain iced allow the rule once at suite level with that reason.

### AccessKit (id `accesskit`)

The change is iced's own roadmap item, and icedwright does not drive it. When it lands, [semantics.md](semantics.md) adds an `AccessKitSource` between iced-cube annotations and inference, and the probe can grow an `accesskit` feature that turns annotations into AccessKit nodes.

Before it lands: annotations, iced-cube's feature and inference, as now.

## iced-cube

### The `icedwright` feature and clock injection (id `cube-feature`)

The change, as [semantics.md](semantics.md) describes: an `icedwright` feature depending on `icedwright-probe = "0.1"` with `semantics` and on `icedwright-locator`; every component reports its role, name and states under it; selectable text attaches `TextGeometry` ([actions.md](actions.md)); typed handles live in `iced_cube::testing`. Apps enable it from dev-dependencies. The probe has its own version line outside icedwright's lockstep, so an icedwright release never gives an app two probe copies (README, review.md).

From iced-cube 0.0.22 the `icedwright` and `icedwright-remote` features depend on the probe line only (`icedwright-probe`, and through it `icedwright-types` and `icedwright-protocol`), so an icedwright release no longer needs an iced-cube release, and this workspace's examples and studio can turn them on: the workspace's `[patch.crates-io]` points the probe line at its own crates. None does yet, because Cargo unifies features across an `--all-features` build of the workspace, so one crate turning a feature on turns it on for studio and every example; they need to pass with iced-cube's annotations first ([remote.md](remote.md)). The locators in `iced_cube::testing` are built on `icedwright-locator` and `icedwright-semantics`, so they moved behind a separate opt-in `icedwright-locators` feature, the only one that pins a lockstep release exactly. The library uses nothing else from those two crates.

The same release routes every widget read of the real clock through one internal function, `iced_cube::time::now()`, which calls `icedwright_probe::time::now()` under the feature and `Instant::now()` otherwise, and calls `iced_core::time::now()` once iced has `clock`. The reads outside tests are `crates/iced-cube/src/data/selectable_text.rs:1111` and `:1174`, `data/calendar/gesture.rs:150`, `data/calendar/time_grid.rs:961`, `primitives/tappable.rs:487`, `forms/rich_text_editor/widget.rs:43`, `overlay/tooltip.rs:291`, and the toast timer at `overlay/toast.rs:587`, which stamps each tick with `Instant::now()` instead of the instant the timer produced. The toast fix is to pass the timer's own instant through (`iced::time::every` yields one under the `tokio` feature), so it is a plain bug fix with or without the feature. Under the feature, the ticker built on `std::thread::sleep` when the `tokio` feature is off (`crates/iced-cube/src/ticker.rs:13`) calls `icedwright_probe::time::real_timer("iced_cube::ticker")`, so the harness refuses it at the step that subscribes, every run.

Why: iced-cube's AGENTS.md already says "a component never reads the clock or the system time zone on its own", and these eight reads break that rule. An app built from iced-cube's toasts, selection areas and tooltips would otherwise run them on real time under the harness.

Before it lands: the harness warns about the real-instant redraw requests these widgets make, and a toast stamped with a real instant never reaches its deadline on the virtual clock, so a test that waits for it to leave fails with the wait's timeout and the diagnostic listed first. Because iced-cube is the owner's, this is first in the order.

### A click counter fed by the app clock (id `cube-click-clock`)

The change: a copy of iced's `click.rs` inside iced-cube, `iced_cube::click::Click::new(position, button, previous, now: Instant)`, taking the instant as an argument, with `now` from `iced_cube::time::now()`. The components that count clicks through iced's `mouse::Click::new` switch to it: `crates/iced-cube/src/navigation/document_tabs.rs:2369`, `forms/rich_text_editor/widget.rs:433`, `data/column_resize.rs:351` and the rows in `data/interaction.rs:1043`. Under the `icedwright` feature each then declares `click_clock(ClickClock::Probe)` in its annotation ([semantics.md](semantics.md)).

Why: `Click::new` reads `iced_core::time::Instant::now()` internally (`iced_core-0.14.0/src/mouse/click.rs:48`), where iced-cube cannot reach it, so these components cannot take time from the app clock until they count clicks themselves.

Before it lands: double and triple clicks on these components get the same fixed refusal as on iced's own widgets ([actions.md](actions.md)). When `clock` lands upstream the copy can call `iced_core::time::now()` through iced's own counter again, and iced-cube decides then whether to keep it.

### Keys bridge (id `cube-keys`)

The change: under a new `icedwright-remote` feature, which enables the probe's `remote`, `keys::subscription()` (`crates/iced-cube/src/keys.rs:82`) merges `icedwright_probe::remote::synthetic_keys()` into its stream ([remote.md](remote.md)). It is a separate feature because `remote` pulls in IPC dependencies that the in-process harness does not need.

Why: it gives remote sessions working shortcuts in every iced-cube app before `window-simulate` exists upstream.

Released in iced-cube 0.0.20 ([iced-cube#20](https://github.com/sam-ruff/iced-cube/pull/20)), on icedwright-probe 0.1.1. The probe half: `icedwright_probe::remote::synthetic_keys() -> BoxStream<subscription::Event>`, behind `remote`, yields each key event a window's root delivered as a `subscription::Event::Interaction` with the status the widgets gave it, which is the item type of the `EventStream` iced-cube's `Listen` recipe already reads. So the iced-cube change is one merge in `Listen::stream`, `stream::select(input, synthetic_keys())`, ahead of the existing `Tracker`, and the same tracker then sees real and remote keys alike. A separate `Subscription::batch` entry would need a second tracker, since a subscription's `map` cannot hold state. Keys sent through the OS keyboard reach the real broadcast and are not repeated in the stream, so nothing is heard twice.

Before it lands: iced-cube shortcuts hear remote keys only through the OS keyboard on X11, or when an app merges `synthetic_keys()` itself through iced-cube's public `keys::Tracker`. `remote-demo` did that until every crate in the workspace that uses iced-cube was ready for its `icedwright` feature; it now turns on `icedwright-remote` under its own `remote` feature ([remote.md](remote.md)). The remote client does not refuse these keys, because it cannot tell which keys only a subscription handles, so a key no listener hears is delivered to the widgets and the `expect` that follows fails on its timeout.

### `timeline` and `image_compare` (id `cube-timeline`)

The change: two generic components in iced-cube's `data` group, each with its docs page, gallery story and feature, as [tooling.md](tooling.md) specifies for studio: a timeline of steps with lanes for tasks, scrubbed with the mouse and keyboard, and an image compare with side-by-side, overlay and slider modes and an outline layer for a rectangle.

Why: studio, the trace viewer, needs both, and iced-cube's rule is that generic widgets live there.

Released in iced-cube 0.0.20, and studio uses both: the trace's step track is iced-cube's `timeline` and the Compare snapshot is its `image_compare`, in all three modes. iced-cube 0.0.23 ([iced-cube#22](https://github.com/sam-ruff/iced-cube/pull/22)) added what the first release left out and studio's stand-in had: steps placed by time (`times`, `end`), long gaps drawn short with a break (`compress_gaps`), a labelled ruler (`ruler`, `ruler_format`) and hover reports (`on_hover`), and studio uses all of them. Studio keeps two widgets of its own that the components leave out: the frame thumbnails above the timeline, and the single-frame view with zoom, pan and the step markers. Its tests turn on iced-cube's `icedwright` feature, and the timeline reports itself as a slider named by its label, "Timeline", whose value is the selected step from 0 to the last. Since iced-cube 0.0.24 the slider's bounds run from the first tick to the last, so an even timeline's value maps evenly onto its ticks, but a timed timeline places its ticks by time, so a value mapped evenly along the bounds lands on the wrong tick. The timeline takes focus, so `set_value` walks it with the keyboard and lands on the step, in the harness and through the remote client alike; studio's tests of what a press does click a tick at its place from `StepTimes::places`. The ellipsis text was not exported in that release, so studio still carries a copy for its action list.

Before it lands: studio carries private stand-ins, a step list with a slider and two images side by side, inside `icedwright-studio`, and deletes them when iced-cube releases the components.

## `upstream.toml`

This is the content `upstream.toml` starts with. The `before` and `after` sentences are the user-facing summaries of each section above; the state starts at `proposed` and moves through `open`, `merged` and `released` as each change progresses.

| Id | Repository | `before` | `after` |
|---|---|---|---|
| `cube-feature` | iced-cube | iced-cube components are inferred like plain iced widgets, and their real-clock reads are warned about. | iced-cube components report roles and states, and read the virtual clock. |
| `cube-click-clock` | iced-cube | Double and triple clicks on iced-cube tabs, rows, column grips and the rich text editor are refused. | They work on the virtual clock. |
| `clock` | iced | Separate clicks are moved apart, double clicks on iced widgets and delayed tooltips are refused, and the caret is hidden in snapshots. | All iced timing follows the virtual clock. |
| `track-caller` | iced | Unnamed tasks are identified by the message that started them. | Every task shows the file and line that created it. |
| `widget-id-as-str` | iced | Widget ids are read from their `Debug` text. | Widget ids are read directly. |
| `overlay-operate` | iced | Pick list options, tooltips and floated content are not in the tree. | They are in the tree. |
| `operation-transform` | iced | Click nudges inside scaled floats assume `max_widget_scale`. | Click nudges use each widget's real scale. |
| `role-reports` | iced | Plain buttons, checkboxes, togglers, radios and sliders need annotations for their role and state. | Their role and state are inferred. |
| `window-simulate` | iced | Remote sessions cannot send keys that only a subscription handles, except to apps that merge the probe's synthetic_keys() or through the OS keyboard on X11. | Remote sessions send any key. |
| `cube-keys` | iced-cube | iced-cube shortcuts hear remote keys only through the OS keyboard on X11, or when the app merges the probe's synthetic_keys() itself. | iced-cube shortcuts work in remote sessions. |
| `cube-timeline` | iced-cube | The studio draws its own timeline, time ruler and image compare with iced-cube's tokens. | The studio uses iced-cube's timeline, placed by virtual time with a ruler and hover previews, and its image compare. |
| `button-focus` | iced | Plain iced buttons, checkboxes and togglers cannot be reached with Tab. | They take keyboard focus. |
| `accesskit` | iced | The tree comes from annotations and inference. | AccessKit nodes are a further source. |

## Interfaces

What this part provides: the thirteen ids above, which roadmap.md, docs-site.md's `upstream.toml` and every "Before it lands" reference in other files use.

What this part assumes:

- [harness.md](harness.md): the clock tables, the redraw kinds, the per-turn delayed-tooltip check, `HarnessConfig::max_widget_scale`, and `icedwright_probe::time::{now, real_timer}`.
- [effects.md](effects.md): `TaskInfo::location()` filled from `Task::location()` when available.
- [actions.md](actions.md): the click-position rule, the multi-click refusal, `hover`'s refusal on a real-clock deadline, the scroll gesture release, and `select_option`'s refusal on a bare `pick_list`; each deleted when its change lands.
- [snapshots.md](snapshots.md): hiding and masking the caret.
- [semantics.md](semantics.md): the `icedwright` feature in iced-cube, `TextGeometry`, `click_clock(ClickClock::Probe)`, the `WidgetId` parse, the role marker type, and the AccessKit source. Its gaps section describes `role-reports` as a marker type through `custom`, not a new `Operation` method.
- [remote.md](remote.md): `window::simulate`, the OS keyboard option, and `icedwright_probe::remote::synthetic_keys()`.
- [tooling.md](tooling.md): the timeline and image compare specifications.
- [beyond.md](beyond.md): the `keyboard-reachable` rule's message.
- [docs-site.md](docs-site.md): its sample `upstream.toml` entry for `clock` uses the `before` sentence above, which says `combo_box` needs nothing.

## Open questions

- Should the clock hook be a `fn()` or a boxed closure? A `fn()` is `Copy`, needs no allocation and is enough for a harness whose clock lives in tokio's runtime context. Recommendation: `fn()`.
- Should the role markers in `role-reports` be a new `Operation` method rather than a type passed through `custom`? A method is easier to discover but breaks every external `Operation` implementation that does not use the default. Recommendation: propose `custom` with a marker type, and accept a method if the maintainers prefer it.
- Should `operation-transform` be folded into `overlay-operate`, since both touch how operations see positioned content? They touch different widgets and either is useful alone. Recommendation: keep them separate, and propose them in the same week.
- Should icedwright ship a patched iced through `[patch.crates-io]` for users who want determinism now? It would split users between two iced builds and leak into their release binaries, and review.md rules out any dependency on unreleased iced. Recommendation: no.
