---
title: Time
description: Timers, debounces, frames and advance on the virtual clock.
---

# Time

A test of a toast that disappears after four seconds finishes in a fraction of a real second, because the harness runs the app on a paused tokio clock that moves only when the test or a waiting `expect` moves it. The example motion app's clock ticks once a second; three seconds of `advance` give exactly three ticks, and `settle` gives none.

```rust
--8<-- "motion/tests/time.rs:ticks"
```

The clock starts one virtual day ahead of the real one, so the harness can tell an instant it handed out from one the app read from `Instant::now()`. But that is all it can do about the real clock: app code that reads `std::time::Instant::now()` gets real time, and no harness can move it. Read time from the instant a redraw or `window::frames()` delivers, take a clock through your own trait, or call `icedwright_probe::time::now()`. Clippy's `disallowed-methods` lint, with `std::time::Instant::now` listed in `clippy.toml`, keeps the real clock out of app code.

## How the clock moves

`settle()` runs everything that is runnable now (messages, tasks, blocking work, redraws due at this instant) and returns without moving time. Every action and every `advance` settles before it returns.

| Call | What it does |
|---|---|
| `h.advance(d)` | moves `d` forward, firing every timer and frame on the way at its own instant |
| `h.advance_to(t)` | the same, to an absolute `VirtualInstant` |
| `h.next_frame()` | moves to the next frame boundary and delivers a frame to every window; the trace records it as an advance |
| `h.advance_until(deadline, condition)` | settles and checks `condition` after each settle, moving time only when nothing is runnable, until it holds or `deadline` passes; returns `Waited` |
| `h.now()` | the current `VirtualInstant` |
| `h.wall_clock()` | the virtual wall clock, 2026-01-01T00:00:00Z at boot unless `HarnessConfig::wall_clock_start` changes it |
| `h.next_wake_up()` | the next `WakeUp` the harness itself will make: a `WakeKind::Frame` or a `WakeKind::WidgetTimer` |
| `h.classify(instant)` | which `Clock` an `iced::time::Instant` from app state came from: `Clock::Virtual(at)` or `Clock::Real` |

Frames fall on boundaries of the frame interval, 16.667 ms unless `frame_interval` sets another. motion's tests use 10 ms, so the instants they name, such as 3.99 s, are frame boundaries. tokio's timers have millisecond resolution, which a 60 Hz interval does not divide. A frame is drawn only while some window asks for one: an animation that keeps asking makes `advance` step every frame on the way, while `settle` returns at once.

```rust
--8<-- "motion/tests/time.rs:spinner"
```

`next_wake_up` lists only the harness's own frames and widget timers. tokio does not expose its timer queue, so an app's `tokio::time::sleep` is not listed, although `advance` fires it at its instant.

Exact instants are testable. The toast is shown at 3.99 s and gone at 4 s; the extra `next_frame` is there because the click's own frame was already out, so the toast counts from the next one.

```rust
--8<-- "motion/tests/time.rs:toast"
```

## Waiting without advancing

`expect` moves time for you. It checks, and when the check fails and something could still change (a timer, a frame, a task), it advances to that next thing and checks again, up to its timeout, 5 seconds of virtual time by default. When nothing could change, it jumps straight to the timeout, so a failure costs no real time, and the report says from when the app was idle. So most tests never call `advance`: they act, then expect. The [Assertions](assertions.md) guide covers `timeout` and `during`.

## Durations and instants

`VirtualDuration` and `VirtualInstant` are their own types, so a real `std::time::Instant` cannot be passed where a virtual one is wanted, and the compiler says so. Build a duration with `VirtualDuration::from_secs`, `from_millis`, `from_micros` or `from_nanos`, or from a `std::time::Duration` with `From`. Read it with `as_millis` or `as_std`, and combine with `saturating_add`, `saturating_sub` or `checked_sub`. An instant is measured from boot: `since_boot()`, `duration_since` and `checked_duration_since`. Instants and durations add and subtract with the usual operators.

## Timers icedwright does not own

A few clocks are outside tokio's, and each is caught rather than left to run on real time.

A window that asks for a redraw at a real-clock instant (iced's caret blink does) is drawn on the next frame instead, never counted as pending work, and noted as a `RealClockRedraw` diagnostic. `h.real_clock_deadline(window)` returns a `RealDeadline` with the count of those `redraws` and of `tooltip_leaves`, the times the pointer was moved off a delayed tooltip.

An app whose iced time backend is not tokio (iced's default executor is `smol` without the `tokio` feature) fails at boot with `NonTokioTimeBackend`, whose message gives the `Cargo.toml` line to add. A component that runs its own ticker thread should call `icedwright_probe::time::real_timer("name")`; under a harness the step that creates it fails with `RealTimer`, and outside one the call does nothing. The leaky example app plants each of these.

The one real-time limit is the hang detector. It fails a step only when nothing at all has progressed (no task finished, no message, no frame) for 120 seconds of real time, set with `HarnessConfig::hang_after`. `Waited` reports where a wait ended, since when the app was idle, the external sources it waited on and whether it reached their fixed real-time ceiling, as [Tasks and side effects](tasks-and-side-effects.md) describes.

## Reading the clock from components

`icedwright_probe::time::now()` and `system_now()` are the probe's clock functions for components such as a click counter or a custom animation. Without the probe's `control` feature they are the real clock. With it, a harness calls `install` once per process with functions that read the calling thread's virtual clock, so every test thread sees its own harness's time. Widgets annotated `.click_clock(ClickClock::Probe)` whose counters read `now()` can take double clicks in tests, as [Clicking and typing](clicking-and-typing.md) explains.
