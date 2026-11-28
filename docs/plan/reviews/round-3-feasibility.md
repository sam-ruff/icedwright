# Round 3 review: feasibility and determinism

Same lens as before: can each mechanism be built on unmodified iced 0.14 from crates.io as written, and does any test outcome still depend on real time, thread scheduling or machine load. I read the "Round two" section of `review.md`, re-read the plan files, and checked the new mechanisms against `~/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/` (iced_widget-0.14.2, iced_core-0.14.0, tokio-1.54.1, cosmic-text-0.15.0) and `iced-cube/crates/iced-cube/src`. Following the brief, I raise a blocker or major only where an implementation would break or a determinism guarantee would fail.

There are no blockers left. Three majors remain, and each needs a few lines in one file rather than a redesign.

## Round-two findings

| Round-two finding | Status | Evidence |
|---|---|---|
| Blocker: blocking count missed a job whose thread had not started | fixed | harness.md:478 to 487 counts in `thread_name_fn` and decrements in `on_thread_stop`. I checked the pool: the name function runs on the spawning thread inside `spawn_thread` (`tokio-1.54.1/src/runtime/blocking/pool.rs:514`) before `spawn_blocking` returns. A job queued while the single thread is alive is picked up by that thread (`pool.rs:657` to `662`, the `num_notify` path at `:676` to `685`). An idle thread with a zero keep-alive times out and leaves the pool under the lock (`:690` to `695`, `:716`) before `before_stop` runs (`:766`). A replacement spawned in that gap raises the count before the old thread lowers it, so the count is never zero while work is queued or running |
| Blocker: click history lost on a path change | partly fixed | actions.md:314 to 316: identity-free, per button, every press of the test, window and scrollable-content points, `mouse_area` covered. One coordinate frame is missing; see the first major |
| Major: delayed tooltip opening after non-hover actions | partly fixed | actions.md:359 to 365 and harness.md:566: `CursorLeft` after any pointer action that ends on a trigger with a real-clock deadline, and assertions on a delayed tooltip are refused, at once. A trigger can still arrive under a resting pointer without a pointer action; see the second major |
| Major: a periodic external source keeping a failing `expect` alive | partly fixed | effects.md:317, assertions.md:321 and harness.md's hang detector: deliveries from declared sources are not progress. The progress list still counts the messages those deliveries cause; see the third major |
| Major: long-lived blocking work hangs the harness | fixed | harness.md's hang detector gives `Hung { cause: BlockingWork }` with the two supported patterns, and effects.md:317 makes a declared external source the home for worker loops; testing.md:114 pins it |
| Major: `fonts!` through an exported symbol | fixed | The symbol design is dropped. snapshots.md, "Fonts", proves fallback can change another test's pixels; I checked every cosmic-text citation below. Visual snapshots then need a process per test, detected from nextest's environment, with fixed errors under `cargo test` |

## The cosmic-text evidence

snapshots.md's argument is correct against cosmic-text 0.15.0:

- `shape.rs:203` to `210` records glyph id 0 as missing, and the loop at `shape.rs:325` to `336` keeps taking fonts from the fallback iterator until nothing is missing.
- `font/fallback/mod.rs:459` to `472` ends the iterator with every remaining face in the match list, skipping only forbidden families.
- The match list is every face passing `Attrs::matches` (`system.rs:326` to `335`). `matches` accepts any face with the same style and stretch, and any face whose PostScript name contains "Emoji" (`attrs.rs:323` to `327`), whatever its family.
- `db.query` moves the in-family nearest weight to the front (`system.rs:341` to `357`), and ties sort by `FontMatchKey`, with the fontdb id last (`system.rs:18` to `23`, sort at `:338`).

So a font loaded by another test in the same process can change glyphs and widths of text that names a bundled family. The ruling's "process per test" branch applies, and the plan takes it. Under `cargo test` the database is exactly the bundled set, so layout, click points and semantic snapshots are order-independent there too. That is deterministic.

## Majors

### Click separation misses widgets that measure presses relative to their own bounds

Severity: major. File: actions.md, "Click counting and the real clock", paragraph at line 314.

actions.md says the scrollable "is the one widget that offsets its content's cursor", and that relayout "moves the widget but not the absolute points `Click::new` compares". That is not true of `text_editor`. It passes `cursor.position_in(bounds)` minus its padding, a point relative to its own bounds, to `Click::new` (`iced_widget-0.14.2/src/text_editor.rs:1289` to `1297`). If the editor moves between two presses, two presses 6 px or more apart in window and content coordinates can be the same point to the editor. Content can appear above it, such as a formatting toolbar that shows on focus, an error banner or a resized sibling. The editor then sees a double click whenever the presses are under 300 ms apart in real time, and it is a position-sensitive target, which is exactly the case the rule exists to refuse. A `canvas` program that counts clicks from `cursor.position_in(bounds)` has the same exposure. review.md's ruling already names the missing frame: "relative to the bounds origin of any node that contains both".

Fix: for each press, also record the point relative to the bounds origin of the pressed node and of each of its ancestors at the time of the press. Compare a new press with an earlier one in the same kind of frame, meaning window with window, the same scrollable's content with itself, and the same node's origin with itself. Match nodes geometrically, as any node containing both points, so identity is still not needed. Keep the existing tests, and add one to `place_press`: press a `text_editor`, insert a 20 px row above it, press 20 px lower in window coordinates, and expect the press to be refused.

### A delayed tooltip trigger can arrive under a resting pointer

Severity: major. Files: actions.md, "Tooltips with a delay"; harness.md, "Redraws", line 566.

`CursorLeft` is sent only "after any pointer action that ends there". But the trigger can move under a pointer that is resting on something else, with no pointer action at all: a click deletes a list row and the next row, which has a delayed tooltip, slides up under the pointer; a dispatch, a resolved task or an `advance` relayouts the view. The tooltip then sees the cursor over it on the next mouse event or `RedrawRequested` (`tooltip.rs:219` to `236`), moves to `Hovered` with a real instant, and opens on whichever later frame finds the delay passed in real time (`tooltip.rs:240` to `246`). That depends on machine speed, and the open overlay then changes later actionability checks. The same applies if a step ends with the pointer still on a trigger because a refused or failed action left it there.

Fix: check `real_clock_deadline` at the end of every turn that delivered a redraw, not only after pointer actions. Whenever a deadline is live and the pointer is in the window, send `CursorLeft` as the turn's last event and record it in the report or trace. That is deterministic for the same reason the action rule is: the decision depends only on what the turn's events did. Add a test to the `leaky` app: click a row's delete button so a row with a 500 ms tooltip moves under the pointer, then assert in twenty runs under `cargo xtask burn` that the tooltip is not in the tree.

### "Deliveries are not progress" still lets the messages they cause reset the detector

Severity: major. File: harness.md, "The hang detector"; effects.md:317; assertions.md:321.

The detector's progress list is "no task polled to completion, no message applied, no frame delivered, no blocking job finished", with "deliveries from declared external sources are not progress" added. Taken literally, a delivery is excluded but its consequences are not. Each tick from a periodic source wakes the subscription, which applies a message, which may return a task that completes, after which the next settle delivers a frame. Every one of those resets the window, so a failing `expect` on a periodic source still runs for ever: the round-two problem in a new place.

Fix: while a wait is blocked in `wait_for_external`, measure the no-progress window from when the wait started, and let only work that does not descend from a delivery reset it. The harness can tell which work does: a message's `Origin` names the task or subscription it came from, tasks spawned by `update` for such a message inherit that origin, and frames delivered in the same turn carry no progress of their own. An implementation that cannot track descent should use the simpler rule: no progress at all resets the window during an external wait, so an `expect` waiting on declared sources has at most `hang_after` of real time. Either way, state the rule in harness.md. The `retry` test in assertions.md:387 should script a source whose every delivery produces a message and a finished task, and still expect the no-progress failure.

### The `iced-clock` feature breaks every `--all-features` build

Severity: major. Files: harness.md:595 and :807; ci-release.md:65, :68, :95, :97, :157 and :230.

harness.md defines `iced-clock`, which "builds only against an iced that has `set_clock`". crates.io iced 0.14 has no `iced_core::time::set_clock` (`iced_core-0.14.0/src/time.rs` re-exports `web_time` and defines only duration helpers). The plan pins exactly that iced. ci-release.md runs clippy, nextest, doc tests, docs and the compile-fail job with `--workspace --all-features`, so every one of those jobs fails to compile, as does `cargo doc --all-features` on docs.rs. This also cuts against the owner's ruling that icedwright works on unmodified iced, because the only way to build with the feature is a patched iced.

Fix: do not declare the feature until a released iced has the hook. Keep the code path described in upstream.md as the plan for that release, and keep harness.md's interim behaviour as the shipped behaviour. If a placeholder feature is wanted anyway, list it under `cargo hack --exclude-features` and replace `--all-features` with an explicit feature list in every job. The first option is simpler.

## Minors

- **Fork builds survive in four files.** review.md:119 drops every `[patch.crates-io]` entry for iced and the scheduled job that builds against fork branches. The job is still described at upstream.md:23, testing.md:338, ci-release.md:286 (with the `--config patch.crates-io.iced_core.git` override) and roadmap.md:148 ("the scheduled `pending upstream` check has been building against the fork branches"). Nothing in the product needs a patched iced, but these lines contradict the ruling and should go.
- **Overlay-based tooltip classification can be fooled within one batch.** harness.md:566 records a deadline when a step "left a real-clock request and opened no new overlay". If, in the same batch, a delayed tooltip enters `Hovered` and an unrelated overlay opens (a hover-opened menu), the delayed one is taken for zero-delay and no `CursorLeft` is sent. Count overlay nodes per trigger by position (the zero-delay tooltip's overlay is anchored to its trigger's bounds), or send `CursorLeft` after every non-`hover` action that left any real-clock request, which costs nothing in determinism.
- **Cross-frame comparisons.** actions.md:314 says two presses conflict when "any recorded point of one is within 6 px of any recorded point of the other", which also compares a window point with a content point. That is deterministic but refuses or nudges presses that no widget would merge. Compare like frames only, which the first major needs anyway.
- **Press exhaustion.** Every earlier press of the test counts, so a small button clicked many times eventually has no free point and fails with `ClickWouldMerge`. That is deterministic, but the limit (roughly area divided by 36 px²) belongs in the error text and the guide.
- **Fonts loaded by non-harness code under `cargo test`.** A plain `iced_test::simulator` test in the same binary loads fonts into the shared database (`iced_test-0.14.0/src/simulator.rs:421` to `425`). Whether that happens before a harness test depends on scheduling. `ensure_loaded` runs once, so later loads go unnoticed. Have each harness compare `font_system().read().version()` with the version `ensure_loaded` left. On a mismatch under `cargo test`, refuse the harness's visual snapshots for that process with the same fixed error, and say in the docs that mixing `iced_test` tests with icedwright tests in one binary needs nextest.
- **Doc tests run under `cargo test`.** ci-release.md:97 runs doc tests with `cargo test --doc`, where visual snapshots are refused. Any doc example that takes a visual snapshot must be `no_run`, or be included from an `examples/` test that nextest runs. docs-site.md already includes samples from compiled files, so this only needs a line in testing.md.

## Unmodified iced

Apart from the `iced-clock` feature and the stale fork-build lines, nothing in the plan needs a patched iced. Every interim behaviour (click separation, the multi-click refusal, real-clock redraw handling, caret hiding, the gesture-end release for scroll transactions, `Debug` parsing of `widget::Id`, the pick-list refusal, the remote keyboard fallbacks) is built from public iced 0.14 API that I checked in rounds one and two. The iced-cube changes (`cube-feature`, `cube-click-clock`) are in the owner's own crate and do not touch iced.

Verdict: changes needed

## Confirmation

I checked the plan files against the "Round three" rulings in review.md.

- **Click separation:** fixed. actions.md:319 to 320 records each press's offset from the bounds origin of every node that contained it, with no node identity involved. Window points are compared only with window points, and content points with content points. actions.md:503 adds the moved `text_editor` case.
- **Delayed tooltips:** fixed. harness.md:572 and actions.md:371 run the check after every settled turn, with or without an action. A trigger under the resting pointer whose tooltip overlay is not open gets `CursorLeft` before the next frame. Only an overlay anchored under the pointer counts, so an unrelated overlay opening in the same turn cannot hide a delayed tooltip. This is sound against iced: a delayed tooltip re-requests a real-clock redraw on every turn while it is `Hovered` (`tooltip.rs:240` to `241`), and `CursorLeft` returns it to `Idle` (`tooltip.rs:237` to `239`) whatever real time has passed. Tests are at actions.md:506 and harness.md:746.
- **External sources:** fixed. effects.md:313, assertions.md:327 and :393 give a waiting `expect` a fixed 120 s real-time ceiling, counted from the start of the wait and reset by nothing, including the messages, tasks and frames that deliveries cause.
- **`iced-clock`:** fixed. The feature is gone (harness.md:601, upstream.md:67), so the `--all-features` jobs compile against crates.io iced.
- **Fork-build job:** fixed. No pending-upstream step remains in upstream.md, testing.md, roadmap.md or ci-release.md, and ci-release.md:476 states that no job patches iced.

Nothing anywhere requires a patched iced. The only `[patch.crates-io]` block (ci-release.md:331 to 336) points the four probe-line crates at their own workspace paths, and `iced` stays a plain `"0.14"` requirement. I found nothing new that would break an implementation or a determinism guarantee.

Verdict: approve
