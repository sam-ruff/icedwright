# Round 2 review: feasibility and determinism

Same lens as round one: can each mechanism be built on iced 0.14 as written, and does any test outcome still depend on real time, thread scheduling or machine load. I re-read every plan file and `review.md`, and checked claims against the sources in `~/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/` (iced_core-0.14.0, iced_runtime-0.14.0, iced_widget-0.14.2, iced_winit-0.14.1, iced_futures-0.14.0, iced_test-0.14.0, iced_renderer-0.14.0, iced_wgpu-0.14.0, iced_tiny_skia-0.14.1, tokio-1.54.1) and `iced-cube/crates/iced-cube/src`.

Most of round one landed well. Two of the fixes have a gap that still lets thread scheduling or real time decide an outcome, so the verdict stays at changes needed, but both gaps are small to close.

## Round-one findings

| Round-one finding | Status | Evidence |
|---|---|---|
| Blocker: blocking-pool work | partly fixed | harness.md, "The executor": `max_blocking_threads(1)`, zero keep-alive and in-flight blocking counted as pending. The count has a start race; see the first blocker below |
| Blocker: 6 px rule compared with the wrong press | partly fixed | actions.md, "Single clicks": per-node history, ancestors included, A-B-A tested. But the history is keyed by `NodePath` and is lost when the path changes, which the plan itself admits; see the second blocker |
| Major: double and triple clicks | fixed | upstream.md no longer has the batched exception, actions.md refuses on every `Click::new` widget, `cube-click-clock` lists all four iced-cube call sites (upstream.md:149), and roadmap.md:45 qualifies iced-cube double clicks |
| Major: zero-delay tooltip leak | fixed for `hover` | harness.md, "Redraws": the `r0`/`r1` bracket makes zero delay an ordinary redraw. The non-zero case has a new gap; see the majors |
| Major: caret blink in the redraw schedule | fixed | harness.md, "Redraws": widget timer redraws go to widgets only, are not broadcast or traced, and never count as pending; `notes` pins it with twenty harnesses |
| Major: `cursor_seen` lost on rebuild | fixed | actions.md:247: probes are read through an operation on the same `UserInterface` before `into_cache`, recorded in `update` only, into a harness-owned table |
| Major: scrim detection | fixed | actions.md:252 to 268: claim corrected, `PossiblyCovered` for overlapping later siblings, and `UnannotatedScrim` from the pointer probe, with the `faults` example |
| Major: foreign-wake verdict | fixed as far as icedwright can go | harness.md and effects.md: a foreign wake is a diagnostic, never an error; the docs say an undeclared source makes a test non-deterministic. The new declaration mechanism has its own problem; see the majors |
| Major: real-time watchdog | fixed | harness.md, "The hang detector": progress-based, 120 s, excludes font loading, rendering and encoding; `Strict` is gone from harness.md. beyond.md:405, testing.md:105, :349 and roadmap.md:18 still mention `ClockPolicy` (minor) |
| Major: app fonts leaking between tests | fixed in design | snapshots.md, "Fonts": one declared set per test binary, loaded once, undeclared fonts fail at `build` or the step. The linker mechanism has a portability problem; see the majors |
| Major: traces not byte-identical | fixed | tooling.md, "Byte-identical between runs": instants as offsets, `Instant { .. }` rewritten in `Debug` text, ids renumbered per harness, `HashMap` output documented |
| Major: app `Instant::now()` silently real | fixed in harness.md, stale in README | harness.md's leak table and the `clippy.toml` fragment; README.md:64 still says timers tokio does not own are "never silently real" |

## Blockers

### The blocking-work count misses a job whose thread has not started yet

Severity: blocker. File: harness.md, "The executor" and the settled test in "The update, view and redraw loop".

The count comes from `on_thread_start` and `on_thread_stop`. tokio runs `on_thread_start` on the new thread, after it has started (`tokio-1.54.1/src/runtime/blocking/pool.rs:758`), while `spawn_blocking` returns to the app's task as soon as the OS thread has been requested (`pool.rs:471` to `488`, `spawn_thread` at `:508`). The awaiting task is then pending. If the harness runs its quiet-round check before the new thread reaches its start hook, it sees zero blocking threads and declares the app settled with the job in flight. That window is a thread start-up, microseconds on an idle machine and milliseconds under load, so `cargo xtask burn` is exactly the condition that opens it. This is the same outcome as the round-one blocker, now hidden behind a race.

Fix, still on stable API: increment the counter in `Builder::thread_name_fn` instead of `on_thread_start`. tokio calls the name function synchronously inside `spawn_thread`, on the spawning thread, before the OS thread exists (`pool.rs:514`, `.name((self.inner.thread_name)())`), so the count is non-zero before `spawn_blocking` returns. Keep the decrement in `on_thread_stop`. Pass the fixed name from inside that function, since `thread_name` and `thread_name_fn` set the same field. A thread that picks up a queued job without exiting keeps the count at one throughout. That holds because with a zero keep-alive an exiting thread decrements `num_threads` under the pool lock (`pool.rs:716`) before a new job can spawn a replacement. Add a unit test that spawns a job from inside a task and checks the count synchronously after `spawn_blocking` returns.

### Click history is lost when a node's path changes

Severity: blocker. File: actions.md, "Single clicks", the paragraph after the `ClickWouldMerge` message.

The plan says so itself: "A node whose `NodePath` changes (its name changed, for example) starts a fresh history entry while the widget keeps its stored click". iced keeps widget state by position in the widget tree, not by name, so a renamed node keeps its `last_click` and the next press is merged or not depending on whether 300 ms of real time passed. This is not rare.

- An unannotated `text_input` reports `TextInput::text`, which is the placeholder only while the value is empty (`iced_widget-0.14.2/src/text_input.rs:1568` to `1575`). Its name comes from the placeholder (semantics.md, names step 6), so typing removes the name and changes the path. "Click the field, type, click the field" is the commonest flow there is, and it lands in exactly the case `ClickWouldMerge` exists to refuse.
- A list row whose content changes after a click ("Garden plan" becoming "Garden plan, edited") changes its path, and iced-cube rows count clicks through `Click::new` (`data/interaction.rs:1043`).

Keying also by `widget_id` and `test_id` covers only nodes that have one. The documented `mouse_area` gap (actions.md:339) is the same problem from another side: an unannotated `mouse_area` with `on_double_click` is invisible, so presses on two different nodes inside it can merge on real time.

Fix: make the comparison identity-free as well. Keep a per-button list of every earlier press, in window coordinates plus the scroll translations of the time, and treat an earlier press as relevant to a new one when it lies inside the current bounds of the target or of any ancestor (and, for the unknown `mouse_area` case, inside the window). Path, `widget_id` and `test_id` keys can stay as an exact fast path, but the geometric test is what decides. For position-insensitive roles, nudge away from every relevant earlier press; for position-sensitive roles, refuse. That makes the outcome depend only on the sequence of presses and the tree, which is what the paragraph already claims, and it closes the `mouse_area` gap rather than documenting it. The `place_press` unit tests should add "click a text box, type so its name disappears, click it again: refused" and "two adjacent nodes inside an unannotated `mouse_area`: the second press is nudged".

## Majors

### A delayed tooltip can still open on real time after any action other than `hover`

Severity: major. Files: actions.md, "Tooltips"; harness.md, "Redraws".

Only `hover` refuses when it produces a `RealDeadline`. But `click`, `drag_to`, `check`, `Mouse::move_to` and every other action that moves the pointer send the same `CursorMoved` to the same widget. A button wrapped in `tooltip(.., delay)` puts the tooltip into `State::Hovered { at: real_now }` when it is clicked. The tooltip then re-checks `at.elapsed() < self.delay` on every mouse event and every `RedrawRequested` it receives (`iced_widget-0.14.2/src/tooltip.rs:219` to `241`), so it reaches `State::Open` (`tooltip.rs:243` to `246`) on whichever later frame comes after the delay has passed in real time. From then on the overlay is in the tree, can cover other widgets, and changes later actionability checks, depending on machine speed. Drawing real-clock redraws on the next frame does not help, because ordinary frame redraws drive the same check.

Fix: make the refusal a property of the step, not of `hover`. Any step whose input leaves a live `RealDeadline` (`t > r1`) fails with `RealClockTooltip`, naming the action and the widget, unless the next event in the same step moves the pointer out of the widget's bounds, which returns the tooltip to `Idle` (`tooltip.rs:237` to `239`). A test that clicks a button with a delayed tooltip then gets the same error on every run. Add a `leaky` test that clicks its 500 ms tooltip's button.

The residual case for `hover`, where one `update` call takes longer than the delay so that `t <= r1` and the tooltip opens, is stated in harness.md as "a refusal can turn into a pass". That is a load-dependent outcome. review.md says the rule stands "without exception", so the lead should either rule this case acceptable in review.md or treat every iced tooltip with a non-zero delay as unsupported until `clock` lands. The second option is decidable only if the delay is visible, and it is not. I recommend the explicit ruling.

### A declared subscription source can keep a failing `expect` running for ever

Severity: major. Files: effects.md, "Work from threads the harness does not own"; assertions.md, retry loop paragraph at line 302; harness.md, "Virtual time".

While a declared source is live, an idle wait calls `wait_for_external` and virtual time stands still. For a one-shot `probe::external` future that ends. For `ExternalSource::Subscriptions` fed by a periodic thread, such as a ticker or a file watcher, every delivery produces a message, the loop settles, the condition is evaluated, the app is idle again, and the wait blocks for the next delivery. The virtual deadline is never reached because virtual time never moves. The hang detector never fires because each delivery is progress (a message applied). So an assertion that should fail runs until CI kills the job.

Fix: an idle wait with a live subscription source waits for at most one delivery after each evaluation that failed. If the condition still fails after that delivery and the app is idle again, the normal rule applies and the wait jumps to its deadline. The verdict then depends on what the next delivery contains, which is deterministic for a source whose sequence is, and the wait always ends. A test that needs several deliveries says so with `ui.wait_for_external()` in a loop, which is already public. Keep the "settle waits" behaviour for one-shots only. Add a `leaky` test: a declared ticker and a condition that never becomes true must fail at the virtual deadline, not hang.

### One blocking thread makes long-lived blocking work hang the harness

Severity: major. File: harness.md, "The executor".

With `max_blocking_threads(1)`, any `spawn_blocking` closure that does not return soon owns the only thread and keeps "blocking work in flight" true for ever. Examples are a worker loop that reads a `std::sync::mpsc` receiver, a `rusqlite` connection kept on a blocking thread, a blocking file watcher, or `tokio::io::stdin()`. `settle` then never settles. Worse, every later `tokio::fs` call and `spawn_blocking` queues behind it. A blocking job that waits for another blocking job's result deadlocks outright. Each case ends in `Hung` after 120 s, which is deterministic but makes such apps untestable, and the docs do not say so.

Fix: give apps a declared escape and say where the limit is. A probe helper, `probe::blocking_worker(name, || ..)`, runs its closure on its own `std::thread` that icedwright owns. That thread is not in the counted pool and is treated as a declared external source, so the source rules above apply. Document that the harness runs ordinary blocking work one job at a time, and that a closure which waits for other blocking work deadlocks under the harness. Add a unit test where a blocking job waits on a channel fed by a later blocking job and must give `Hung`, and the same pattern written with `blocking_worker` must pass.

### `fonts!` through one exported symbol is reliable only in the test binary's own crate

Severity: major. File: snapshots.md, "Fonts".

The mechanism is sound when the macro is invoked in the crate that becomes the test binary: a `tests/*.rs` file, a module it includes with `mod common;`, or a library's `#[cfg(test)]` unit tests. Those are object files, always linked, and the reference from `icedwright` keeps the definition alive through `--gc-sections`. Each Cargo test target is a separate binary, so every `tests/*.rs` file that builds a harness needs its own invocation (a shared `mod common;` per file is fine). The same goes for every doctest, example and tool binary that links `icedwright`, such as studio if it embeds a harness for `HarnessConnection`. The plan covers unit tests and doctests but not the rest.

Two of the claims do not hold in general:

- "Fails to link ... on GNU ld, lld, ld64 and MSVC's link alike." If the invocation sits in a library crate, say a shared `test-support` crate, the definition is inside an rlib, which is an archive with one member per codegen unit. rustc passes crates to the linker dependents first. With GNU ld's single pass, that member is pulled in only if something else in the same codegen unit is referenced. Whether the build links therefore depends on codegen-unit partitioning, which changes between debug, release and incremental builds. lld resolves archive symbols regardless of order and links. The behaviour is not the same on every linker.
- "Two declarations fail with a duplicate definition." That is true for two object files. With one in an object and one in an archive, or two in archives, the linker takes the first and never extracts the other, so one font set silently wins.

Fix: state the rule that the macro must be invoked in the test target itself, never in a library that other targets link. Have `fonts!` also emit a crate-root marker item (`pub(crate) const __ICEDWRIGHT_FONTS: ()`), and have `#[icedwright::test]` reference `crate::__ICEDWRIGHT_FONTS`. A missing or misplaced declaration is then a normal "cannot find value" compile error in the test crate, with no linker in the loop, for every test written with the macro. Keep the exported symbol for plain `#[test]` users, with the restriction documented. Add a CI check that builds a fixture with the invocation in a dependency rlib under GNU ld (`-C link-arg=-fuse-ld=bfd`) and asserts the documented error, so the docs quote what actually happens.

## Minors

- **The caret note in snapshots.md describes the redraw wrongly.** snapshots.md, "The caret", says the redraw that `Focused` causes "is at a real-clock instant ... never counts as work". `text_input` calls `shell.request_redraw()` there (`text_input.rs:1321` to `1327`, the same in `text_editor.rs:705` to `710`), which is `RedrawRequest::NextFrame`. Under harness.md's table that is a frame redraw: it counts as pending, is broadcast to `window::frames()` and moves `generation()`. Because tooling.md renders identically in every trace mode, this is deterministic. But an explicit `render` changes what follows, so correct the sentence and say so.
- **`send_to_widgets(Unfocused)` has side effects beyond the caret.** iced-cube's `column_resize` cancels a resize drag on `Unfocused` (`data/column_resize.rs:304`), and `rich_text_editor` reacts to both events (`forms/rich_text_editor/widget.rs:756` and `:761`). A snapshot taken mid-gesture changes the app. List the known reactors and refuse a `render` with `Caret::Hide` while a mouse button is held.
- **Virtual `Instant` `Debug`.** harness.md derives `Debug` on `time::Instant` over a private `std::time::Instant`, so `Waited`, `MessageRecord` and `Diagnostic` print absolute, per-run values in error reports and in assertions.md's insta snapshots of failure output. Store the offset since boot inside the newtype, or write `Debug` by hand to print `@+1.250s`. The newtype itself works with iced: `to_iced()` gives the `iced::time::Instant` that `Animation` and app state compare against, and `classify` goes the other way. The cost is a second `Duration` type next to `std::time::Duration`, so ship `From<std::time::Duration>` and say which one the prelude exports.
- **Featureless probe dependencies.** ci-release.md:305 has the probe re-export the derives from `icedwright-probe-macros`, so even a featureless release build compiles `syn`, `quote` and `proc-macro2`. README and effects.md:86 still say the featureless probe "depends on `iced_core` alone" and "use[s] only `std`". Either gate the re-export behind a `derive` feature that the `#[derive(TestId)]` users enable, or correct the claim.
- **Task-name declarations do not agree.** effects.md has a declarative `task_name!`, roadmap.md:41 and testing.md:24 a `task_names!` in `icedwright-probe-macros`, and README and ci-release.md a `TaskName` derive. Pick one. The typed design works with the pass-through probe either way, because the output check is in `task`'s signature. effects.md's claim that `task_name!` "rejects a duplicate name ... (it emits a private `const` per name, so two entries with the same string collide)" does not work as written: `macro_rules!` cannot turn a string literal into an identifier. Pairwise `const _: () = assert!(!eq(A, B));` with a `const fn` string comparison can, within one invocation; across invocations nothing can, so document that and rely on `TypeId` for routing.
- **Stale README decisions.** README.md:64, :62 and :65 still say timers are "never silently real", that separate single clicks are moved apart "so iced never merges them", and that the watchdog is 15 seconds; and line 61 still writes `Handle<'h, P>`.
- **Remaining `ClockPolicy` mentions.** beyond.md:405, testing.md:105, testing.md:349 and roadmap.md:18 refer to `ClockPolicy`, which harness.md no longer has.
- **Rewriting ids in `Debug` text.** Renumbering window ids inside message `Debug` text (tooling.md) means matching a pattern such as `Id(3)`, which is ambiguous with any app type printed the same way. Rewrite only where the structured form knows a value is a `window::Id`, and leave `Debug` text alone apart from `Instant { .. }`.
- **The idle check is a heuristic without `tokio_unstable`.** `num_alive_tasks` unchanged over two quiet rounds does not prove that untracked `tokio::spawn` tasks are not runnable; it works because a current-thread tick polls up to `event_interval` ready tasks per round. Say that a chain longer than one tick's budget of uninstrumented tasks can still settle early, and recommend `tokio_unstable` in CI for apps that spawn directly.

## Citations

The round-one corrections are all in place: `daemon.rs:295`, `modifiers.rs:39`, `helpers.rs:699` to `705`, `nested.rs:210` to `226`, `simulator.rs` line 221 in snapshots.md, `text_editor.rs:1079`, the smol executor's module path, the `Runtime` type parameters, `id.rs:40` with `usize`, and the `crates/iced-cube/src` prefix.

New citations checked and correct: `iced_runtime-0.14.0/src/widget/operation.rs:55` (`focus_next`), `iced_wgpu-0.14.0/src/lib.rs:918`, `iced_renderer-0.14.0/src/fallback.rs:278` and `:685`, `iced_test-0.14.0/src/simulator.rs:77`, `:204`, `:265` to `279`, `iced_tiny_skia-0.14.1/src/lib.rs:453`, `iced_core-0.14.0/src/renderer.rs:123`, `tokio-1.54.1/src/runtime/metrics/runtime.rs:249`, `text_input.rs:1409` to `1413`, `stack.rs:278` to `297`, `iced_program-0.14.0/src/lib.rs:112`, and the iced-cube `Click::new` sites in upstream.md:149.

One is wrong: beyond.md:212 cites `iced_test-0.14.0/src/simulator.rs:214` for the hard-coded 2.0 scale; it is at `simulator.rs:221`, as snapshots.md now says.

Verdict: changes needed
