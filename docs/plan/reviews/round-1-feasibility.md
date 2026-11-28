# Round 1 review: feasibility and determinism

Reviewer lens: can each mechanism be built on iced 0.14 as written, and does any test outcome still depend on real time, thread scheduling or machine load. Every claim below was checked against the sources in `~/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/` (iced_core-0.14.0, iced_runtime-0.14.0, iced_widget-0.14.2, iced_winit-0.14.1, iced_futures-0.14.0, iced_test-0.14.0, iced_graphics-0.14.0, cosmic-text-0.15.0, fontdb-0.23.0, tokio-1.54.1) and against `iced-cube/crates/iced-cube/src` and `outline-desktop/src` as they stand today.

The short version: the architecture is sound and most mechanisms work as described. One determinism hole is a blocker because the plan's main consumer hits it on every document load, and the single-click rule that the README calls safe is not safe as specified. The rest are fixable majors.

## Blockers

### Blocking-pool work makes `settle`, idleness and message order depend on thread scheduling

Severity: blocker. Files: harness.md, "The update, view and redraw loop" and "Clocks tokio does not own"; assertions.md opening paragraph; effects.md, "Ordering".

The idle test is "no input, no messages, no actions, no redraw due, and no instrumented task was polled in the yield round" (harness.md, line 235). A task awaiting `tokio::task::spawn_blocking` (or anything built on it: `tokio::fs`, hyper's DNS resolver) is pending and not polled while the closure runs on a blocking-pool thread, so the harness declares the app idle while work is still in flight. tokio itself knows: in test-util builds every blocking task inhibits auto-advance (`tokio-1.54.1/src/runtime/blocking/schedule.rs:25`), but nothing in the plan consults that. The consequences:

- `settle()` returns before the blocking job finishes, so `h.state()`, `h.tree()`, `messages()` and any snapshot taken next see either state depending on how fast the blocking thread ran.
- assertions.md says an assertion "fails at once" when the app is idle. A `not().to_be_visible()` or a positive `expect` taken at that moment is decided by the race.
- Two blocking jobs started together complete in real-time order, and harness.md line 276 counts wakes from `icedwright-blocking` threads as owned, so their messages reach `update` in an order the plan promises is fixed (effects.md, "Messages reach `update` in the order their actions reach the harness's channel").

This is not hypothetical: outline-desktop loads documents and images this way (`src/app/mod.rs:2303`, `:2372`, `src/app/ops.rs:221`, `:288`), so the plan's flagship migration example is affected on its first click.

Fix, all on stable tokio APIs:

- Build the runtime with `max_blocking_threads(1)` so blocking jobs run one at a time in submission order, which makes their completion order deterministic.
- Build it with `thread_keep_alive(Duration::ZERO)` and count live blocking threads with `on_thread_start` and `on_thread_stop`. With a zero keep-alive the thread exits as soon as its queue is empty, after it has woken the awaiting task.
- Add "no live blocking thread" to the idle test. While the count is non-zero, `settle` waits for it to reach zero (a wait for a condition, not a sleep) and then runs another turn. The stuck-in-app-code detector covers a blocking job that never returns.
- Encode trace PNGs on a plain `std::thread`, not the runtime's blocking pool (tooling.md, "Retention"), so icedwright's own work never counts.
- Add a `blocking` example and test: two `spawn_blocking` reads of different sizes started by one message, asserted in a fixed order, run twenty times in one process and under `cargo xtask burn`.

### The 6 px single-click rule compares with the wrong press

Severity: blocker. Files: actions.md, "Click counting and the real clock"; README, "Decisions already made"; harness.md, clock table first row.

actions.md compares the new press "with the previous press of the same button". But iced widgets keep their own `last_click` indefinitely and only update it when a press lands on them: `text_input` stores `state.last_click` and passes it to `Click::new` on its next press (`iced_widget-0.14.2/src/text_input.rs:752`), `text_editor` the same (`text_editor.rs:1293`), `mouse_area` the same (`mouse_area.rs:384`). `Click::new` merges whenever the stored click is within 6 px and at most 300 ms of real time old (`iced_core-0.14.0/src/mouse/click.rs:48`, `:81` to `:90`).

So "click field A, click button B, click field A again" sends A two presses at the same point, and the B press in between does not trigger a nudge because it is far from A. Whether A sees a double click then depends on whether 300 ms of real time passed between the two A presses: on a fast machine it nearly always merges, under load it does not. `fill` focuses by clicking, so filling the same field twice with any click in between is exactly this case. iced-cube has the same exposure through rows that count clicks with iced's `Click::new` (`data/interaction.rs:1043`, used by `tree`, `virtual_list`, `data_table`, `property_grid` and `json_viewer`), which matters for outline-desktop's tree.

Fix: a widget's stored click is the latest earlier press that landed inside its bounds, and an enclosing `mouse_area` is invisible to operations, so the only safe rule is that each new press is at least 6 px, in the coordinates of every enclosing scrollable, from every earlier press of the same button in the harness's lifetime. Keep the press history in the harness, choose the nearest free point inside the target's visible part, and fail with `ClickWouldMerge` when none is left. That is deterministic, and a 40 by 30 px button still has around thirty usable points. The unit test should feed `Click::new` the sequence A, B, A and assert `Kind::Single` for the third press. Note the limit in the docs and drop it when the clock hook lands.

## Majors

### The double and triple click dispute

Severity: major. Files: upstream.md, opening paragraph, "Replaceable clock" and open questions; harness.md, clock table first row; roadmap.md, milestone 1.

actions.md refuses multi-clicks on targets that count with iced's real clock. upstream.md (lines 3, 55 and 154) still describes the older design: send the presses in one batch and fail with `ClockLeak` if the batch took 300 ms, which it admits "depends on the machine in principle". harness.md line 287 still says "multi-clicks go in one `update` batch", and roadmap.md line 16 ships "double click" in the first milestone without the qualification.

Ruling: actions.md is right and the others must change. A result that flips when a thread stalls for 300 ms is exactly what the owner's rule forbids, and actions.md gives the working alternative (`select_text_range` by keyboard for built-in fields, probe-clock components for the rest). Delete the "one exception" sentences in upstream.md, its open question, and the batch wording in harness.md, and qualify the roadmap entry.

A second problem sits inside the accepted design. actions.md says iced-cube's `document_tabs`, `rich_text_editor` and `column_resize` can declare `click-clock = "probe"` once they read the probe clock, and upstream.md lists iced-cube's clock reads as direct `Instant::now()` calls. But these three count clicks through iced's own `mouse::Click::new` (`navigation/document_tabs.rs:2369`, `forms/rich_text_editor/widget.rs:433`, `data/column_resize.rs:351`), as do the rows in `data/interaction.rs:1043`, and `Click::new` reads `iced_core::time::Instant::now()` internally where iced-cube cannot reach it. iced-cube needs its own click counter, a copy of `click.rs` taking an `Instant` argument, before any of them can make that declaration. Add these call sites to upstream.md's iced-cube change.

### A zero-delay tooltip triggers `ClockLeak(RealInstant)`

Severity: major. Files: harness.md, both clock tables; upstream.md, "Before it lands"; actions.md, `examples/overlays` test.

The plan says the default zero delay "is unaffected". It is affected: on the first hover `tooltip` reads `let now = Instant::now()` (`iced_widget-0.14.2/src/tooltip.rs:223`) and then calls `shell.request_redraw_at(now + self.delay)` for both the zero and non-zero branches (`tooltip.rs:228` to `236`). With a zero delay that is a real instant, before the virtual epoch, so the structural detector fails every hover over every iced tooltip, including the `examples/overlays` test that expects `hover` to open one.

Fix: bracket each `UserInterface::update` with two `RealClock` reads, `r0` before and `r1` after. A pre-epoch `At(t)` with `t <= r1` was already due when the call returned, which is exactly the zero-delay case, and is treated as an immediate redraw with no diagnostic; a pre-epoch `t > r1` is the leak. For zero delay this is exact, because `t` was read between `r0` and `r1` on a monotonic clock. For a delay `d > 0` it misclassifies only if the update call itself took longer than `d`, and the outcome then is that the tooltip opens; state that residual case plainly in the clock-leak page rather than claiming full determinism. Add a test with a zero-delay iced tooltip that hovers it in twenty fresh harnesses.

### The caret blink puts real time into the redraw schedule

Severity: major. Files: harness.md, "Virtual time" and its claim that "frames land on the same instants in every run"; snapshots.md, "The caret".

A focused `text_input` handles every `RedrawRequested(now)` by requesting the next redraw at `now + (500 - (now - focus.updated_at) % 500)` ms (`text_input.rs:1336` to `1350`), and `text_editor` does the same (`text_editor.rs:713` to `726`). `now` is virtual but `updated_at` is real (`text_input.rs:726`, `:891` and fourteen more sites), so the virtual instant of the next redraw depends on real time. These redraws are broadcast to subscriptions, and `window::frames()` is built on that broadcast (`iced_runtime-0.14.0/src/window.rs:208`), so an app animating from `frames()` while a field is focused gets a different number of frame messages, at different instants, on each run. The message log and the trace differ accordingly.

Fix: a redraw delivered because of an `At(t)` request is given to widgets but not broadcast to subscriptions, not counted in `generation()` and not recorded as a trace frame, unless it produced messages or changed layout. A caret redraw does neither, so it becomes unobservable. Frame-boundary redraws (`NextFrame`, `next_frame()`, waits) are broadcast as now. Test it with a focused input plus a `frames()` animation, `advance(3 s)` in twenty harnesses, and equal message logs.

Related, minor: `Caret::Hide` sends `Focused` after the draw, which resets `updated_at` to the real clock and requests a redraw (`text_input.rs:1321` to `1327`, `text_editor.rs:705` to `710`), so taking a snapshot changes what happens next. Note it, and make sure the trace recorder renders frames in every retention mode so `ICEDWRIGHT_TRACE=always` and `on-failure` drive the app identically.

### `cursor_seen` is lost whenever the view is rebuilt

Severity: major. Files: semantics.md, "How an annotation travels"; actions.md, "Hit-testing the topmost layer".

`Semantic` keeps the cursor kind in a `Cell` on the wrapper and deliberately adds nothing to the widget tree. But the wrapper is rebuilt by every `view()` call, and the harness rebuilds every window every turn (harness.md, line 230). If the probing `CursorMoved` produces a message, as a `mouse_area` enter or a hover style message often does, the interface is rebuilt before the tree is collected and the reading is gone. The same applies to `HitProbe`.

Fix: read the probes on the same `UserInterface` instance that handled the `CursorMoved`, through an operation run right after that `update` and before `into_cache`, and store the result in a harness-owned table that `HitProbe` borrows rather than in the widget. Record the kind in `update` only, for mouse events only: `stack::mouse_interaction` calls each layer with the unlevitated cursor (`iced_widget-0.14.2/src/stack.rs:278` to `297`), so recording there as well can overwrite a correct `Levitating` with `Available`. Remote has the same need and the same fix in `Root`.

The overlay half of the mechanism is exact as described: the base layer gets `Cursor::Unavailable` when the overlay reports any interaction under the pointer (`iced_runtime-0.14.0/src/user_interface.rs:270` to `290`), and the root widget sees that cursor directly.

### Scrim detection: semantics.md is right, actions.md is wrong

Severity: major. Files: actions.md, "Hit-testing the topmost layer", last sentence of the third paragraph; semantics.md, "Some consequences inference cannot fix".

actions.md says "`opaque` reports `Interaction::Idle` over its bounds (`helpers.rs:686`), which is how semantics recognises a scrim". It is not. `opaque` forwards `operate` and reports nothing (`iced_widget-0.14.2/src/helpers.rs:648` to `658`), and the `Idle` answer lives in `mouse_interaction` (`helpers.rs:699` to `705`), which no operation calls. `infer` works only from operation calls, so it cannot produce `Role::Scrim`, exactly as semantics.md says. Line 686 is the press capture, not the interaction.

Ruling: inference cannot detect a scrim. The practical result is worse than the text implies. An inferred iced button under a `stack` plus `opaque` scrim passes the paint-order fallback, because the scrim's container is an ignored `Generic` that does not "claim the pointer". The click is then swallowed by `opaque`, which captures the press (`helpers.rs:681` to `683`), and the test carries on with nothing having happened.

Fix: in `obscured_by`, treat any later sibling subtree whose bounds overlap the target and contain the point as a possible cover, since overlapping siblings only occur in a `stack`, `float` or `pin`. For an inferred target, fail with `NotActionable(PossiblyCovered { layer })` naming that subtree and the annotation that would make the check exact, unless `force` is given. That is deterministic and errs towards telling the author. Annotated targets keep the exact `cursor_seen` check. Remove the sentence from actions.md.

### The foreign-wake verdict is itself load-dependent

Severity: major. File: harness.md, "Clocks tokio does not own", third table row and the paragraph after it.

Ruling: yes. Whether a foreign thread wakes a task during a given step, or before the test ends at all, depends on that thread's timing. So "fails the step whenever it happens" means the same test can pass on one run and fail on another, and can fail at different steps. The plan's reasoning, that such an app has no deterministic outcome to protect, is fair, but it makes icedwright's own verdict flaky, which the owner's rule does not allow.

Fix: move as much as possible to structural checks that fail at `build` on every run. iced-cube can export a `const TICKER_IS_TOKIO: bool` that the harness checks, and smol is already caught by the backend check. For the rest, record foreign wakes as a diagnostic and never fail on them mid-test. If a wait later times out with tasks pending that have no tokio resource behind them, the timeout message names the foreign wakes as the likely cause. Document that a foreign-thread source makes a test non-deterministic and that icedwright cannot detect it reliably. The `leaky` test, which joins its thread before the step, stays as a check of the diagnostic.

### The real-time watchdog decides outcomes on slow machines

Severity: major. Files: harness.md, "The real-time watchdog" and `ClockPolicy::Strict`; assertions.md, "slow custom matcher" row and timeout paragraph; actions.md, last edge-case row.

Ruling: a real-time bound is acceptable only as a last-resort hang detector, with a budget no correct test can reach under any load, and its expiry has to read as an infrastructure failure rather than a test verdict. As specified it is more than that. `Error::Watchdog` from the settle and advance loops turns a slow but correct step into a failure. The 15 s budget covers work that is legitimately slow in debug builds: cosmic-text's own docs say building the font system "can take up to a second" in release and ten times that in debug (`cosmic-text-0.15.0/src/font/system.rs:140` to `143`), and the first harness in a process pays exactly that. assertions.md even counts a slow custom matcher against it. `ClockPolicy::Strict` makes `SlowCall` an error, which the plan admits can fail a correct test.

Fix:

- Detect livelocks only with the deterministic turn bound (`NeverIdle`), and remove `Error::Watchdog` from the settle and advance loops.
- Keep the "inside app code since" abort for calls that never return. Give it a default far above any plausible step, such as 10 minutes, start it only inside app code (never during font loading, rendering or trace encoding), and print it as "harness aborted: app call did not return", not as a test failure.
- Drop `ClockPolicy::Strict`, or make it promote `SlowCall` to a warning that CI greps for, never to an error.
- Make the remote display tests use a generous per-call timeout (60 s). Their waits end as soon as the condition holds, so a long ceiling costs nothing on a fast machine, and 5 s is not "long enough to hold under any load" for a cold-started debug binary under Xvfb.

### App fonts leak between parallel tests in one process

Severity: major. Files: harness.md, "Fonts"; snapshots.md, "Fonts"; beyond.md, "Parallelism, sharding and retries".

Font replacement itself works: `font_system()` is a process-wide `RwLock` (`iced_graphics-0.14.0/src/text.rs:116`), `raw()` gives the cosmic-text system (`text.rs:145`), `db_mut()` clears the match cache (`cosmic-text-0.15.0/src/font/system.rs:243` to `246`), and the generic families are set at `system.rs:157` to `159`. The problem is what each harness loads afterwards. Every harness loads its own `Settings::fonts` into the shared database. Under plain `cargo test`, which the owner's projects use (outline-desktop's AGENTS.md), tests run on parallel threads in one process, so whether test B's family lookup finds test A's font depends on which ran first. harness.md admits this and leans on nextest in CI; beyond.md line 172 claims "load order cannot vary between runs", which is only true of the bundled set.

Fix: make the font set a declaration per test binary, not per harness. For example, the test macro or a `icedwright::fonts!` item names the fonts once, every harness checks its program's `Settings::fonts` against that set and fails with the missing names at `build` if any are absent, and nothing is loaded after the first frame of the process. Every order then gives the same database. Correct beyond.md.

### Traces are not byte-identical between runs

Severity: major. Files: tooling.md, "The trace format"; testing.md, determinism rules; ci-release.md, determinism job.

The determinism job compares `steps.jsonl` byte for byte, but several fields carry run-dependent values:

- `EventRecord.event` is `Debug` text, and every redraw event prints `RedrawRequested(Instant { .. })`. The virtual instant is tokio's paused base, which is the real instant at runtime creation, plus the offset, so it differs on every run. Messages carrying an `Instant`, which `iced::time::every` yields, have the same problem.
- `window::Id::unique()` is a process-wide counter (`iced_core-0.14.0/src/window/id.rs:10` to `16`), as is `widget::Id::unique()` (`widget/id.rs:4`, `:19` to `23`). With tests running in parallel threads, a test's window and widget ids depend on scheduling, and they appear in events, messages and `WidgetId::Unique` in stored trees.
- App `Debug` output may iterate a `std::collections::HashMap`, whose order is randomised per process. testing.md's "no unordered map iteration" cannot be promised for app types.

Fix: store events in the structured form the recorder already needs, with instants as virtual offsets from the harness start. Map window ids and unique widget ids to per-harness ordinals in order of first appearance. Run the determinism job under nextest (one process per test) so the counters start fresh. Compare message `Debug` text only after rewriting `Instant { .. }` patterns to offsets, and document that a `HashMap` in a message makes its trace non-comparable.

### Real-clock reads in app logic are silently real

Severity: major. Files: README, "Virtual time is ..." decision; harness.md, leak table second row.

The README says timers tokio does not own are "detected and reported, never silently real". `Instant::now()` or `SystemTime::now()` in app code is detected only if the value reaches a `RedrawRequest::At`. A debounce written as `if now - self.last_edit > 500ms` in `update` never does, and runs on real time without any diagnostic.

Fix: ship a `clippy.toml` fragment with `disallowed-methods` for `std::time::Instant::now`, `SystemTime::now` and `web_time` equivalents, pointing at `icedwright_probe::time`, which is a structural check that gives the same answer every run, as testing.md already does for icedwright's own code. Soften the README sentence to what is actually detected.

## Minors

### Wrong or loose citations

Spot-checked 70 cited lines across harness.md, actions.md, semantics.md, snapshots.md, upstream.md, remote.md, effects.md and tooling.md, including all fifteen iced-cube line references. Most are exact. These are wrong:

- harness.md and README, `iced-0.14.0/src/daemon.rs:124` as the `Program` impl: line 124 is `pub struct Daemon`; the impl is at `daemon.rs:295`.
- actions.md, `keyboard/modifiers.rs:31` for `COMMAND`: line 31 is blank; `COMMAND` is at `modifiers.rs:39`.
- actions.md, `helpers.rs:686` for `opaque`'s `Idle`: that line is the press capture; the interaction is at `helpers.rs:699` to `705`.
- actions.md, `overlay/nested.rs:87` for the nested cursor rule in update: line 87 is inside `draw`; the update rule is at `nested.rs:210` to `226`.
- snapshots.md, `simulator.rs` "line 216" for the 2.0 scale: it is at `simulator.rs:221`.
- actions.md, `text_editor.rs:1075` for `NotAllowed`: that line computes `is_disabled`; `NotAllowed` is at `text_editor.rs:1079`.
- harness.md, leak table: `type_name` of the smol executor names `iced_futures::backend::native::smol::Executor`, a unit struct (`backend/native/smol.rs:5`), not `async_executor`. Match on the module path.
- harness.md and upstream.md, `tooltip.rs:106` "unaffected": the line is right, the conclusion is wrong (see the tooltip major).
- harness.md, `iced_futures::Runtime<HarnessExecutor, mpsc::UnboundedSender<Event>, Event>`: the type parameters are the action type, `Runtime<HarnessExecutor, mpsc::UnboundedSender<Action<P::Message>>, Action<P::Message>>`, as `iced_winit-0.14.1/src/lib.rs:1303` shows.
- semantics.md, `Id(Unique(3))` and `WidgetId::Unique(u64)`: the inner type is `usize` (`widget/id.rs:40`).
- semantics.md and harness.md cite iced-cube as `iced-cube/src/...` in places (`focus.rs:91`, `data/selectable_text.rs:1278`, `ticker.rs:13`); the published source is `iced-cube/crates/iced-cube/src/...`.

### Operation types do not line up

semantics.md and harness.md. `UserInterface::operate` takes `&mut dyn widget::Operation`, which is `Operation<()>` (`iced_runtime-0.14.0/src/user_interface.rs:539` to `543`). `RawRecorder` "implements `Operation<RawTree>`", and `Harness::operate<T>(&mut dyn Operation<T>) -> Outcome<T>` cannot be passed through as written. Adapt with a forwarding wrapper that implements `Operation<()>` and keeps the inner `finish()`, as `task::widget` does with `operation::map` (`iced_runtime-0.14.0/src/task.rs:422` to `434`), and note that every `Operation` must be `Send` (`iced_core-0.14.0/src/widget/operation.rs:20`).

### The idle test only sees instrumented tasks

harness.md, idle definition. A future the app starts with `tokio::spawn` inside a task bypasses `HarnessExecutor::spawn` and `Instrumented`. A round in which only such tasks ran counts as idle. Count them too: compare `Handle::metrics().num_alive_tasks()` (stable) with the instrumented count, and require a round with no polls of either kind, or wrap tokio's spawn hook under `tokio_unstable` when available.

### Window iteration order

harness.md, "Windows" and runtime actions. winit runs a widget operation over windows in `FxHashMap` order (`iced_winit-0.14.1/src/lib.rs:1747`). The harness should fix its own order, by `window::Id` in a `BTreeMap`, for operations, input batches and redraws, and say so, so focus operations across windows are reproducible.

### The probe clock needs the runtime entered around widget code

harness.md, "Boot" and "The update, view and redraw loop". `tokio::time::Instant::now()` reads the paused clock only inside a runtime context. iced-cube widgets read the clock in `update` and `draw`, not in the program's `update`, so the harness must hold `runtime.enter()` around `view`, `UserInterface::update`, `draw` and `operate`, not only around `program.update`.

### The gesture-end release can be captured

actions.md, "Wheel scrolling". The claim that no widget reacts to `ButtonReleased(Other(u16::MAX))` holds for iced_widget, but iced-cube's anchored overlay treats any release as pointer input and captures it when the cursor is over its panel (`overlay/anchored.rs:871` to `880`, `:1002` to `1005`). A scroll inside an open iced-cube popover therefore leaves the base scrollables' transactions open. Send the release with the cursor where the wheel was, and test a scroll inside an open popover.

### `fill` details

actions.md, "Text entry and IME". The commit path works for both built-in fields (`text_input.rs:1290` to `1310` with `editor.paste`, `text_editor.rs:795` to `798` publishing `Edit::Paste`). Two refinements. Select-all by `ControlOrMeta+A` is broadcast to subscriptions, so an app shortcut on Ctrl+A fires during `fill`; for inferred text inputs use the `TextInput::select_all` operation on the focusable ordinal instead. And effects.md fails IME events with `ImeNotEnabled` when the focused window's request is disabled, which would break `fill` on a custom field that takes key text but never requests an IME; say whether `fill` then falls back to `press_sequentially` or errors.

### Remote delivery needs redraws

remote.md, "The root widget". Delivery waits for a `RedrawRequested`, which winit only produces for a window that is mapped and has a non-zero size (`iced_winit-0.14.1/src/lib.rs:785` to `788`), and on Wayland only when the compositor sends a frame callback. A minimised or fully occluded window stalls every request until the ceiling. Detect it (no `frame` increase after a request) and answer `not_ready` with that reason rather than timing out.

### Other notes

- harness.md, "The update, view and redraw loop": `UserInterface::draw` calls `root.overlay(&mut self.state, ..)` (`user_interface.rs:520` to `530`), so drawing is not entirely free of state access. Keep the on-demand default, but phrase the claim as "draw does not change widget state in iced's own widgets".
- roadmap.md milestone 1 lists double click (covered in the multi-click major).
- upstream.md's iced-cube change should list the `Click::new` call sites above alongside the direct `Instant::now()` reads.

## Mechanism rulings

| Mechanism | Buildable on iced 0.14 as described? |
|---|---|
| Annotations through `Operation::custom` with ask-then-reply | Yes. `custom` takes `&mut dyn Any` (`operation.rs:65`), and every wrapper iced ships (`black_box`, `map`, chained operations) forwards it (`operation.rs:233` to `241`, `:335` to `341`, `:393` to `399`). Needs the `Operation<()>` adapter and the persistence fix for `cursor_seen` above. |
| Own paused-clock tokio executor regardless of `P::Executor` | Yes. `Executor` is a small trait (`iced_futures-0.14.0/src/executor.rs:5`), futures are `Send` so a current-thread `Handle::spawn` takes them, and `Runtime::run`, `track` and `broadcast` behave as under winit. Blocked on the blocking-pool fix. |
| Performing runtime actions itself | Yes. The action list in harness.md matches `iced_runtime-0.14.0/src/window.rs`'s `Action` enum and `lib.rs:34`. Fix the window iteration order. |
| Covered-widget detection from per-layer cursors | Exact for overlay versus base. For `stack` only on annotated nodes, and only if read before the rebuild. Inferred stack layers need the possibly-covered rule. |
| Auto-scroll by scrollable position | Yes. `Scrollable::scroll_to` is reachable from any operation with bounds, content bounds and translation (`scrollable.rs:554`), the end-anchor arithmetic is at `scrollable.rs:1712` to `1720`, and a re-read in a second pass detects the anchor as described. |
| `fill` as an IME commit | Yes for built-in fields, with the refinements above. |
| Font replacement in cosmic-text | Yes, with the per-binary font declaration. |
| Remote root widget delivering synthetic events | Yes: `Shell::new`, overlay routing through `overlay::Nested` and redraw-time delivery all exist, and winit handles messages published during a redraw in the same frame (`iced_winit-0.14.1/src/lib.rs:828` to `870`). Subscriptions are out of reach, as remote.md says. |
| `task::widget` for live trees | Yes. `task::widget` (`task.rs:422`) runs over every window's interface before `finish` (`iced_winit-0.14.1/src/lib.rs:1743` to `1760`), and the window markers make the order irrelevant. |
| Trace format | Buildable, but not byte-identical between runs until the instant and id normalisation above is in. |

Verdict: changes needed
