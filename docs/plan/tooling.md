# Tooling: traces, studio, inspector, recorder, review and headed mode

A failing icedwright test leaves one `.iwtrace` file under `target/icedwright/traces/`, a zip holding every step the test took: the input events, the messages they produced, the tasks that started and finished, the semantic tree and a frame before and after, the virtual instant of each step relative to boot, and the line of the test that caused it. Two runs of the same test produce byte-identical traces apart from one member holding real timings, which is how the determinism check compares them. `icedwright-studio` opens that file. The same binary attaches to a running app through the remote endpoint (see [remote.md](remote.md)) to suggest locators for whatever is under the pointer and to record a session as Rust test code, and it shows changed visual snapshots for `cargo icedwright review`. Headed mode is a fourth view in the same app: the test keeps running headlessly inside the harness and streams its frames to studio, because a second winit event loop inside a test process is not possible (winit 0.30.13 `src/event_loop.rs:119` returns `EventLoopError::RecreationAttempt` on the second loop).

## Public API

Tests rarely touch tracing directly. The test macro and the harness turn it on, and the environment decides what is kept.

```rust
// icedwright_trace, re-exported as icedwright::trace
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TraceMode {
    Off,
    #[default]
    OnFailure,
    Always,
}

/// A builder with typed fields. The environment overrides only mode, output directory and size cap.
#[must_use]
#[derive(Debug, Clone)]
pub struct TraceConfig { /* private fields */ }

impl TraceConfig {
    pub fn mode(self, mode: TraceMode) -> Self;
    pub fn out_dir(self, dir: impl Into<PathBuf>) -> Self;
    pub fn max_size(self, bytes: ByteSize) -> Self;   // default ByteSize::mib(64)
    pub fn frames(self, policy: FramePolicy) -> Self;
}

/// What is stored. Frames are rendered the same way in every mode and policy,
/// so changing either never changes what the app does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FramePolicy {
    None,
    #[default]
    EveryStep,
    ActionsOnly,
}

impl TraceConfig {
    /// Parses ICEDWRIGHT_TRACE, ICEDWRIGHT_OUT_DIR and ICEDWRIGHT_TRACE_MAX_MB once, from `env`.
    pub fn from_env(self, env: &impl Fn(&str) -> Option<String>) -> Result<Self, TraceError>;
}

/// Builds a trace step by step and writes the archive. The harness's StepObserver
/// drives it; it knows nothing about iced. A step is open between `begin_step`
/// and `StepBuilder::end`, so recording into a closed step does not compile.
pub struct TraceWriter { /* steps, blob store, id renumbering, frame budget */ }

/// What the app showed at boot: the first step's tree and frame before, and the boot instant
/// that instants printed in message and state text are rewritten against.
pub struct TraceStart { pub boot: Option<BootInstant>, pub tree: String, pub frame: Option<Png> }

impl TraceWriter {
    pub fn new(meta: TraceMeta, config: &TraceConfig, start: TraceStart) -> Self;
    pub fn begin_step(&mut self, kind: StepKind, location: SourceLocation, at: VirtualDuration) -> StepBuilder<'_>;
    /// Renumbers a raw id (`RawWindowId`, `RawWidgetId`, `RawTaskId`, `RawSubscriptionId`) to a
    /// per-trace ordinal; the ordinal type follows the raw id's type, so no turbofish is needed.
    pub fn ordinal<I: RawId>(&mut self, raw: I) -> I::Ordinal;
    pub fn meta_mut(&mut self) -> &mut TraceMeta;           // windows, failure message
    pub fn wall_clock_start(&mut self, started: SystemTime); // real.json only
    pub fn referenced_sources(&self) -> BTreeSet<&str>;
    pub fn add_source(&mut self, file: &str, text: String) -> Result<(), TraceError>;
    pub fn write(self, sink: &mut impl std::io::Write) -> Result<WriteSummary, TraceError>;
}

#[must_use = "a step is only recorded when `end` is called"]
pub struct StepBuilder<'w> { /* &'w mut TraceWriter */ }

impl StepBuilder<'_> {
    pub fn event(&mut self, event: TraceEvent);
    pub fn message(&mut self, message: TraceMessage);
    pub fn task(&mut self, task: TraceTask);
    pub fn attempt(&mut self, attempt: Attempt);
    /// The state's `{:#?}` text before and after; the writer stores the unified diff.
    pub fn state(&mut self, before: &str, after: &str);
    pub fn tree(&mut self, yaml: String);
    pub fn frame(&mut self, png: Png);
    pub fn ordinal<I: RawId>(&mut self, raw: I) -> I::Ordinal;
    /// The real-clock span goes to `real.json` as a `RealTiming` for this step's index.
    pub fn end(self, outcome: StepOutcome, at: VirtualDuration, real: RealSpan) -> StepIndex;
}

/// One error type for the crate; `icedwright::Error` wraps it with `From`.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum TraceError {
    #[error("{var}={value:?} is not valid: {expected}")] BadEnv { var: &'static str, value: String, expected: &'static str },
    #[error("trace format {found} is newer than this reader ({supported}); it was written by icedwright {writer}")] NewerFormat { found: u32, supported: u32, writer: String },
    #[error("missing blob {0}")] MissingBlob(BlobHash),
    #[error(transparent)] Io(#[from] std::io::Error),
    #[error("corrupt archive: {0}")] Corrupt(String),
    // Also: MissingMember (no meta.json or steps.jsonl), BadMember { member, line, reason },
    // BlobMismatch { member, found }, Png (bytes that are not a PNG) and BadSourcePath.
}

// In icedwright: HarnessConfig gains `trace: TraceConfig`, filled from the environment by default.
impl<P: Program> HarnessBuilder<P> {
    pub fn trace(self, config: TraceConfig) -> Self;
    /// Adds a state diff to every step. Only available when the state can be printed.
    pub fn trace_state(self) -> Self
    where
        P::State: std::fmt::Debug;
}

impl<P: Program> Harness<P> {
    /// Writes the trace now, whatever the mode. Returns where it went.
    pub fn save_trace(&mut self, path: &Path) -> Result<PathBuf, TraceError>;
}

// icedwright_trace: reading, used by studio, the CLI and icedwright's own tests.
pub struct TraceReader { /* zip archive */ }

impl TraceReader {
    pub fn open(path: &Path) -> Result<Self, TraceError>;
    pub fn from_bytes(bytes: Vec<u8>) -> Result<Self, TraceError>;
    pub fn meta(&self) -> &TraceMeta;
    pub fn written_by(&self) -> &str;
    pub fn frames_dropped(&self) -> u32;
    pub fn steps(&self) -> &[Step];
    pub fn step(&self, index: StepIndex) -> Option<&Step>;
    /// The YAML as stored; callers parse it with icedwright-semantics' `yaml::read`.
    pub fn tree(&self, blob: &BlobRef<Yaml>) -> Result<String, TraceError>;
    pub fn frame(&self, blob: &BlobRef<Png>) -> Result<Png, TraceError>;
    pub fn real_timings(&self) -> Result<RealTimings, TraceError>;
    pub fn source(&self, file: &str) -> Result<Option<String>, TraceError>;
    pub fn members(&self) -> Vec<String>;
    pub fn member(&self, name: &str) -> Result<Option<Vec<u8>>, TraceError>;
}

/// Where two traces first differ, ignoring `real.json`: the first differing step, then
/// `meta.json`, then any other member by name. `None` when they match.
pub fn compare(a: &TraceReader, b: &TraceReader) -> Result<Option<Difference>, TraceError>;
```

A test that fails leaves its trace and prints where it is. This one is from the `notes` example ([testing.md](testing.md)):

```rust
mod common; // the `harness()` helper testing.md gives each example, built on `notes::program(..)`

#[icedwright::test]
fn restoring_a_note() -> icedwright::Result {
    let mut ui = common::harness()?;
    ui.get_by_role(role::Button).name("Trash").click()?;
    ui.get_by_role(role::Button).name("Restore").click()?;
    expect(ui.get_by_role(role::TreeItem).name("Garden")).to_be_visible()
}
```

```text
---- restoring_a_note stdout ----
expect(role=treeitem[name="Garden"]).to_be_visible() timed out after 5s (virtual)
  nearest: treeitem "Garden notes" (name differs)
trace: target/icedwright/traces/examples_notes/ui/restoring_a_note.iwtrace
open it with: cargo icedwright trace open target/icedwright/traces/examples_notes/ui/restoring_a_note.iwtrace
```

Studio has a command-line front end and a library, so it can be tested with icedwright. `cargo icedwright trace open` and `cargo icedwright review` start it:

```sh
icedwright-studio trace path/to/test.iwtrace  # trace viewer
icedwright-studio attach                      # inspector and recorder, picks a running app
icedwright-studio attach --socket /run/user/1000/icedwright/remote-demo-4242.sock
icedwright-studio review                      # changed visual snapshots
icedwright-studio headed                      # waits for headed tests to connect
```

```rust
// icedwright_studio (lib)
pub struct Studio { /* state */ }

pub struct Services {
    pub traces: Box<dyn TraceSource>,
    pub remote: Box<dyn RemoteConnector>,
    pub headed: Box<dyn HeadedListener>,
    pub pending: Box<dyn PendingSnapshots>,
    pub clipboard: Box<dyn ClipboardSink>,
}

impl Studio {
    pub fn new(services: Services, start: StartMode) -> (Self, Task<Message>);
    pub fn update(&mut self, message: Message) -> Task<Message>;
    pub fn view(&self) -> Element<'_, Message>;
    pub fn subscription(&self) -> Subscription<Message>;
}

/// The studio as a program, for its own icedwright tests.
pub fn program(services: Services, start: StartMode) -> impl TestProgram<State = Studio, Message = Message>;
```

## Output paths

Everything icedwright writes goes under one directory, `target/icedwright/` by default (found through `CARGO_TARGET_DIR`; otherwise the harness uses the target directory its test binary was built into, and `cargo icedwright` and studio ask `cargo metadata` for `target_directory` through `icedwright_insight::out_dir`, so all three follow `build.target-dir`), overridden with `ICEDWRIGHT_OUT_DIR`:

```text
<out>/traces/<crate>/<module path>/<test name>.iwtrace
<out>/snapshots-failed/<crate>/<module path>/<test name>/<snapshot>@<variant>/
        actual.png  expected.png  diff.png  pending.json
<out>/coverage/<crate>/<module path>/<test name>.json
```

`pending.json` records the baseline path in the source tree, the variant, the diff score and the threshold, so `review` can accept without guessing. Failure screenshots from `expect` go into the same per-test directory as the trace's name, under `snapshots-failed/`. Nothing is written next to the source except when a baseline is accepted.

## The trace format

### The icedwright-trace crate

The format, `TraceWriter`, `TraceReader` and `compare` ship together in Core, because Core's determinism check reads traces back; studio arrives later. They live in `icedwright-trace`, which depends on `icedwright-types` (for `VirtualDuration`, `Frame` and geometry), `serde`, `serde_json`, `zip` with its `deflate` feature (zlib-rs, the same backend the xtask uses, so feature unification cannot switch the deflate implementation and change the bytes), `png`, `blake3` (its `pure` feature), `thiserror` and `similar`, all pure Rust, and on nothing from iced's runtime, the harness or the renderer.

Interim, until `icedwright-protocol` has `WireEvent` and `WindowOrdinal`: `TraceEvent::event` holds the event's structured form as JSON text, and `WindowOrdinal` is defined in `icedwright-trace` beside `StepIndex`, `WidgetOrdinal`, `TaskOrdinal` and `SubscriptionOrdinal`. When the protocol crate ships them, the trace crate depends on it and the local `WindowOrdinal` goes. Likewise `ActionKind`, `AssertionKind`, `TaskControl` and `WindowChange` are stored as their names (`String`) until `icedwright-check` and the harness define the closed enums, which serialise by name anyway, so the format does not change. `SelectorText` is made only through `SelectorText::of(&impl CanonicalSelector)`, a trait `Locator` implements, since the locator crate cannot be a dependency here. The harness writes through it: its trace `StepObserver<P>` converts iced events to `WireEvent`, formats messages and state, encodes frames as PNG and hands plain values to `TraceWriter`, which owns normalisation, blob dedup, the frame budget and the archive layout. Studio, `cargo icedwright trace open` and the determinism xtask read through `TraceReader` without linking the harness. Trees are stored and returned as YAML text so the crate does not depend on `icedwright-semantics`; readers that want a `SemanticTree` parse it with `yaml::read`.

Because the writer takes plain values, its whole behaviour (normalisation, ordering, size cap, byte-identical output) is unit tested without a harness, and the harness's own tests only check that the observer feeds it the right values.

### Steps

A step is one call the test made on the harness: an action, an `expect`, an explicit clock advance, a task release, a resize. Waiting inside an action is part of that action's step, and each retry of an `expect` adds an attempt to the same step rather than a new one, so a five-second wait does not become a thousand steps.

```rust
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Step {
    pub index: StepIndex,
    pub kind: StepKind,
    pub location: SourceLocation,
    pub virtual_start: VirtualDuration,   // since boot
    pub virtual_end: VirtualDuration,
    pub events: Vec<TraceEvent>,
    pub messages: Vec<TraceMessage>,
    pub tasks: Vec<TraceTask>,
    pub state_diff: Option<String>,
    pub attempts: Vec<Attempt>,
    pub log: Vec<LogLine>,                // the call log; left out of the file when empty
    pub tree_before: BlobRef<Yaml>,
    pub tree_after: BlobRef<Yaml>,
    pub frame_before: Option<BlobRef<Png>>,
    pub frame_after: Option<BlobRef<Png>>,
    pub outcome: StepOutcome,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[non_exhaustive]
pub enum StepKind {
    Action { action: ActionKind, locator: Option<SelectorText>, resolved: Option<String>, point: Option<Point> },
    Expect { subject: SelectorText, assertion: AssertionKind, negated: bool },
    Advance { by: VirtualDuration },
    Task { name: String, control: TaskControl },
    Window { window: WindowOrdinal, change: WindowChange },
}

/// Trace-only newtypes, so a step index and the ordinals cannot be swapped. Times are
/// `icedwright-types`' `VirtualDuration`, measured from boot (`VirtualInstant::since(boot)`),
/// and `WindowOrdinal` is icedwright-protocol's; neither is redefined here.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct StepIndex(u32);
// TaskOrdinal and SubscriptionOrdinal likewise.

/// A selector in its canonical printed form, only constructible from a `Locator`, so it always parses.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SelectorText(String);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SourceLocation { pub file: String, pub line: u32, pub column: u32 }

/// Structured, with window ids renumbered and instants as offsets since boot.
#[derive(Debug, Clone, Serialize, Deserialize)]
/// `event` is JSON text of the `WireEvent` until icedwright-protocol defines it.
pub struct TraceEvent { pub at: VirtualDuration, pub window: WindowOrdinal, pub event: String, pub status: Captured }

/// Only the normalised `Debug` text; the harness's typed `MessageRecord<M>` stays in memory.
/// `full_len` is set by the writer when it cuts `debug` to 4 KiB.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TraceMessage { pub at: VirtualDuration, pub debug: String, pub full_len: Option<u64>, pub variant: Option<Cow<'static, str>>, pub origin: TraceOrigin }

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum TraceOrigin { Widget { event: u32 }, Task(TaskOrdinal), Subscription(SubscriptionOrdinal) }

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TraceTask { pub id: TaskOrdinal, pub name: Option<String>, pub at: VirtualDuration, pub change: TraceTaskChange }

#[derive(Debug, Clone, Serialize, Deserialize)]
#[non_exhaustive]
pub enum TraceTaskChange { Spawned { by_message: Option<u32> }, Held, Released, Resolved, Replaced, Finished, Failed { error: String }, Aborted }

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Attempt { pub at: VirtualDuration, pub matched: u32, pub detail: String }

/// A content-addressed blob whose media type is part of its type: a tree ref cannot be read as a frame.
/// Copy, compared and serialised by its hash alone, with no bounds on `M`.
pub struct BlobRef<M: Media> { pub hash: BlobHash, media: PhantomData<fn() -> M> }
pub enum Yaml {}
pub struct Png(Vec<u8>);   // also the media marker; `Png::encode(&Frame)` with fixed settings
pub trait Media: sealed::Sealed { const EXTENSION: &'static str; }

/// Kept in `real.json`, which the determinism comparison skips. Real time is `std::time::Duration`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RealTiming { pub step: StepIndex, pub real_start: Duration, pub real_end: Duration }
pub struct RealSpan { pub start: Duration, pub end: Duration }   // what `StepBuilder::end` takes
pub struct RealTimings { pub wall_clock_start: Option<Duration>, pub steps: Vec<RealTiming> }
```

`BootInstant` is read from the `Debug` text of the boot `Instant` (`BootInstant::from_std`), because the writer has to recognise the same `tv_sec` and `tv_nsec` fields when it rewrites instants inside message text, and tests cannot call `Instant::now`. On a platform whose `Instant` prints differently the rewrite is skipped.

`TraceMessage::variant` is the variant name from `#[derive(Messages)]` (the trait is in `icedwright-types`, applied in production code) when the app's message type has it, so studio can filter by variant without parsing `Debug` text; the derive is the same one coverage uses ([beyond.md](beyond.md)). `ActionKind`, `AssertionKind`, `TaskControl` and `WindowChange` are closed enums from `icedwright-check` and harness.md, serialised by name.

`WireEvent` is the structured event type from `icedwright-protocol` ([remote.md](remote.md)), shared so the recorder, the remote protocol and traces describe input the same way.

The trace recorder is a `StepObserver<P>` (harness.md) installed by the builder; each field comes from a callback the harness already makes:

- The input event is what the harness hands to `UserInterface::update` (`iced_runtime-0.14.0/src/user_interface.rs:184`), with the returned `event::Status` per event.
- Messages are the harness's typed `MessageRecord<M>` values (harness.md requires `P::Message: Clone + Debug`), stored as their normalised `Debug` text.
- The state diff exists only when the test calls `trace_state()`, which compiles only for `State: Debug`. The harness formats the state with `{:#?}` before and after each `update` call and stores a unified line diff made with the `similar` crate. A state whose `Debug` output is larger than 256 KiB is replaced by a note saying so.
- Tasks come from the harness executor and from named tasks (see [effects.md](effects.md)), which add the name and the held, released, resolved and failed changes.
- The semantic tree is `Harness::tree()` after `settle()` ends the step (see [semantics.md](semantics.md)), written with `yaml::write`. "Before" is the previous step's "after", so each tree is stored once.
- Frames come from `Harness::render(window) -> Frame`, the same path as visual snapshots (see [snapshots.md](snapshots.md)), encoded as PNG. A redraw delivered only for a widget's own timed request, such as the caret blink, is not a trace frame unless it produced messages or changed layout (harness.md's rule), so the caret cannot add or remove steps between runs.
- The location is `std::panic::Location::caller()`, captured because every public action, `expect` and clock method is `#[track_caller]`. This works because the harness API is synchronous.

### Byte-identical between runs

The determinism check in [testing.md](testing.md) runs the suite twice with `ICEDWRIGHT_TRACE=always` and compares every member except `real.json` byte for byte. Several values are different on every run unless the writer rewrites them, so it does:

- Instants. tokio's paused clock starts from the real instant at runtime creation, so a raw `Instant` differs per run. Every instant in a step is stored as a `Duration` since the harness booted. Message `Debug` text is rewritten too: each `Instant { .. }` pattern becomes `@+<offset>` from boot, which covers messages carrying a time from `iced::time::every`.
- Ids. `window::Id::unique()` and `widget::Id::unique()` are process-wide counters (`iced_core-0.14.0/src/window/id.rs:10` to `16`, `widget/id.rs:19` to `23`), so with parallel tests their values depend on scheduling. Window ids, unique widget ids, task ids and subscription ids are mapped to per-harness ordinals in order of first appearance, wherever the structured form knows a value is one of them: event records, task records, origins and stored trees. Message `Debug` text is left alone apart from the `Instant { .. }` rewrite, because a pattern such as `Id(3)` is ambiguous with any app type printed the same way. A message that carries a window id in its `Debug` text therefore makes its trace non-comparable under plain `cargo test`; under nextest, one process per test, the counters start fresh and it compares.
- Archive layout. Zip entries carry a fixed timestamp and are written in a fixed order, and PNG and deflate settings are fixed.
- Wall clock. The start time lives in `real.json` with the step timings.

What the writer cannot fix is app `Debug` output that iterates a `std::collections::HashMap`, whose order is randomised per process. The docs say so: a message or state containing one makes its trace non-comparable, and the determinism report names the first message where that happens. The determinism job runs under nextest, one process per test, so the id counters also start fresh, but the renumbering makes the comparison hold under plain `cargo test` as well.

### Storage

The file is a zip written with the `zip` crate using deflate from zlib-rs, both pure Rust. Members are written in this order: `meta.json`, `steps.jsonl`, the blobs sorted by name, the sources sorted by path, and `real.json` last. Every member carries the zip epoch timestamp (1980-01-01) and mode 0644; text members are deflated at level 6 and PNGs are stored as they are, since they are already compressed. Frames are encoded as 8-bit RGBA with the `png` crate's `Balanced` compression and adaptive filter.

```text
meta.json          format version, test name, crate, icedwright and iced versions, window sizes,
                   theme, scale factor, failure message, number of frames dropped
steps.jsonl        one Step per line
blobs/<hash>.yaml  semantic trees
blobs/<hash>.png   frames
source/<file>      the test source files referenced by locations, so studio can show the line
attachments/<name> files the test attached with Harness::attach, and the screenshot of a failed
                   expect; never dropped to fit the cap
real.json          RealTiming per step and the wall-clock start time; skipped by comparisons
```

Members after the sources: the attachments sorted by name, then `real.json`. Both `log` and `attachments/` are additions to format 1 that older readers ignore, so the format number is unchanged.

A source path must be relative with no `.` or `..` parts; backslashes are stored as `/`. The reader reports a damaged file precisely: bytes that are not a zip, or are truncated, are `Corrupt("not a zip archive: ..")`; a missing `meta.json` or `steps.jsonl` is `MissingMember`; a bad line is `BadMember` with the member and its one-based line, including a step whose index is out of order; a blob that does not hash to its name is `BlobMismatch`; a member whose checksum fails is `Corrupt` naming the member.

Blobs are named by their blake3 hash, so an unchanged tree or frame is stored once however many steps share it. `meta.json` carries `"format": 1`. Studio reads any file with the same major format and refuses a newer one with a message naming the icedwright version that wrote it.

The default cap is 64 MiB per file (`ICEDWRIGHT_TRACE_MAX_MB`). When the encoded size would pass it, the writer drops frames in this order until it fits: frames of steps whose tree did not change, then every other frame of the remaining run, keeping the first step, the last step, the failing step and the step before it. Dropped frames leave their `BlobRef` as `None` and the meta counts them. The choice depends only on sizes, so it is the same in every run. Trees and steps are never dropped.

Under `FramePolicy::ActionsOnly` a failing step keeps frames as an action does, so the frame it saw is its protected frame before, rather than an unprotected frame of some earlier action.

Precisely: a frame is identified by the step that produced it (or the boot render), and a step's frame after is the next step's frame before, so dropping a frame clears both slots. A step that drew nothing new has the frame it started from as its frame after, identified by the same producer, so every step that keeps frames has both until the cap drops one. A protected step (the first, the last, every failing step and the step before each) keeps both its frames. The order lists every unprotected frame: first those produced by steps whose tree did not change, in step order; then, of the rest, the ones at odd positions, pass after pass over what remains, until one is left, which goes last. The writer renders the archive exactly and drops the shortest prefix of that order that fits, found by binary search over the prefix length; if even dropping every listed frame does not fit, it writes that anyway.

### Retention

`ICEDWRIGHT_TRACE` takes `off`, `on-failure` (the default) or `always`. In every mode the harness renders and records the same way, so the app cannot behave differently between modes: rendering with a hidden caret sends `Focused` to the input after drawing (`iced_widget-0.14.2/src/text_input.rs:1321` to `1327`), and a mode that skipped rendering would change what happens next. The modes differ only in what is written. In `on-failure` the file is written only if the test fails or panics, from a drop guard the test macro installs, so a panic inside the app's `update` still leaves a trace. A passing test deletes any stale trace at its own path. Nothing is retried, so there is no "on first retry" mode.

Memory is bounded the same way as the file. Frames are kept as PNG bytes, encoded on a plain `std::thread` that icedwright owns, never on the harness runtime's blocking pool, so trace encoding never counts as the app's pending work. When the in-memory total of distinct frame bytes passes twice the cap, frames are dropped by the same rule applied to the steps recorded so far, until it is back under. The slack means the write-time choice above sees the whole trace whenever its frames total no more than twice the cap; past that, memory stays bounded and the result is still the same on every run.

## Studio

`icedwright-studio` is a single iced 0.14 application built with iced-cube, with a lib target holding `Studio` and a thin `main.rs`. All file, socket and clipboard work sits behind the traits in `Services`, injected through the constructor, so tests swap them for fixtures and mocks. Work that touches the disk or the network runs in a `Task`, never in `view`. Studio shows frames as PNGs the harness already rendered and lays out no test text, so it needs none of the harness's font setup. It depends on `icedwright-types`, `icedwright-trace`, `icedwright-remote`, `icedwright-protocol`, `icedwright-check`, `icedwright-semantics` and `icedwright-locator`, never on the harness; `icedwright` is only a dev-dependency for its own tests.

The window uses iced-cube components throughout:

| Area | iced-cube component |
|---|---|
| Overall layout: steps, main view, details | `layout::split_pane` and `layout::resizable_panel` |
| Mode switch (trace, inspector, recorder, review, headed) | `navigation::sidebar` |
| Several open traces | `navigation::document_tabs` |
| Step list and pending snapshots | `data::virtual_list` with `feedback::badge` for outcome |
| Semantic tree and tree diff | `data::tree` |
| Message log, events, tasks | `data::data_table` and `data::log_viewer` |
| State diff and step detail | `data::selectable_text`, `data::property_grid`, `data::json_viewer` |
| Emitted test code | `data::selectable_text` with copy through `Services::clipboard` |
| Search across steps and locator search | `application::command_palette` |
| Toolbars and status | `application::toolbar`, `application::status_bar`, `overlay::toast`, `overlay::tooltip` |

Two widgets studio needs, a timeline and an image compare, are generic, so they went into iced-cube first and studio uses iced-cube's; [upstream.md](upstream.md) describes both.

### Trace viewer

Opening a trace shows the step list on the left, the timeline across the top and the frame in the middle. Scrubbing the timeline moves through steps; within a step, the before and after frames sit in the image compare widget with the acted-on node's bounds outlined. The right panel has tabs for the semantic tree (with a diff against the previous step: added, removed and changed nodes marked, changed attributes shown inline), the message log for the step (each message with its origin event or task), tasks (a lane per task across the timeline), the state diff when present, and the attempts of an `expect`, each with the match count and the nearest-match text that ended up in the failure message.

Hovering a node in the tree outlines it on the frame, and hovering the frame selects the node from `SemanticTree::hit_test`, the same hit test the inspector uses. The source line of the selected step is shown from `source/` in the trace, so a trace sent from CI is readable without a checkout. The tree diff is semantics.md's pure `diff`, so studio only draws it.

### Inspector

The inspector attaches to a running app's probe endpoint, or to a step in a trace. In a live app, turning on "pick" sends `inspect { enabled: true }` to the probe, whose root wrapper then draws an outline around the node under the real pointer and swallows the click that picks it (details in [remote.md](remote.md)). Studio receives `hovered` notifications with the node path and the tree, and shows the recommended locator, the alternatives and how many nodes each matches right now.

The list comes from `icedwright_locator::suggest(tree, &node) -> Vec<Suggestion>`. locators.md owns the signature; this file owns the ranking, which `suggest` implements and the recorder and failure messages also use. Candidates are tried in this order, and a candidate is kept only if `resolve` maps it back to exactly the picked node:

- A test id (`.test_id(...)` from the probe): `get_by_test_id(Ids::Save)` when the id came from a `#[derive(TestId)]` enum, `get_by_test_id("save")` when it was a run-time string.
- Role and exact accessible name: `get_by_role(role::Button).name("Save")`, skipped when the name looks generated (only digits, a UUID, a hex hash longer than 8 characters, or a date or time), because such names change between runs.
- Label, for inputs that have one: `get_by_label("Server")`, then placeholder for inputs without a label.
- Text, for nodes whose visible text is unique: `get_by_text("No notes yet")`.
- Role and name scoped by the nearest named landmark or container ancestor (`Dialog`, `TabPanel`, `Navigation`, `Region`, `List`, `Tree`, `Table`, `Menu`, `Toolbar`): `get_by_role(role::Dialog).name("Move").get_by_role(role::Button).name("Move")`.
- The path fallback: role and name with `nth`, shown with a warning that it breaks when the order changes.

The first kept candidate is the recommendation and the rest are alternatives. Ties within a rule go to the shorter printed locator. The inspector also lets you type a locator or selector string and highlights every match, which is how people learn the selector syntax.

### Recorder

The recorder turns a live session into a test. While recording, the probe pushes every real input event the root wrapper sees, together with the generation of the tree it was delivered against, and for each pointer press the node path under the pointer (see [remote.md](remote.md)). Studio rebuilds gestures from those events and writes code.

iced 0.14 ships its own recorder. The `tester` feature of the `iced` crate wraps the program with `iced_tester::attach` (`iced-0.14.0/src/application.rs:198` to `199`), and `iced_tester` 0.14.0 (read from its crates.io source, not vendored here) is an in-window panel that records `.ice` scripts and plays them back through `iced_test::Emulator`. Its `Recorder` widget (`iced_tester-0.14.0/src/recorder.rs`) wraps the content and its overlay, turns each event into an `Interaction` with `from_event`, folds them with `merge`, and replaces a point target with `Target::Text` when an `iced_selector` text search finds exactly one widget with the text under the pointer. icedwright's recorder has the same shape (a root wrapper that sees content and overlay events, a Program wrapper around it) but targets semantic locators instead of text, emits Rust for the harness or the remote client instead of `.ice`, and runs out of process in studio, so recording does not resize the app's window as the tester's panel does (`iced_tester-0.14.0/src/lib.rs:68` to `78` adds 300 by 80 pixels). `iced_devtools` 0.14.0 is unrelated to recording: it launches the external `iced_comet` debugger and offers time travel. An app should not stack iced's `tester` wrapper and the probe's, because both claim the root.

`iced_test-0.14.0/src/instruction.rs` has the core of the event folding. `Interaction::from_event` turns a runtime event into a mouse or keyboard interaction, and `Interaction::merge` folds sequences together: a move followed by a press becomes a press at that point, a press and release at the same point become a click, consecutive typed text is joined, and a key press and release become a `type`. But `from_event` drops too much for recording: only Enter, Escape, Tab and Backspace survive as named keys, any other key without text returns `None` (the `text.as_ref()?` in the `_` arm), `ModifiersChanged` is dropped so Ctrl+S cannot be recorded, scroll wheel events are ignored, and the only targets are a point or a text string. So icedwright ports the merge rules into its own `Gesture` type in `icedwright-check`, with a unit test for each rule that `merge` has, and adds:

- every named key and physical key, with modifiers tracked from `ModifiersChanged`, so chords come out as `keyboard().press(chord!(Ctrl + S))`, checked when the generated test compiles;
- drags, for a press and release at different points with moves between, emitted as `drag_to` against the locator under the release point;
- scroll wheel deltas, folded per scrollable and emitted as `scroll_into_view` when the next action's target was off screen before the scroll and visible after it, and as an explicit `scroll` otherwise;
- fills: a click into an input followed by typed text becomes `fill(text)` on that input's locator when the input's value afterwards equals the typed text, and `type_text(text)` otherwise.

Double clicks are recorded as two clicks with a `// TODO` comment, because harness.md refuses double clicks on widgets that count clicks through `iced_core::mouse::Click::new` and the recorder cannot tell from the tree which kind a widget is.

Targets are replaced with the recommended locator from `suggest`, resolved against the tree generation the event was delivered on, never the current tree. A gesture whose best candidate is the `nth` fallback gets a `// TODO: give this widget a test id` comment above it.

The recorder also offers assertions. Picking a node while recording inserts `expect(..).to_have_text(...)` or `to_be_visible()` from a short menu (iced-cube `overlay::context_menu`), filled from the node's current attributes.

Emitted code targets the harness by default and the remote client on request; the two have the same method shapes (see [remote.md](remote.md)). The recorder writes the most checked form the type system offers, so a recording that would not work does not compile:

- Roles as role types: each runtime `Role` in the tree maps to exactly one marker type under `role::` in `icedwright-types`, and the recorder writes `get_by_role(role::CheckBox)`. Which methods it may emit comes from semantics.md's capability table, read at run time through `Role::capabilities()`: `fill` needs `Editable`, `check` `Checkable`, `select_option` `Selectable`, `expand` `Expandable`, `set_value` `RangeValue`, and `click`, `hover` and `focus` work on every role. A gesture whose role lacks the capability (typing into something that is not `Editable`) is written as keyboard input on the focused widget, never as a call the handle does not have. Queries without a role (`get_by_text`, `get_by_test_id`) that are then filled or checked get `.into_role::<role::TextBox>()` with the node's role, so the capability is visible in the code.
- Test ids as the app's enum: when the id came from a `#[derive(TestId)]` enum, the probe reports its path (semantics.md's `rust_path`, such as `Ids::NewItem`, qualified with the app's crate name) next to the string, and the recorder writes `get_by_test_id(todo::Ids::NewItem)`. A misspelt or removed variant then fails the build. Run-time string ids stay strings.
- Chords as `chord!(..)` and selector literals as `sel!("..")`: the default output is builder calls, and `--style selectors` writes `ui.locate(&sel!("role=button[name=\"Save\"]"))` instead, which the macro parses at compile time.
- The harness parameter in beyond.md's argument-position `impl Trait` form, since the program type from `iced::application(...)` cannot be named.

Output is formatted by `prettyplease` from a `syn` tree, so it is always valid Rust, and `examples/recorded` compiling in CI is the check that it type-checks too. A recording against the `todo` example:

```rust
use icedwright::prelude::*; // role, expect, Scope, TestProgram, sel!, chord!

mod common;

#[icedwright::test]
fn recorded() -> icedwright::Result {
    let mut ui = common::harness()?;
    ui.get_by_test_id(todo::Ids::NewItem).into_role::<role::TextBox>().fill("Buy milk")?;
    ui.keyboard().press(chord!(Enter))?;
    ui.get_by_role(role::CheckBox).name("Buy milk").check()?;
    expect(ui.get_by_role(role::CheckBox).name("Buy milk")).to_be_checked()
}
```

The harness comes from the `common::harness()` helper that testing.md gives each example, built on its one entry point (`todo::program(Box<dyn Store>, Annotations)` here), so the recorder never has to write a program's arguments. For an app without such a helper, `--harness-helper path` names the function to call; without it, the recorder writes `common::harness()` and a `// TODO` to point it at the app. `sel!` and `chord!` come from the prelude: they are declarative wrappers in `icedwright` (and in `icedwright-remote` for remote output) that pass `$crate` to the proc macros in `icedwright-macros`, so the emitted test needs no direct dependency on `icedwright-locator` or `icedwright-types`.

## Reviewing snapshots

`cargo icedwright review` accepts or rejects visual snapshots that changed. Semantic snapshots are `insta`'s, so they are reviewed with `cargo insta review` as snapshots.md says; `review` prints how many `.snap.new` files insta has pending and the command to run, and does nothing else with them.

A visual comparison that fails, or finds no baseline, writes `actual.png`, `expected.png` (absent for a new snapshot), `diff.png` and `pending.json` under `<out>/snapshots-failed/` as shown in Output paths. `review` lists them, grouped by test, newest run first, with the diff score against the threshold:

```text
$ cargo icedwright review
3 changed visual snapshots in target/icedwright/snapshots-failed

  examples_notes::ui::reader_dark   reader@desktop-dark   score 0.031 > 0.010   changed
  examples_notes::ui::reader_dark   reader@phone-dark     score 0.044 > 0.010   changed
  examples_cube::ui::toast          toast@desktop-light   no baseline           new

[a]ccept  [r]eject  [s]kip  [o]pen in studio  [A]ccept all  [q]uit >
```

Accepting copies `actual.png` to the baseline path recorded in `pending.json`, after checking that the baseline file has not changed since the comparison (its hash is in `pending.json`), and deletes the entry. Rejecting deletes the entry and leaves the baseline alone. `--accept-all`, `--reject-all` and a test-name filter make it scriptable. `o`, or `cargo icedwright review --studio`, opens studio's review mode: the same list, with expected, actual and diff in the image compare widget and the masked regions outlined. With `CI` set, `review` refuses to accept, because baselines change only on a developer's machine and through a commit.

`review` is a pure listing and decision layer over a `PendingStore` trait (list, read, accept, reject) with a file system implementation, so its rules are unit tested against a mock.

## Headed mode

`ICEDWRIGHT_HEADED=1` shows a test as it runs. Two designs were weighed.

A real window inside the test process would mean the harness creating a winit event loop and a wgpu surface next to the `UserInterface` it already drives. winit 0.30.13 lets an event loop run off the main thread on X11 and Wayland (`platform/x11.rs:122` and `platform/wayland.rs:61`, `with_any_thread`), which libtest needs because tests run on worker threads. But only one event loop may exist per process (`event_loop.rs:119`), libtest runs tests in parallel in one process, and the window would draw with wgpu while traces and visual snapshots use tiny-skia, so what you watched would not be what was asserted. It would also tie the harness's step loop to winit's control flow.

Streaming frames into studio has none of these problems, so headed mode is streaming. The harness keeps running exactly as it does headlessly, on virtual time, and after each step sends the step record and its frame to studio over a local socket. Studio's headed view shows each running test as a tab with the live frame, the step list growing, and the same tree and message panels as the trace viewer.

Control flows back on the same socket:

- Step mode (`ICEDWRIGHT_HEADED=step`) pauses before every step. The harness waits for a `continue` or `run` message from studio. This is waiting for a condition, so it fits the no-sleep rule, and the hang detector is suspended while a person holds the test.
- Slow motion (`ICEDWRIGHT_SLOW_MO=250ms`) is paced by studio, not the harness: studio acknowledges each frame after showing it for that long, using its own `time::every` subscription, and the harness waits for the acknowledgement. Virtual time is unaffected, so a test behaves identically with or without slow motion, and its trace is byte-identical to the headless run's.
- Pick mode on a paused frame works as in the trace viewer, so you can find a locator for the next step without leaving the test.

Studio never injects input into a headed test. A test whose behaviour depended on someone clicking would no longer be deterministic.

At harness start, headed mode connects to studio's headed socket (`$XDG_RUNTIME_DIR/icedwright/studio.sock` on Unix). If nothing listens, it starts `icedwright-studio headed` (from `ICEDWRIGHT_STUDIO`, else `PATH`) and waits for the socket to accept, condition-based with remote.md's 30 second default. When the `CI` environment variable is set, headed mode is ignored with one warning line, because nobody is watching and a paused test would hang the runner. The connection carries headed frames (step record plus PNG) in the framing from `icedwright-protocol`, with its own message set, over the same transport trait as the remote client, so the harness side is unit tested with a mock and Windows support follows the remote transport.

## Edge cases and failure modes

- A test that panics inside the app: the drop guard writes the trace with the panic message as the outcome of the last step. If the panic happened during rendering, the last frame is missing and the meta says why.
- Output directory not writable: the test still fails with its own message, plus one line saying the trace could not be written and why. Tracing errors never change a test's result.
- A trace from a newer icedwright: studio shows "written by icedwright 0.x, this studio reads format 1" and offers nothing else.
- Huge state `Debug` output: replaced by a size note per step.
- Enormous message `Debug` text: truncated to 4 KiB per message with the full length recorded.
- A message containing a `HashMap`: the trace is still written; the determinism report says the trace is non-comparable from that message on.
- Inspector attached to an app without annotations: suggestions fall back to inferred roles and text, and studio shows a banner linking to the "Annotating your app" guide.
- Recorder sees input during a frame where the tree could not be collected (the app was busy): gestures are kept with point targets and a `TODO` comment, never dropped.
- `review` finds a baseline that changed since the comparison: it refuses to accept that entry and says to rerun the test.
- Headed studio closes mid-test: the harness logs one line and carries on headless.
- Two headed tests at once: each is its own connection and its own tab.

## Tests

Unit tests:

- Trace writer: build steps by hand, write to a `Vec<u8>`, read back with `TraceReader`, assert equality. Blob dedup: two steps with identical trees produce one blob. Size cap: with a 1 MiB cap and 50 synthetic 100 KiB frames, the kept frames are exactly the first, last, failing and preceding step plus whatever fits, in the documented order.
- Normalisation: a message `Debug` text with two `Instant { .. }` values becomes offsets from boot; two harnesses in one process whose windows got different `window::Id`s produce the same renumbered ids; two writes of the same steps produce identical bytes; `compare` ignores `real.json` and names the first differing step.
- Retention: `on-failure` writes nothing on pass and deletes a stale file at the same path; `always` writes on pass; a panic in the body writes through the drop guard; `off`, `on-failure` and `always` call the renderer the same number of times.
- `TraceConfig::from_env` against a table of variable values, including invalid ones and `ICEDWRIGHT_OUT_DIR`, with the environment passed in as a closure.
- State diff: a two-field state, one field changed, gives the expected unified diff; the 256 KiB limit replaces the diff with the note.
- Source location: an action called from a known line records that file and line.
- Suggestion ranking (implemented in `icedwright-locator`, listed here because this file owns the rules): hand-built trees covering each rule, a duplicated name falling through to scoping, a generated-looking name being skipped, and every kept suggestion resolving to exactly one node.
- Gesture merging: one test per rule ported from `Interaction::merge`, plus chords, drags, scroll folding, double clicks becoming two clicks with a comment, and the fill versus type decision.
- Code emission: gestures to source text, compared with `insta` snapshots: role types for every runtime role, typed test ids when the probe reports a path and strings when not, `into_role` before `fill` or `check` on untyped queries, keyboard input instead of `fill` on a non-editable role, `chord!` for every chord, and `sel!` under `--style selectors`.
- Compile-fail tests with `trybuild` in `icedwright-trace/tests/compile_fail/` and `icedwright/tests/compile_fail/`, each with its expected `.stderr`: `trace_state()` on a program whose state is not `Debug`; a `BlobRef<Yaml>` passed to `TraceReader::frame`; a `TaskOrdinal` where a `WindowOrdinal` is wanted; a `std::time::Duration` where a `VirtualDuration` is wanted; constructing `SelectorText` from a `String`; recording into a `StepBuilder` after `end`; and an unused `TraceConfig` builder or `StepBuilder` failing under `#![deny(unused_must_use)]`. The positive side is `examples/recorded`, whose emitted tests must compile and pass.
- `review` against `MockPendingStore`: accept copies to the recorded baseline path, reject leaves it, a changed baseline hash refuses, `CI` set refuses to accept, the filter selects by test name, and the insta reminder counts `.snap.new` files.
- Headed link: with the mocked transport, step mode waits for `continue`, slow motion waits for an acknowledgement, a closed link falls back to headless, and `CI` set disables it.

End-to-end tests, each tagged with the milestone of the latest feature it uses, as in testing.md's table. The studio tests drive studio with icedwright itself through `studio::program`. `HarnessConnection` and the protocol types it needs ship with studio in Traces and studio, because the inspector and recorder use them in-process; the socket endpoint waits for Remote and MCP.

- [Core] Determinism: the same `todo` test run twice with `TraceMode::Always` gives traces that `icedwright_trace::compare` finds equal, and a planted change to one step is reported at that step.
- [Traces and studio] Trace viewer: run a failing test against the `notes` example with `TraceMode::Always` into a temp output directory (it needs a held named task and a toolbar, which `notes` has), then open studio on the trace. Assert the step list has one entry per action, scrubbing the timeline to the failing step shows its frame, the tree diff marks the added row, and the message log lists the load message with its task as origin.
- [Traces and studio] Inspector against a harnessed app: studio's `RemoteConnector` is given `icedwright-remote`'s `HarnessConnection` (its `harness` feature, on in studio's dev-dependencies) driving the `todo` example. Move the app's pointer onto the new-todo input and assert studio shows `get_by_test_id(todo::Ids::NewItem)` with match count 1, and `get_by_role(role::TextBox).name("New todo")` as the first alternative. Add two todos with the same text, point at the second "Delete", and assert the suggestion falls back to a scoped locator. Against the `cube` example, open a menu and assert picking an item inside the overlay works.
- [Traces and studio] Recorder: the same connection; feed a scripted session (click the input, type, press Enter, click a row's checkbox) into `todo`, stop recording, and assert the emitted code equals a stored snapshot. An xtask step copies it into `examples/recorded/tests/` and CI compiles and runs it, so recorder output is always a passing test ([testing.md](testing.md)).
- [Visual snapshots and the matrix] `cargo icedwright review --accept-all` and `--reject-all` over a temp output directory seeded by a failing `motion` visual snapshot write and leave the baseline respectively.
- [Traces and studio] Review in studio: seed a temp output directory with two pending visual snapshots from a `motion` test, open studio in review mode, accept one and reject the other, and assert the baseline file was written for the first only.
- [Traces and studio] Headed view: start studio in headed mode in one harness and run a short `todo` test with a headed link connected to it in memory; assert the tab appears, frames arrive, and in step mode the test does not advance until the Continue button is clicked. The display tests in testing.md also compare a headed run's trace with the headless run's, excluding only `real.json`.
- [Traces and studio] Studio's own UI: every panel is reachable by keyboard, the trace viewer works at 800 by 600 and at 1920 by 1080, and a semantic snapshot of each mode is kept with `insta`.

## Docs

Pages in docs-site.md's navigation, each with the milestone of the earliest feature it documents:

- [Core] Reference "Trace format": the `.iwtrace` layout, the `Step` schema and the normalisation rules.
- [Core] Guide "Running in CI": the trace artefact, `ICEDWRIGHT_OUT_DIR`, and why traces are byte-comparable.
- [Visual snapshots and the matrix] Guide "Snapshots": the review workflow with `cargo icedwright review` for images and `cargo insta review` for trees.
- [Traces and studio] Guide "Debugging a failure": turning tracing on and off, where files go, the size cap, opening a trace in studio, the inspector and headed mode. Screenshots come from studio's own visual snapshots.
- [Traces and studio] Guide "Recording a test": the recorder, what it can and cannot capture, and editing its output.
- [Core] Reference "Environment variables": `ICEDWRIGHT_TRACE`, `ICEDWRIGHT_TRACE_MAX_MB`, `ICEDWRIGHT_OUT_DIR`, `ICEDWRIGHT_HEADED`, `ICEDWRIGHT_SLOW_MO` and `ICEDWRIGHT_STUDIO`, in harness.md's table.

## Interfaces

What this part provides: the `icedwright-trace` crate (for README's crate table) with `TraceConfig`, `TraceMode`, `FramePolicy`, `Step` and its record types (`TraceEvent`, `TraceMessage`, `TraceTask`), `RealTiming`, `TraceWriter`, `TraceReader` and `compare`, the output path layout, the `.iwtrace` format, the `StepObserver<P>` that records traces, the suggestion ranking rules, `Gesture` and its merge rules (in `icedwright-check`), `cargo icedwright review` and its `pending.json`, the headed link, and the studio binary, which `cargo icedwright trace open` and `cargo icedwright review` start.

What this part assumes from others:

- harness.md: the synchronous `Harness<P>` with `P::Message: Clone + Debug` and typed `MessageRecord<M>`; `HarnessBuilder::observer` with `StepObserver<P>` callbacks for events and statuses, messages with their origin, actions, task lifecycle, settle points and frames; `settle()`, the virtual `now()` and boot instant, `tree()` and `render(window) -> Frame`; `HarnessConfig` carrying `trace: TraceConfig`; the rule that timed widget redraws are not frames; the hang detector, which headed step mode suspends; the environment variable table.
- semantics.md: `SemanticTree`, `NodeId`, `NodePath` with `Display` and serde, `yaml::write` and `yaml::read`, `SemanticTree::hit_test`, and `diff` with `TreeDiff`.
- `icedwright-types`: `Role` with `capabilities()`, the role markers, `RoleKind`, `RoleType`, `AnyRole` and semantics.md's capability table, `VirtualInstant` and `VirtualDuration`, `Frame`, the geometry types, `Chord` with `Display` in `chord!` syntax, and the `Messages` trait.
- `icedwright-macros`: `sel!` and `chord!`, wrapped with `$crate` in `icedwright` and `icedwright-remote`.
- locators.md: `Locator` with `Display` and `parse`, `into_role` on `AnyRole` handles only, `get_by_role(role::X)` with `.name(..)`, `resolve`, `suggest(&SemanticTree, &NodePath) -> Vec<Suggestion>` implementing the ranking above, and `Locator::to_rust(&self, receiver: &str, style: CodeStyle) -> syn::Expr` for code emission in builder or `sel!` form.
- semantics.md and the probe: `#[derive(TestId)]` with `rust_path`, reported in the tree next to the id string; `#[derive(Messages)]`, applied in production code, giving a variant name per message.
- harness.md: `icedwright::Error` wrapping `TraceError` with `From`; `TestProgram`; `VirtualInstant::since(boot) -> VirtualDuration` in `icedwright-types`.
- assertions.md: `expect(handle)` taking a `Handle` by value, as in the review rulings; each attempt reports a match count and a nearest-match string.
- effects.md: `TaskId`, names, and the lifecycle events (spawned, held, released, resolved, replaced, finished, failed, aborted).
- actions.md: every action is `#[track_caller]` and reports an `ActionReport`; `parse_chord`; the double-click refusal.
- snapshots.md: PNG encoding of `Frame`, and failed comparisons written to `<out>/snapshots-failed/` with `pending.json`.
- beyond.md: `#[icedwright::test(app = ..)]` names the trace after the test path and installs the drop guard; studio reads coverage JSON version 1 from `<out>/coverage/`.
- roadmap.md: `TraceReader` in Core with `TraceWriter`, and `HarnessConnection` (with the protocol types it uses) shipping in Traces and studio for the inspector and recorder, ahead of the socket endpoint.
- remote.md: `icedwright-protocol`'s `WireEvent` and framing; the probe pushes observed input with tree generations and picked node paths; `HarnessConnection` behind `icedwright-remote`'s `harness` feature.
- testing.md: the `notes`, `todo`, `cube` and `motion` examples as described there, and `examples/recorded`.
- ci-release.md: CI uploads `target/icedwright/` as an artefact when a job fails.
- [upstream.md](upstream.md): the iced-cube timeline and image compare components.

## As built (studio and the CLI)

Where `icedwright-studio` and `icedwright-cli` depart from the sections above:

- `Services` holds `Arc`s rather than `Box`es, because `iced::application` boots through a closure that may be called again, and has five members: `traces: TraceSource` (bytes of a file), `remote: RemoteConnector` (returns a `LiveHandle` over a `LiveApp` with `snapshot` and `record`), `headed: HeadedListener`, `snapshots: PendingSnapshots` and `coverage: CoverageSource`. There is no `ClipboardSink`: copying is iced's `clipboard::write` task, which the harness fakes, so `expect_clipboard()` checks it. Every trait is `#[cfg_attr(test, mockall::automock)]` and update is tested against the mocks in `src/studio/tests.rs`.
- Studio depends on iced, iced-cube 0.0.18 (see the redesign notes below for the components), the probe (controls studio builds itself are wrapped in `semantic(..)` so its own tests find them by role and name; its tests turn on iced-cube's `icedwright` feature from its dev-dependencies, so iced-cube's components report themselves, and studio's wrappers add only names, descriptions, test ids and narrower roles such as a toggle button or a search box), `icedwright-trace`, `-semantics`, `-locator`, `-protocol`, `-types` and `-remote`. It does not depend on `icedwright-check` yet. The step list, tree, message, task and attempt panes are annotated columns of text rather than iced-cube's `virtual_list`, `tree`, `data_table` and `log_viewer`, which draw their rows inside one widget and so could not be located row by row before that feature shipped. One trace is open at a time; `document_tabs` and the command palette are not used yet.
- The filmstrip is two parts stacked: thumbnails of each step's frame after (`widgets::filmstrip`, studio's own, since iced-cube's timeline has none), sampled evenly when they do not all fit, over iced-cube's `timeline` with a tick per step in the tone of its outcome. The timeline places each step at its virtual start (`times`), runs to the last step's end (`end`), draws gaps longer than `viewer::idle_gap` short with a break (`compress_gaps`), and shows a ruler labelled with studio's `duration` format; when no virtual time passes it spaces the steps evenly and numbers them. Each thumbnail sits centred over its tick as nearly as the strip and its neighbours allow. Studio's tests turn on iced-cube's `icedwright` feature, so the timeline reports itself as the slider "Timeline" whose value is the selected step; the tests select a step with `set_value`, which walks the focusable timeline with the keyboard because its ticks are placed by time, and click a tick only to test the press ([upstream.md](upstream.md), `cube-timeline`). Hovering a thumbnail or a step on the timeline (`on_hover`) reports it, and the snapshot previews it; the two report separately, so moving from one to the other never clears the preview. The Compare snapshot is iced-cube's `image_compare` over the frames before and after, in slider, side-by-side or overlay mode, with each `Mark` as an outline in the nearest tone (the target in the destructive colour, the hovered and picked nodes in the primary and typed-locator matches in the warning colour). Its own keys are turned off, so the arrows, Home and End keep stepping through the trace and the divider is dragged; at a fixed zoom it sits in a scrollable. The other snapshots, the inspector and review use `widgets::frame_view`, a single frame with the zoom, pan and step markers the compare leaves out.

As built after the redesign (November 2026), which follows Playwright's Trace Viewer, UI mode and Inspector:

- The trace viewer and the headed view share one step viewer (`viewer::Viewer`, pure and unit tested) over `StepModel`s: an actions list with each step's verb, locator, virtual duration and outcome and a filter; the filmstrip; Action, Before, After and Compare snapshots, Action being the frame before with the target outlined and the point marked; and Call, Log, Tasks, Messages, State, Tree, Locator, Source and Attachments tabs. The headed listener builds each headed `StepModel` off the UI thread, carrying the previous tree and frame forward, so a headed run is reviewable exactly as a trace is, during and after the test.
- The locator picker replaces the separate Locators tab: picking mode shows the best locator under the pointer in a bar above the snapshot, a click picks the node and lists every candidate with a Copy button, and a typed locator outlines and counts its matches.
- Headed controls are Resume or Pause (F8), Step over (F10), Step into (F11) and Run to end (Shift+F8). Pause waits for the next acknowledgement and answers `pause` instead of `ack`; Run to end answers `run` and stops holding frames for slow motion. Selecting an earlier step stops following the live frame, and the live frame outlines the next step's target, resolved on the latest tree from the `paused` message's kind.
- Exports go through `Services::exports`: Save PNG writes the shown frame, Export steps a Markdown step list, and Save on an attachment its bytes, beside the trace in `<stem>.exports/` or under `<out>/headed/<test>/` for a headed test. Copy writes the picked locator, or the step's as `ui.locate(&sel!(..))`, to the clipboard.
- Keyboard shortcuts are one table (`keys::BINDINGS`) that resolves keys and fills the shortcuts panel and the hints printed beside buttons. Keys reach studio through `event::listen_with` only when no widget captured them, so typing in a field never moves a step; without Control the shifted key names the shortcut, so Shift+/ is `?`.
- The look is a design system in `style`: a 4 px spacing scale, type from 12 to 16, an indigo primary on iced-cube's light and dark themes through `theme::Config`, one surface for every page with regions told apart by hairlines and tab strips rather than bordered panels, and one `Tone` per outcome, held with all secondary text to WCAG AA on every surface by a test. Inter and JetBrains Mono are bundled into the binary (`FONTS`), so a real window looks like the harness's renders. Keyboard hints are in tooltips rather than chips beside buttons, and tooltips show at once rather than after a real-time delay, so tests see the same window every run. Every page has empty, loading and error states. One `responsive` at the shell measures the content width; below 760 the sidebar is a drawer, the header stacks, and the step viewer shows one pane at a time behind a switcher. The window's minimum size is 360 by 480.
- Studio uses iced-cube's sidebar, split panes (with minimum pane sizes), buttons with Lucide icons, inputs, badges, alerts, spinner, selectable text and theme. Tab strips, list rows and the segmented control are built from iced buttons styled with iced-cube's tokens rather than iced-cube's `tabs`, `virtual_list`, `tree` and `log_viewer`, because those draw their items inside one widget, which studio's own tests could not locate item by item before iced-cube's `icedwright` feature shipped. Studio's sidebar sections are iced-cube's own links, inside the navigation iced-cube names "Sidebar", and its information hints are iced-cube alerts, which report the alert role in every variant.
- After a UI and UX review (November 2026) the snapshot became the hero: it fills its pane at the app's own shape, scaled up, with Fit to pane, Actual size (anchored top-left), and Ctrl with the wheel to zoom; the details are a dock that defaults to under a third of the height and folds away with D; the filmstrip tiles edge to edge, and its scale reads in steps when virtual time did not move. The failure banner gives the reason in one line (expected, received, closest node, from `FailureSummary`), the Call tab starts with the whole report in monospace, and the closest node is outlined when a locator found nothing. Long action names end in an ellipsis with the full call in a tooltip. Studio listens for headed tests as soon as the Headed view is first shown, and a socket that cannot open is a failure state with its cause and Retry; `check_socket_path` explains a path past the 107 bytes a Unix socket takes. While a test is paused its next step is a selected row at the end of the actions list and the Call tab describes it; Step into is disabled, with a tooltip saying why, unless the pause is already inside a step, since no step the harness provides calls another. A finished headed run offers Copy locator, Export steps and Open as trace. The Headed view lists the workspace's tests through `cargo nextest list` behind a `TestRunner`, filters them, and runs one or all headed with the command shown, each test's outcome read from nextest's status lines. Traces open from the desktop's file dialog (rfd through the XDG portal), a drop on the window, or a list of the newest under the output directory, and a file that is not a trace says so. Exports ask where to save, starting where they used to land, and the status bar offers Open folder and Copy path. Review shows the baseline beside the render with the diff drawn over it, and the recorder's primary button becomes Stop while recording.
- A second review round (November 2026): overflowing text ends in an ellipsis with a tooltip, detail tabs that do not fit wait behind a popover menu, and splitters draw no grip. The filmstrip is a time ruler with labelled marks at round intervals, thumbnails placed along it, steps at one instant kept at least half an even share apart (`viewer::positions`), and the timeline slider's value is that place, 0 to 1. A paused test's next step stays listed, selectable and counted, with its own tick. The tests list is a tree by binary with Stop (the run's task is aborted, and dropping it kills cargo), Rerun failed, watch mode (`SourceWatcher`, `notify` on the workspace, rerunning when a run ends if a change came during it) and each test's kept output, stdout and stderr, from nextest's headings (`OutputReader`). Saving goes through `Desktop::save_as`, whose `SaveAnswer` tells a choice, a cancel and no portal (checked on the session bus with zbus) apart. A headed run saves as a trace through `export::headed_trace`. Code views number and highlight Rust (`highlight`).
- A third round, from the owner: stepping showed the frame before each step, so consecutive steps looked frozen, and a key press was drawn as a mouse dot. The trace now records a keyboard action's `input` (the chord or the text); studio opens on After, says when a step changed nothing visible, marks a mouse action with a dot and ring at its point, a key press with its chord and a fill with its text, and shows where the mouse rests between steps. The `todo` example's `studio_demo` writes a trace with a real click on Add.
- A fourth, polish round: the filmstrip's thumbnails sit in step order inside the strip (`timeline::placed`, an even sample keeping the selected step when they do not all fit) and leave time to the ruler, which marks with a dashed `//` break each stretch where steps at nearly one instant were spread apart (`viewer::ruler_breaks`); a paused test's next step is a labelled placeholder. The details dock defaults to a fifth of the height. `check` presses a wide check box or radio button on its box rather than the middle of its label, so its marker sits on the box. The mouse is drawn only on mouse steps, key and text badges sit under their target inside the frame (`compare::badge_place`), action names take the row's width with a measured ellipsis (`widgets::ellipsis`), and the CLI's `--frame action` draws the same red outline, dot and ripple as studio (`icedwright_insight::marks`). The headed status bar counts a paused test's next step as the list does.
- Moving to iced-cube's timeline and image compare (iced-cube 0.0.20) replaced the time ruler of the two rounds above: iced-cube places steps evenly, so `viewer::positions`, `ruler_marks` and `ruler_breaks` are gone, the timeline slider's value is the step index, and the thumbnails sit over the even ticks. The virtual times stay in the header, the status bar and each step's row. Hovering the track no longer previews a step, since iced-cube's timeline reports only a selection; the thumbnails still do. The Compare snapshot gained side-by-side and overlay modes and lost the mouse dot and key badge, which only the single-frame snapshots draw.
- iced-cube 0.0.23's timeline brought back what that move lost: steps placed by virtual time with a ruler, long idle gaps drawn short with a `//` break, and hovering the track to preview a step. The breaks now mark compressed waits rather than steps spread apart, since iced-cube keeps time linear and only nudges steps at one instant apart. The slider's value is the tick's place again, 0 to 1 (`viewer::StepTimes::places`).
- Performance, measured with `cargo bench -p icedwright-studio --bench actions` over a 220-step trace: a trace's frames are read once per distinct blob and decoded across the machine's cores; `TraceModel`, `StepModel`, `Attachment` and `Inspection` print a summary as their debug text, because a harness records the debug text of every message and of every task's output and copied a whole parsed trace on each turn; a step whose frames are one shared decode is unchanged without comparing pixels; and the actions list asks once per view, not once per row, whether any step took time.
- Visual baselines cover each view in both themes at 1280 by 800 and 420 by 860, and `cargo xtask studio-review` renders every view and state for review. The frame suite traces sessions on todo, widget-zoo, motion and the windows daemon and checks every step's frames, call log and tree in studio by keys, list and filmstrip; the headed suite runs a real test against a scripted studio on its link.
- Trees in traces are the harness's `yaml::write` output with `include_bounds` and `include_ids`, so hovering a trace frame, outlining the acted-on node and test id suggestions work on recorded traces. Bounds are whole logical pixels. `Id::unique()` widget ids come from iced's process-wide counter, so the harness renumbers them from `#0` in the order each trace first sees them (`SemanticTree::renumber_widget_ids`), which keeps traces byte-comparable. A tree without bounds still opens, and a step's outline falls back to the action's point. Trees are parsed and frames decoded once, when the trace opens.
- Trace frames are drawn with the caret kept out as `Caret::Hide` keeps it out of a snapshot (iced's fields unfocused for the draw, any other focused field masked), but without the extra turn `render_with` runs, so tracing never changes what a test does. Failure messages stored in a trace name paths under the output directory as `$ICEDWRIGHT_OUT_DIR/...`.
- Hit testing for the inspector and the recorder skips unnamed generics. `SemanticTree::hit_test` counts them, and a `stack` layer that spans the window (the todo example's toast layer) is one, which hid every widget under it. The node chosen is the nearest interactive ancestor of the hit, else the nearest one a locator can find.
- The inspector connects through `icedwright-remote`'s socket client (`AsyncRemoteApp::connect`), not `HarnessConnection`, which is not built. It shows a snapshot of the app's tree and frame; hovering the frame in studio stands in for the probe's `inspect` pick mode, which the probe refuses for now. Without `--socket` it picks the only `*.sock` under `$XDG_RUNTIME_DIR/icedwright/`, other than studio's own. Studio's tests attach to the `todo` example running in its own harness through a fake `LiveApp`, the in-process stand-in until `HarnessConnection` ships.
- The recorder folds `Observed` events (event, generation, tree) with a port of `Interaction::merge` plus chords, drags, wheel folding per scrollable, fills, scroll-into-view and a note on two clicks in one place. The folding lives in studio's `recorder::gesture` rather than `icedwright-check`'s `Gesture`, which is the outgoing gesture type there; it should move there. The socket `LiveApp::record` returns `NotBuilt`, because the probe answers `refused` to `record`, so live recording works only through a `LiveApp` that can observe events. The probe reports a typed id's path as `RawAnnotation::rust_path`, but the semantic tree and studio do not read it yet, so ids are written as strings unless `EmitOptions::test_ids` maps them to paths; studio's window has no control for that map yet. Comments in the output are written as placeholder statements and restored after `prettyplease`, which drops comments. Expectations come from the node picked in the inspector ("Expect visible", "Expect text") rather than a context menu.
- Headed mode, studio's side: a `HeadedListener` on `$XDG_RUNTIME_DIR/icedwright/studio.sock` reads `icedwright-protocol` frames carrying `HeadedMessage` (`hello`, followed by the boot frame as a binary PNG frame when its `frame` field is set, `paused`, `step` followed by a binary PNG frame when its `frame` field is set, `finished`) and answers `HeadedReply` (`continue`, `run`, `ack`). Studio acknowledges each frame at once, or, when slow motion is set, once that test's own hold has passed since the frame arrived: each held frame has its own `iced::time::every` subscription keyed by its connection and step count, so its timer starts with the frame, several headed tests each wait their own hold, and no real clock is read in `update`. The message set lives in studio until it moves to `icedwright-protocol`, and studio's own headed view is tested with a fake listener.
- Headed mode, the harness's side (`icedwright::headed`): `HarnessConfig::headed(Headed::Watch | Headed::Step)`, `slow_mo(Duration)`, `headed_socket(path)` and `headed_link(impl HeadedLink)`, overridden by `ICEDWRIGHT_HEADED` (`1`, `on`, `true`, `step`, `off`) and `ICEDWRIGHT_SLOW_MO`, parsed once by `EnvOverrides` with `CI` and `XDG_RUNTIME_DIR`; `CI` turns headed mode off with one line on stderr when it would connect to studio's default socket, but keeps a `headed_socket` or `headed_link` named in code, since that is the test's own peer and a person is not needed. The harness mirrors studio's `HeadedMessage` and `HeadedReply` in the same serde shape, since it cannot depend on studio, and its link is its own `HeadedLink` trait (send bytes, receive one JSON frame), mocked with mockall, rather than the remote client's transport, which lives in `icedwright-remote` above the harness. After boot settles it sends `hello` with the boot frame, so studio can show the first step's frame before; in step mode each outermost step first sends `paused` and blocks until `continue` or `run`; each step then sends `step`, with the frame after it as a binary PNG frame drawn as trace frames are (caret hidden, no extra turn), and blocks until `ack`, which studio holds back for the slow-motion time, so pacing never sleeps. A wait on studio for a step is bounded by the hang window plus the slow-motion time (`HeadedLink::receive` takes the bound, and the Unix link sets it as the socket's read and write timeouts); studio that stays connected but neither takes the step nor acknowledges it in that time fails the step with `Hung { cause: HeadedStudio }` and closes the link. Only a step-mode pause waits without a bound, because a person may hold it. A finished wait on studio counts as progress, and the watchdog never measures it. The step record comes from a `TraceWriter` the stream keeps, through the new `TraceWriter::last_step`, so studio receives exactly what a trace holds. Any link error closes it with one line and the test carries on headless. When nothing listens on the socket the harness says so in one line and runs headless; it does not start `icedwright-studio headed` itself, because waiting for a child's socket to appear needs either a fixed delay or a readiness signal studio does not send. The end-to-end tests stand in for studio on a real Unix socket and check that step mode pauses before every step, that a headed run in slow motion writes a trace `compare` finds equal to a headless run's, and that a closed or absent studio leaves the test passing.
- What a trace records beyond messages, trees and frames, filled from what the harness already knows so tracing still changes nothing: an action's point (`StepKind::Action::point`, from its `ActionReport`) and its call log (`Step::log`: frames waited for actionability, scrolls, a nudged press, where it pressed, how many events were captured, the report's warnings); an `expect`'s attempts (the readings in a failure's call log, or one line saying on which attempt a pass held); the task changes seen while the step ran (`Step::tasks`, by diffing task states after each turn, so a task first seen already held is noted as spawned then held); the source of every file a step names, found under `CARGO_MANIFEST_DIR` or the directory it runs in and every directory above, since `file!()` is relative to the workspace; and attachments (`Harness::attach(name, bytes)`, plus the screenshot of a failed `expect`). Input events are not recorded yet; the Log tab shows the call log instead.
- The headed protocol carries what studio needs to show a live test as it shows a trace: `hello` has the boot tree (`tree`) and the boot frame, `step` has the tree after it when it changed (`tree`), and `paused` has the next step's `kind` and its `depth` (0 for a step the test called itself). Studio's replies add `step_into`, which pauses before the next step at any depth (the harness otherwise pauses only before outermost steps), and `pause`, which acknowledges a step and turns step mode on, so a running test can be paused at its next step. Steps nest only where a step calls another, so for most tests Step into behaves as Step over.
- Review mode (`icedwright-studio review [--out-dir DIR]`) lists, accepts and rejects through `icedwright::snapshot::review`, so studio depends on `icedwright` itself rather than only as a dev-dependency; the rules (`CI` refuses, a changed baseline refuses) are the library's. `Services::snapshots` is a `PendingSnapshots` trait (default output directory, list, accept, reject) over `FsPendingStore`, with the output directory and `CI` taken from `SnapshotEnv`. Images are decoded once when the list is read. Baseline, actual and diff are frame views side by side (`widgets::frame_view`, with the diff drawn over the actual), not one compare with a divider, and masked regions are not outlined, because `pending.json` does not record them. Semantic snapshots are shown as the count `pending_insta` gives, with the `cargo insta review` reminder, as the terminal review does. `cargo icedwright review --studio` starts `icedwright-studio review --out-dir <out>` and refuses a filter, since studio lists every entry. The terminal review has no `[o]pen in studio` choice yet.
- The coverage view (`icedwright-studio coverage FILE`, or the path field) reads a per-test coverage file or the merged report through `CoverageFile::from_json` behind `Services::coverage` (`CoverageSource`), and lists variants produced (with counts) and not produced, nodes acted on (with their actions), and interactive nodes not acted on, deciding "interactive" from the last path segment's role as `coverage merge` does. Nodes only seen are counted, not listed.
- The probe merges annotations with the same bounds into one node, so a `List` around a column of one row became that row. Studio's `list` helper pads the column's bottom by two pixels, and the pending snapshot list puts the annotation around its scrollable. The step list and the tree still have the problem with a single row.
- Studio's tests write their fixture trace from a thread named `studio_fixture::fixture_<name>`, find it wherever `ICEDWRIGHT_TRACE_DIR`, `ICEDWRIGHT_OUT_DIR` or the configured directory sent it, and delete it and its screenshots once read, so they pass under `cargo xtask determinism` and add no trace of their own to its count. With `ICEDWRIGHT_TRACE=off` the fixture is not written and those tests fail and say why.
- `cargo icedwright` is clap, as `cargo-icedwright`, and skips the `icedwright` argument cargo passes. Commands: `review [FILTER] [--accept-all | --reject-all] [--out-dir DIR]` over `icedwright::snapshot::review` (the score printed is changed pixels over all pixels against `max_diff_ratio`), `trace open <TRACE>` and its alias `open <TRACE>` (starts `ICEDWRIGHT_STUDIO` or `icedwright-studio` from `PATH` with `trace <TRACE>` and waits), `coverage merge [FILES..] [--out-dir] [--output] [--summary]` (reads every `.json` under `<out>/coverage` by default, writes `<out>/coverage-merged.json` in the per-test format with `test: "merged"`, and prints or writes the Markdown summary; an interactive node is one whose last path segment names an interactive role, so nodes named by test id are left out) and `audit rules`. The file system, child processes and the terminal are traits with mockall tests; the pending store is mocked with `mockall::mock!`, since the library's mock is test-only.
- What a trace, a run and a coverage file say lives in `icedwright-insight`, a lockstep crate that studio and the CLI both depend on, so neither repeats the other: `StepInfo` (a step with its trees parsed and target resolved, with its label, title, failure, closest node, marker and timing), `TraceInfo` (a trace without decoded frames), `FailureSummary`, the locator picker (`pick`, `picked`, `query`), the nextest commands and output reader, and `CoverageReport`. Studio's `StepModel` is a `StepInfo` with its frames decoded into `FrameImage`s and derefs to it, so studio's own code and docs read as before; studio's `model`, `inspect`, `runner` and `coverage` modules re-export the shared items. Decoding to iced images stays in studio; `insight::frame::decode_png` gives plain RGBA. The crate depends on the harness only for `CoverageFile`.
- So an agent in a terminal gets what a person gets from studio, `cargo icedwright` also has `trace show`, `trace step` (`--tree`, `--frame before|action|after --out`), `trace locate --at x,y`, `trace query`, `tests list`, `tests run [filter] [--trace]`, `review list` and `coverage show`. Each builds one report struct from `icedwright-insight` and prints it as text or, with `--json`, as JSON whose `schema` field names the report and its version (`icedwright/trace-show/1` and so on). `tests run` is headless (`headless_args`, no `ICEDWRIGHT_HEADED`), reads nextest's lines through the shared `OutputReader`, and finds the traces a run wrote by comparing the trace directory's modification times before and after, plus the `trace written to` line in a failing test's output. Cargo is a `Cargo` trait (`output`, and `stream` into a `Lines` sink, since mockall cannot mock `FnMut` arguments) beside `Fs`, `Launcher` and `Terminal`. The `action` frame is drawn in the CLI on plain RGBA: an outline and a cross, without studio's key and text badges. Exit codes: 1 failed, 2 usage, 3 a test failed in `tests run`, 4 a locator that does not parse in `trace query`.

## Open questions

- Should traces be readable in a browser, as Playwright's are? The README puts web targets out of scope. Recommendation: no; keep the format documented so a web viewer could be written later.
- Should the recorder write `.ice` scripts as well as Rust? Recommendation: no. `.ice` can only expect text.
- Is `zip` the right container? It allows random access to blobs, which studio needs for scrubbing large traces. Recommendation: yes, with deflate only, so it stays pure Rust and statically linkable.
- Should `review` also accept insta snapshots so there is one command? Recommendation: no; insta's own review is good and its file format is insta's to change.
