# Effects

Every future an iced program starts goes through the harness's executor ([harness.md](harness.md)), so the harness already sees every task, whatever it does. Wrapping a future in `SaveNote::task(future)`, where `SaveNote` was declared with the probe's `task_name!`, gives it a name, and the name is a type that fixes the future's output, so a test that resolves the save with the wrong value does not compile. In a release build the wrapper is a transparent newtype that only delegates `poll`. Under the harness a test can list pending tasks by name, hold them, release them in a chosen order, fail them, or replace their output without the real future ever being polled. The harness also performs every iced runtime action itself, so the clipboard, windows, dropped files, the system theme and IME events are fakes it owns with no change to the app.

What the harness cannot see is a side effect that never passes through iced's runtime. iced 0.14 has no runtime action for opening a URL, showing a file picker or posting a notification (`iced_runtime-0.14.0/src/lib.rs:34` lists every action), so apps reach for `xdg-open`, `rfd` or D-Bus directly, often synchronously inside `update`, where no harness can intercept them. Those need a trait in the app and a fake in the test, and work fed from threads the app starts itself has to be declared. The later sections show both, and the helpers icedwright ships.

## Named tasks

### Task names are types

```rust
// icedwright-probe, in every feature set
pub trait TaskName: Sized + 'static {
    type Output: Send + 'static;
    const NAME: &'static str;

    /// Names a future. The future's output must be this name's output.
    /// The one public way to start a named task.
    #[track_caller]
    #[must_use]
    fn task<F>(future: F) -> Named<Self, F>
    where
        F: Future<Output = Self::Output> + Send + 'static;
}

/// Names whose output is a `Result`, so a test can fail them with the error type.
pub trait Fallible: TaskName {
    type Ok: Send + 'static;
    type Err: Send + 'static;
}

impl<N, T, E> Fallible for N
where
    N: TaskName<Output = Result<T, E>>,
    T: Send + 'static,
    E: Send + 'static,
{
    type Ok = T;
    type Err = E;
}

/// Declares task names: a unit struct per name and its TaskName impl.
#[macro_export]
macro_rules! task_name { /* .. */ }

#[must_use]
pub struct Named<N, F> { /* F, PhantomData<fn() -> N>, and under `control` the probe state */ }

impl<N, F> Named<N, F> {
    /// Shown in traces and matched by tests. Only evaluated under a harness.
    #[must_use]
    pub fn detail(self, detail: impl FnOnce() -> String + Send + 'static) -> Self;

    /// Marks the task as finished by a thread the harness does not own.
    #[must_use]
    pub fn external(self) -> Self;
}

impl<N: TaskName, F: Future<Output = N::Output>> Future for Named<N, F> {
    type Output = N::Output;
}
```

The `notes` example declares its names in one place, in its own crate, because the app is what calls `SaveNote::task(..)` and it links only the probe:

```rust
// examples/notes/src/api.rs
icedwright_probe::task_name! {
    pub ListNotes: Result<Vec<Summary>, ApiError>;
    pub OpenNote: Result<Note, ApiError>;
    pub SaveNote: Result<Note, ApiError>;
}

// examples/notes/src/desktop.rs
icedwright_probe::task_name!(pub PickFile: Option<PathBuf>);
```

`task_name!` is a declarative macro, the only way to declare a task name; there is no derive. It needs no proc-macro machinery of its own, so the featureless probe's run-time dependencies stay `iced_core` and `icedwright-types`. Each entry expands to a unit struct with `Debug`, `Clone`, `Copy`, `Default`, `PartialEq`, `Eq` and `Hash` derived, and `impl TaskName for SaveNote { type Output = ...; const NAME: &str = concat!(module_path!(), "::", "SaveNote"); }`. The name is the type's own path, `notes::api::SaveNote`, so two names can only share a string if they are the same type, and no duplicate check is needed. Task names are declared in app code, never in tests: a test refers to the app's types.

`SaveNote::task(future)` only compiles when the future's output is `SaveNote::Output`. That check is the same with and without the probe's `control` feature, because it is in the function's signature, so a release build and a test build of the app type-check identically. `Task::perform` already asks for `Send + 'static` outputs, which `TaskName::Output` requires too. `Fallible` is implemented for every name whose output is a `Result`, so a test writes `fail::<SaveNote>(error)` with no further turbofish. On a name whose output is not a `Result` the build fails; with only a blanket impl rustc usually reports the unmet projection (E0271) rather than a custom message, so the docs quote whatever the `fail_not_result.rs` trybuild `.stderr` records.

The `notes` example routes every server call through one helper, so naming them is a type parameter:

```rust
fn call<N, T>(
    &self,
    detail: String,
    call: impl FnOnce(Arc<dyn NotesApi>) -> BoxFuture<'static, Result<T, ApiError>> + Send + 'static,
    to: impl FnOnce(Result<T, ApiError>) -> Message + Send + 'static,
) -> Task<Message>
where
    N: TaskName<Output = Result<T, ApiError>>,
    T: Send + 'static,
{
    let api = self.api.clone();
    let future = N::task(async move { call(api).await }).detail(move || detail);
    Task::perform(future, to)
}

// self.call::<SaveNote, _>(id.to_string(), move |api| api.save(id, text), Message::Saved)
```

There is no stream wrapper. `Stream` lives in `futures-core`, which the featureless probe does not depend on (README, "Crates"), so a named stream type could not exist in a release build. A stream passed to `Task::run` or `Subscription::run` names the futures it awaits instead: inside a `stream::unfold`, `SyncPoll::task(fetch(state)).await` makes every poll a named task.

### What "identity in production" means

`icedwright-probe` has three features (README, "Crates"): `semantics` for annotations ([semantics.md](semantics.md)), `control` for named tasks, and `remote`, which implies both. `task` returns `impl NamedTask<Output = N::Output> + Send + 'static`. Without `control` that is the future itself, with the same size and no wrapper, and `NamedTask`'s `detail` and `external` are no-ops implemented for every future; `Named<N, F>` exists only with `control`. App code compiles the same either way, so the featureless probe needs neither `unsafe` nor `pin-project-lite`. The `detail` closure is dropped unevaluated, and `#[track_caller]` costs nothing because the location is not stored. `TaskName`, `Fallible`, `NamedTask` and `task_name!` exist in every feature combination and use only `std`.

`control` may add `iced_runtime`, for the controller's view of the `Task` streams the harness and the remote endpoint wrap; nothing in the probe needs it yet, so today `control` adds no dependency. The functions an app calls never mention `iced_runtime` types, so turning `control` off cannot break the app's build. `icedwright` depends on `icedwright-probe` with `control` on. icedwright is a dev-dependency, and Cargo's feature resolver (version 2, and version 3, the 2024 edition default) does not enable dev-dependency features for builds that do not need them. `cargo build --release` therefore gets the plain wrapper, and `cargo test` gets the controlled one. The `remote` feature ([remote.md](remote.md)) turns `control` on in a running binary on purpose, and refuses to start in a release profile unless allowed explicitly.

With `control` on, `Named<N, F>` also keeps the caller's `Location` and whether it is external. On first poll it looks for a controller in a thread-local the harness sets while it drives its runtime. With no controller (code polled on some other thread, or a binary without a harness), it behaves as the plain wrapper from then on.

```rust
// icedwright-probe, hidden module `control` under the `control` feature, used by icedwright
// and the remote endpoint
pub trait Controller {
    fn start(&self, meta: ProbeMeta) -> ProbeId;     // name, TypeId of N, output type, location, external, detail
    fn gate(&self, id: ProbeId, cx: &mut Context<'_>) -> Gate;
    fn complete(&self, id: ProbeId) -> Option<Replace> { None }   // the real future finished
    fn finish(&self, id: ProbeId, how: Finish);
    fn rejected(&self, id: ProbeId, payload: Payload) {}          // a Resolve payload made for another name
    fn real_timer(&self, component: &'static str) {}              // time::real_timer
}

/// Installs a controller for the current thread; dropping the guard restores the previous one.
pub fn install(controller: Rc<dyn Controller>) -> Installed;

pub enum Gate {
    Run,
    Hold,
    Resolve(Payload),
}

/// A task output in transit, readable only as the name it was made for.
pub struct Payload(/* private */);

impl Payload {
    pub fn new<N: TaskName>(output: N::Output) -> Self;
    pub fn fail<N: Fallible>(error: N::Err) -> Self;
    pub fn take<N: TaskName>(self) -> Result<N::Output, Payload>;
}

/// A change to the real future's output, made for one name: `replace::<N>`.
pub struct Replace(/* private */);

impl Replace {
    pub fn new<N: TaskName>(map: impl FnOnce(N::Output) -> N::Output + 'static) -> Self;
    pub fn apply<N: TaskName>(self, output: N::Output) -> N::Output;   // unchanged for another name
}

pub enum Finish {
    Completed,
    Resolved,
    Dropped,
}
```

`Fallible` carries `from_ok` and `from_err`, so `Payload::fail::<N>` builds the `Err` without knowing the `Result` type. `replace::<N>` lets the real future run: when it finishes, the wrapper asks `complete`, and a `Replace` made for the same name maps the output; the closure stays with the controller, so it need not be `Send`. A payload or replacement made for another name never loses the real output: a mismatched `Resolve` payload goes back through `rejected` and the real future runs, and a mismatched `Replace` leaves the output unchanged. The typed test API cannot build either mismatch.

With `control` on, `Named` is declared through `pin-project-lite`, which the feature adds, so the probe has no `unsafe` code. Its `PinnedDrop` reports `Dropped`, touching only the unpinned probe state.

`Hold` registers the waker and returns `Pending`. `Resolve` carries a `Payload` the test built with `Payload::new::<N>`, and the wrapper takes it back with `take::<N>` and returns it without polling the inner future, which is then dropped unpolled. An `async` block does nothing until it is first polled, so the request is never sent. A `Named` dropped before it finishes (an aborted `Task::abortable`, a subscription that went away) reports `Dropped`. Type erasure happens inside `Payload`, keyed by `TypeId::of::<N>()`; no signature, hidden or public, hands a test or an app a `Box<dyn Any>`, and the typed test API below can only build a payload of the right type.

### In the test

```rust
impl<P: TestProgram> Harness<P> {
    pub fn tasks(&mut self) -> Tasks<'_, P>;
}

/// Rules, installed before boot through `HarnessConfig::tasks`, or mid-test through `Tasks::rules`.
impl<P: TestProgram> TaskRules<P> {
    pub fn hold<N: TaskName>(&mut self) -> RuleId;
    pub fn route<N: TaskName>(&mut self, reply: impl FnMut(&TaskInfo) -> N::Output + 'static) -> RuleId;
    pub fn route_err<N: Fallible>(&mut self, error: impl FnMut(&TaskInfo) -> N::Err + 'static) -> RuleId;
    pub fn hold_matching(&mut self, pattern: &str) -> RuleId;
    pub fn deny_unrouted(&mut self, pattern: &str) -> RuleId;
    pub fn hold_unnamed(&mut self, origin: impl Fn(&P::Message) -> bool + 'static) -> RuleId;
    pub fn remove(&mut self, rule: RuleId);
}

impl<P: TestProgram> Tasks<'_, P> {
    pub fn rules(&mut self) -> &mut TaskRules<P>;

    // Looking
    pub fn pending(&self) -> impl Iterator<Item = &TaskInfo>;
    pub fn held(&self) -> impl Iterator<Item = &TaskInfo>;
    pub fn all(&self) -> impl Iterator<Item = &TaskInfo>;
    pub fn info(&self, id: impl Into<UntypedTaskId>) -> Result<&TaskInfo>;
    pub fn next<N: TaskName>(&mut self) -> Result<TaskId<N>>;
    pub fn next_within<N: TaskName>(&mut self, timeout: impl Into<VirtualDuration>) -> Result<TaskId<N>>;

    // Acting on the oldest held task of a name; each settles before returning
    pub fn release<N: TaskName>(&mut self) -> Result;
    pub fn resolve<N: TaskName>(&mut self, output: N::Output) -> Result;
    pub fn fail<N: Fallible>(&mut self, error: N::Err) -> Result;
    pub fn replace<N: TaskName>(&mut self, map: impl FnOnce(N::Output) -> N::Output + 'static) -> Result;

    // Acting on one task
    pub fn release_task<N: TaskName>(&mut self, id: TaskId<N>) -> Result;
    pub fn resolve_task<N: TaskName>(&mut self, id: TaskId<N>, output: N::Output) -> Result;
    pub fn fail_task<N: Fallible>(&mut self, id: TaskId<N>, error: N::Err) -> Result;
    pub fn replace_task<N: TaskName>(&mut self, id: TaskId<N>, map: impl FnOnce(N::Output) -> N::Output + 'static) -> Result;
    pub fn cancel(&mut self, id: impl Into<UntypedTaskId>) -> Result;
    pub fn replace_with_message(&mut self, id: impl Into<UntypedTaskId>, message: P::Message) -> Result;
}

/// Copy, Clone, PartialEq, Eq, Hash and Debug are implemented by hand, so they hold for every N.
pub struct TaskId<N>(/* private: UntypedTaskId, PhantomData<fn() -> N> */);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct UntypedTaskId(/* private */);   // From<TaskId<N>>; Display as the per-harness ordinal

/// Untyped: removing a rule needs no output type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RuleId(/* private */);

impl TaskInfo {
    pub fn id(&self) -> UntypedTaskId;
    pub fn name(&self) -> Option<&'static str>;
    pub fn is<N: TaskName>(&self) -> bool;
    pub fn detail(&self) -> Option<&str>;
    pub fn location(&self) -> Option<&'static Location<'static>>;
    pub fn spawn(&self) -> &Spawn;
    pub fn parent(&self) -> Option<UntypedTaskId>;
    pub fn spawned_at(&self) -> VirtualInstant;
    pub fn state(&self) -> TaskState;
    pub fn is_external(&self) -> bool;
    pub fn polls(&self) -> u64;
    pub fn produced(&self) -> &[String];
    pub fn foreign_wakes(&self) -> u32;
}

/// Where a task came from.
#[derive(Debug, Clone)]
pub enum Spawn {
    Boot,
    Update { message: String },
    Subscription,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskState {
    Pending,
    Held,
    Resolved,
    Finished,
    Failed,
    Aborted,
}
```

`resolve::<SaveNote>(value)` only accepts `SaveNote::Output`. `fail::<SaveNote>(error)` exists only when the output is a `Result`, through `Fallible`, and only accepts its error type, so there is no separate "fallible" constructor and no run-time "not fallible" error. Message origins (`MessageOrigin`) are defined in [harness.md](harness.md); `Spawn` here is where a task came from. `replace::<N>` runs the real future and maps its output, for a test that wants the real request with a doctored reply. A `TaskId<N>` remembers its name in its type, so `resolve_task(id, value)` is checked the same way; `UntypedTaskId` is for listings and for actions that do not need the output, such as `cancel`.

`next::<N>()` waits in virtual time (default timeout from the harness) for a task of that name to start and be held, and returns the oldest one not already returned. The name-less methods act on the oldest held task of the name and wait for one the same way. Patterns, which only appear where no output is involved (`hold_matching`, `deny_unrouted`), are exact names or contain `*`, which matches any run of characters. Names are module paths, so `notes::api::*` covers every task declared in the `notes` app's `api` module. They are the one part of task control that is a string, and a pattern that matched no task by the end of the test gives a warning naming it. assertions.md's `ui.expect_tasks()` reads the same table.

A route answers every task of its name with the closure's value. A hold stops it until the test acts. With neither, a named task runs its real future, which is what a test wants when the future calls a fake service. `deny_unrouted("notes::api::*")` turns that default into a failure for the names it covers, so a forgotten route cannot reach a real server.

Rules that boot's tasks must meet go in `HarnessConfig::tasks`, because `boot` starts them before the test body has the harness:

```rust
let config = HarnessConfig::default().tasks(|t| {
    t.deny_unrouted("notes::api::*");
    t.route::<ListNotes>(|_| Ok(vec![summary("n1", "Garden plan")]));
});
```

The test macro in [beyond.md](beyond.md) fills the same field.

## Racing the user

The test that motivated named tasks: a save that returns after the person typed again must not mark the note clean. In the `notes` example the save is debounced by 500 ms:

```rust
#[test]
fn a_save_that_returns_after_more_typing_leaves_the_note_unsaved() -> icedwright::Result {
    let mut h = common::harness()?;
    h.tasks().rules().hold::<SaveNote>();

    h.get_by_role(role::ListItem).name("Garden plan").click()?;
    h.get_by_role(role::TextBox).name("Body").press_sequentially(" Then water.")?;
    h.advance(VirtualDuration::from_millis(500))?;
    assert_eq!(h.tasks().held().filter(|t| t.is::<SaveNote>()).count(), 1);

    h.get_by_role(role::TextBox).name("Body").press_sequentially(" Mulch.")?;
    h.tasks().resolve::<SaveNote>(Ok(note("n1", "Dig the beds. Then water.")))?;

    expect(h.get_by_role(role::Status).name("Unsaved changes")).to_be_visible()?;
    Ok(())
}
```

Without named tasks this test needs a fake server with a gate the test opens, and the order of "typing" and "reply" depends on how the fake and the executor interleave. Here the order is the order of the lines, and `Ok(note(..))` needs no type annotation because `SaveNote::Output` supplies it.

## Ordering

The harness gives these guarantees, and its own tests pin each one:

- `release`, `resolve`, `fail`, `replace`, `cancel` and `replace_with_message` each settle before returning, so the app's `update` for that task's message has run, its follow-up tasks have started, and the tree reflects it. Two calls in sequence produce two updates in that sequence, and the state between them is observable.
- Messages reach `update` in the order their actions reach the harness's channel. With one thread and no randomness that is the same order on every run of the same binary.
- Blocking work (`spawn_blocking`, `tokio::fs`) runs on one thread in spawn order, and counts as pending until it finishes ([harness.md](harness.md)).
- Tasks that become ready in the same settle round on their own, without the test acting, are polled in tokio's wake order: in practice the order their timers were registered or their wakers fired. That order is the same on every run, but tokio does not document it. When a test depends on it, name the tasks and release them explicitly.
- `tokio::select!` without `biased;` and `futures::select!` (as opposed to `select_biased!`) inside app tasks pick a random ready branch. The harness cannot fix that without `--cfg tokio_unstable` ([harness.md](harness.md)); the docs tell apps to use the biased forms.

The release order in practice: a refresh whose note reply arrives before its list reply.

```rust
h.tasks().rules().hold_matching("notes::api::*");
h.get_by_role(role::Button).name("Refresh").click()?;
h.tasks().resolve::<OpenNote>(Ok(note("n1", "Dig the beds.")))?;
expect(h.get_by_text("Dig the beds.")).to_be_visible()?;
h.tasks().resolve::<ListNotes>(Ok(vec![summary("n1", "Garden plan")]))?;
```

## Work from threads the harness does not own

A wake that comes from a thread other than the harness's own and its blocking thread is recorded as a diagnostic on the task, never as an error ([harness.md](harness.md), "Clocks tokio does not own"). Whether such a wake happens during a given step depends on that thread's timing, so failing on it would make icedwright's own verdict flaky. Without a declaration, idle means idle: a wait that reaches its deadline with nothing woken ends there, and its timeout message lists the foreign wakes first.

An app that really does feed the UI from its own threads declares each source, which changes how waits treat it:

```rust
// a one-shot job finished by the app's own worker thread
Task::perform(RebuildIndex::task(worker.rebuild()).external(), Message::Indexed)

// or, in the config, for tasks already named with N::task and for subscriptions fed by a thread
pub enum ExternalSource {
    Named(&'static str),          // a pattern over task names
    Subscriptions,                // any subscription woken from a foreign thread
}
let config = HarnessConfig::default().external_source(ExternalSource::Named("notes::sync::*"));
```

An in-flight external one-shot counts as pending work, like blocking work: `settle` waits for it, and virtual time does not move while it runs, so an app timeout racing it always loses. A declared subscription source never blocks `settle`, because it may never finish. A wait moves virtual time the same way whether or not a subscription source is live, so the app's own tokio timers fire on the way; what the source sends is held until the wait reaches its deadline, and there, instead of failing, the wait calls `Harness::wait_for_external`, which hands over what the source has sent or blocks until it delivers or ends, with virtual time standing still, then settles and evaluates again ([assertions.md](assertions.md); "As built" below says why). A wait that has blocked on a declared source has a fixed real-time ceiling equal to the hang window (120 s by default), counted from when the wait began and reset by nothing, not by deliveries or the messages and tasks they cause ([harness.md](harness.md), "Virtual time"). An `expect` that never passes while a periodic source keeps delivering therefore fails at that ceiling with `Hung { cause: ExternalSources }`, naming the sources, rather than waiting for ever. This is also the supported home for long-lived blocking work: a worker loop that would hold the harness's single blocking thread ([harness.md](harness.md)) runs on the app's own thread instead, with its results arriving through a declared source. Declaring a source is an admission that the order of its results against the test's steps is the thread's business; the docs say so, and recommend a named task resolved by the test where the order matters.

## Unnamed tasks

The harness wraps each `Task<Message>` stream the program returns in its `Instrumented` record before spawning it ([harness.md](harness.md)), so unnamed tasks are visible too, but with less to go on. For each one it knows:

- the spawn: `boot`, a subscription, or the `update` that returned it, with that message's `Debug` text, captured before `update` consumes the message;
- the virtual instant it started, its poll count, and whether it is waiting, finished or aborted;
- the `Debug` text of every message it produced;
- whether it was ever woken from a foreign thread;
- any named probes running inside it, as children.

Each message's `Debug` text is formatted once, when it is applied. A task's record holds its spawn and its produced texts behind an `Arc`, and every `TaskInfo` taken of it shares them, so taking the infos each turn copies no message text however large the messages are (`task_records_share_message_text_instead_of_copying_it`).

It does not know the file and line of the `Task::perform` that made it, or the future's type. `Task` stores a boxed stream of `Action<T>` and nothing else (`iced_runtime-0.14.0/src/task.rs:21`), and `Task::perform` has no `#[track_caller]`, so that information is gone by the time the harness sees the task. Named probes record both. upstream.md's `track-caller` puts `#[track_caller]` on `Task::perform`, `future`, `run`, `stream` and `sip` and keeps a `&'static Location` in `Task`, with `Task::location()` to read it. Until that lands, `location()` is `None` for unnamed tasks.

An unnamed task can still be held and replaced, at the message boundary, where the type is the program's own `P::Message`. `hold_unnamed(|m| matches!(m, Message::Refresh))` holds every task started by `update(Refresh)`; the harness does not poll its stream. `replace_with_message(id, Message::ListLoaded(Ok(list())))` drops the stream and queues the message as if the task had produced it. There is no `resolve` or `fail` for unnamed tasks, because they have no name type to check an output against. The trace marks replaced tasks so a reviewer can see that the message never came from the real future.

## Two ways to fake a service

Many apps already put their network behind a trait annotated `#[cfg_attr(test, mockall::automock)]` and test their orchestration against the mock. The `notes` example does: `NotesApi` has a reqwest implementation, a `mockall` mock in its unit tests, and a channel-backed fake for harness tests ([testing.md](testing.md)). Named tasks do not replace that. They work at a different level.

| | `mockall` on the trait | a fake implementation of the trait | named tasks |
|---|---|---|---|
| What it replaces | one network call, inside the orchestration | the whole service, in-process | a whole future, at the message boundary |
| What still runs | the orchestration: token refresh, retries, multi-step saves | the orchestration and the UI | the UI; nothing below the probe |
| What a test asserts | the arguments and call counts the app sent | what the app sent, and what the user saw | what the user sees while the task is pending, and after it resolves in a chosen order |
| Timing control | the mock answers immediately | whatever the fake does; its async calls can be named tasks | hold, release in order, resolve late |
| Where it works | unit tests inside the crate | harness tests anywhere | harness tests anywhere, including `tests/` |

`#[cfg_attr(test, ...)]` generates the mock only when the library itself is compiled as a unit test. Integration tests in `tests/` link the library built without `cfg(test)` and cannot name it. A harness test that wants the real orchestration to run therefore needs a hand-written fake, the mock exported behind a `test-support` feature (`cfg_attr(any(test, feature = "test-support"), mockall::automock)`), or a harness test that lives inside the crate.

The rule icedwright's docs give:

- Keep `mockall` unit tests for orchestration logic. Every network call still sits behind a trait.
- In UI tests, name each task that leaves the process and answer it with a route or a hold. This is faster to write, needs no fake, and is the only way to test ordering.
- When a UI test is about what the app sends, or must run the real orchestration, inject a fake implementation of the trait through the app's constructor. Its async methods can return named tasks (below), so the test can still hold and order them.

## System fakes

These need no change to the app, because the harness performs the runtime actions and owns the event stream. The full action table is in [harness.md](harness.md). Each fake's starting state is a `HarnessConfig` field, so it is in place before `boot`.

### Clipboard

```rust
impl<P: TestProgram> Harness<P> {
    pub fn clipboard(&mut self) -> &mut FakeClipboard;
}

#[derive(Debug, Clone, Default)]
pub struct FakeClipboard { /* .. */ }

impl FakeClipboard {
    pub fn with_text(text: impl Into<String>) -> Self;
    pub fn text(&self) -> Option<&str>;
    pub fn primary(&self) -> Option<&str>;
    pub fn set_text(&mut self, text: impl Into<String>);
    pub fn set_primary(&mut self, text: impl Into<String>);
    pub fn clear(&mut self);
    pub fn deny(&mut self, denied: bool);
    pub fn writes(&self) -> &[ClipboardWrite];
}

#[derive(Debug, Clone)]
pub struct ClipboardWrite {
    pub kind: iced::clipboard::Kind,
    pub contents: String,
    pub at: VirtualInstant,
    pub by: Writer,   // Widget(window::Id) or Task(UntypedTaskId)
}
```

`FakeClipboard` implements `iced_core::Clipboard` (`iced_core-0.14.0/src/clipboard.rs:5`), so it is the clipboard every `UserInterface::update` receives, and it also answers `clipboard::Action::Read` and `Write` from tasks (`iced_runtime-0.14.0/src/clipboard.rs`). Standard and primary are separate, unlike iced_test's emulator, which keeps one slot for both (`iced_test-0.14.0/src/emulator.rs:539` to `551`), so a test can tell a selection that fills the primary from a copy that fills the standard clipboard. `deny(true)` makes reads return `None` and drops writes, which is how a sandboxed or remote session behaves. assertions.md's `ui.expect_clipboard()` reads the same state.

```rust
h.get_by_text("Dig the beds.").select_text(..)?;
assert_eq!(h.clipboard().primary(), Some("Dig the beds."));
h.keyboard().press(chord!(Ctrl + C))?;
assert_eq!(h.clipboard().text(), Some("Dig the beds."));
```

### Windows

Window actions are applied to `WindowInfo` ([harness.md](harness.md)) and answered from it. Requests with no headless meaning (`Drag`, `DragResize`, `ShowSystemMenu`, `RequestUserAttention`, `SetIcon`, mouse passthrough) are recorded:

```rust
impl<P: TestProgram> WindowRef<'_, P> {
    pub fn requests(&self) -> &[WindowRequest];
}

#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum WindowRequest {
    Drag,
    DragResize(window::Direction),
    ShowSystemMenu,
    RequestUserAttention(Option<window::UserAttention>),
    SetIcon,
    MousePassthrough(bool),
}
```

so a test can assert that a custom title bar's drag area asked for `Drag`, without a window manager.

### Dropped and hovered files

```rust
impl<P: TestProgram> WindowRef<'_, P> {
    pub fn hover_files(self, paths: impl IntoIterator<Item = impl Into<PathBuf>>) -> Result;
    pub fn leave_files(self) -> Result;
    pub fn drop_files(self, paths: impl IntoIterator<Item = impl Into<PathBuf>>) -> Result;
}
```

These send `window::Event::FileHovered` once per path, then `FilesHoveredLeft` or one `FileDropped` per path, which is what winit sends (`iced_core-0.14.0/src/window/event.rs:48` to `76`). The events go through `UserInterface::update` and are then broadcast to subscriptions, so an app listening with `event::listen_with` sees them. `drag_to` from outside the window, in [actions.md](actions.md), moves the cursor over a target first and then calls `drop_files`.

winit does not deliver file drops on Wayland (the same doc comments say "Wayland: Not implemented"). With `HarnessConfig::platform` set to `Platform::Wayland`, `drop_files` returns `HarnessError::UnsupportedAction` quoting that, which lets a test check the app's fallback under the platform many Linux users run.

### System theme

`HarnessConfig::system_theme` sets the starting mode, and `h.set_system_theme(mode)` changes it mid-test. `iced::system::theme()` is answered from it, and a change broadcasts `SystemThemeChanged`, which drives `iced::system::theme_changes()` (`iced_runtime-0.14.0/src/system.rs`). An app that asks for the theme at boot and subscribes to changes is covered on both paths. In the `windows` example:

```rust
let mut h = Harness::builder(windows::program()).system_theme(theme::Mode::Dark).build()?;
assert_eq!(h.main_window()?.info().theme_mode, theme::Mode::Dark);
h.set_system_theme(theme::Mode::Light)?;
assert_eq!(h.main_window()?.info().theme_mode, theme::Mode::Light);
```

### IME

The input side, composing text through `input_method::Event::Opened`, `Preedit(text, range)`, `Commit(text)` and `Closed` (`iced_core-0.14.0/src/input_method.rs:157`), is the `Ime` device in [actions.md](actions.md). The platform side is here. The harness records the `InputMethod` the focused window last asked for in `State::Updated` (`iced_runtime-0.14.0/src/user_interface.rs:631`): enabled or disabled, the cursor rectangle, the purpose and any preedit the widget draws itself. `h.input_method(window)` returns it. IME events sent while the focused window's request is `Disabled` fail with `ActionError::ImeNotEnabled`, because winit only enables IME on a window whose widgets asked for it. actions.md decides whether `fill` falls back to key events for a custom field that takes text but never asks for IME.

### Opening URLs

There is no iced 0.14 runtime action for this, so it is not a harness fake. It belongs in the next section.

## Services the harness cannot fake

File pickers through the XDG portal (`rfd`, `ashpd`), desktop notifications over D-Bus, opening URLs and folders, a browser-based sign-in, secret storage, tray icons and spawned processes all bypass iced's runtime. The harness sees, at most, an anonymous future, and an effect that runs synchronously inside `update` it does not see at all.

There are two answers, by effort:

- An async effect that already runs in a `Task` can be named where it is built. `PickFile::task(async { .. })` lets a test `resolve::<PickFile>(Some(path))`, and the portal is never contacted because the future is never polled.
- Anything synchronous, anything a test needs to inspect in detail, and anything the app must not do by accident in a test goes behind a trait the app owns, with the real implementation in production and a fake in tests. That is the network-trait pattern applied to the desktop:

```rust
#[cfg_attr(test, mockall::automock)]
pub trait Desktop: Send + Sync {
    fn open_url(&self, url: &str) -> Result<(), String>;
    fn pick_file(&self) -> BoxFuture<'static, Option<PathBuf>>;
}

pub struct XdgDesktop;

impl Desktop for XdgDesktop {
    fn open_url(&self, url: &str) -> Result<(), String> {
        open::that_detached(url).map_err(|error| error.to_string())
    }
    fn pick_file(&self) -> BoxFuture<'static, Option<PathBuf>> {
        PickFile::task(async {
            rfd::AsyncFileDialog::new().pick_file().await.map(|file| file.path().to_path_buf())
        })
        .boxed()
    }
}
```

The app takes `Arc<dyn Desktop>` in its constructor, beside its network trait. Adopting this in an existing app is a production change, which the docs' adoption guide explains generically, since a test suite should not change production code without the app's owner deciding to.

### `icedwright::fake`

icedwright ships a recorder that makes the test-side fake a few lines long and plugs it into task control. Its async half is typed by a task name, so the fake's reply type is the name's output:

```rust
/// Clone is implemented by hand (it clones the Arc), so it needs no bound on Req or Resp.
pub struct Calls<Req, Resp> { /* Arc<Mutex<..>> */ }

impl<Req, Resp> Calls<Req, Resp>
where
    Req: Clone + std::fmt::Debug + Send + 'static,
    Resp: Send + 'static,
{
    pub fn new(name: &'static str) -> Self;
    #[must_use]
    pub fn reply_with(self, reply: impl FnMut(&Req) -> Resp + Send + 'static) -> Self;
    pub fn call(&self, request: Req) -> Result<Resp, Unanswered>;
    pub fn call_async<N>(&self, request: Req)
        -> Named<N, impl Future<Output = Resp> + Send + 'static + use<N, Req, Resp>>
    where
        N: TaskName<Output = Resp>;
    pub fn calls(&self) -> Vec<Req>;
}
```

`call` records the request and answers with the `reply_with` closure. With no closure set it returns `Unanswered { fake, request }`, which the fake's trait method maps into its own error type or, for a method that cannot fail, records so that the step fails with `HarnessError::Unanswered`; a fake never answers with an invented value, which would hide a missing set-up. `call_async::<N>` returns a probe of name `N`, with the request's `Debug` text as its detail, so `h.tasks().rules().hold::<PickFile>()` and `resolve::<PickFile>` work on it as on any named task. Unheld, it answers from `reply_with`, and with no closure and no route it fails the step with `HarnessError::Unanswered`. Tasks from `Calls` are exempt from `deny_unrouted`, since they are already fakes.

```rust
#[derive(Clone)]
struct FakeDesktop {
    opened: fake::Calls<String, Result<(), String>>,
    picks: fake::Calls<(), Option<PathBuf>>,
}

impl Desktop for FakeDesktop {
    fn open_url(&self, url: &str) -> Result<(), String> {
        self.opened.call(url.to_owned()).unwrap_or_else(|unanswered| Err(unanswered.to_string()))
    }
    fn pick_file(&self) -> BoxFuture<'static, Option<PathBuf>> {
        self.picks.call_async::<PickFile>(()).boxed()
    }
}

#[test]
fn a_link_in_a_note_opens_in_the_browser() -> icedwright::Result {
    let dir = TempDir::for_test()?;
    let desktop = FakeDesktop {
        opened: fake::Calls::new("desktop.open_url").reply_with(|_| Ok(())),
        picks: fake::Calls::new("desktop.pick_file"),
    };
    let program = notes::program(Box::new(FakeNotesApi::new()), Box::new(desktop.clone()), dir.path().into(), Locale::EN_GB);
    let mut h = Harness::new(program)?;

    h.get_by_role(role::ListItem).name("Garden plan").click()?;
    h.get_by_role(role::Link).name("Seed catalogue").click()?;
    assert_eq!(desktop.opened.calls(), ["https://example.org/seeds"]);
    Ok(())
}
```

`Calls` is in `icedwright`, a test dependency, so nothing here reaches a release build. The trait and the real implementation are the app's.

## Edge cases and failure modes

| Situation | What the user sees |
|---|---|
| resolving or routing a task with the wrong output type | a compile error naming `N::Output` |
| `fail` on a task whose output is not a `Result` | a compile error: the bound `N: TaskName<Output = Result<T, E>>` is not met |
| two `task_name!` entries with the same identifier in one module | a compile error: the struct is defined twice. Different modules give different names, so two names never share a string |
| declaring a task name in a test file | it compiles but names nothing the app spawns, so `next::<N>()` ends in `NoTask`; the docs say names belong in the app |
| acting on a finished, resolved or aborted task | `HarnessError::TaskGone { task, state }` |
| `next::<N>()` with nothing started before the timeout | `HarnessError::NoTask { name, timeout }`, listing the names of tasks that did start, nearest first |
| a named task starts with `deny_unrouted` covering it | the step fails with `HarnessError::Unrouted { task }`, naming its location, and the task is held, not run |
| a pattern that matched no task | a warning at the end of the test naming the pattern |
| held tasks still pending when the test ends | a warning listing them on drop; `h.finish()` returns it as an error |
| a foreign wake on an undeclared source | a diagnostic on the task; the step's verdict is unchanged |
| a declared external source that never finishes, or never delivers what the wait needs | the wait ends at the fixed ceiling with `Hung { cause: ExternalSources }` |
| two versions of `icedwright-probe` in one build | the harness's controller is invisible to the other copy, whose tasks run unnamed. README's versioning ruling and CI's duplicate check keep it from happening; if it does, the harness reports it as [semantics.md](semantics.md) does for annotations |
| a named future polled outside the harness thread (`futures::executor::block_on` on a `std::thread`) | it runs uncontrolled, and the harness cannot see it |
| `replace_with_message` on a task that has already produced messages | allowed; the trace shows the real messages and then the replacement |
| the clipboard read by a widget during `update` when denied | `None`, which the widget treats as empty, as on a real system with no clipboard owner |
| `drop_files` with `Platform::Wayland` | `UnsupportedAction` quoting iced's platform note |
| IME events with IME disabled | `ActionError::ImeNotEnabled`, naming the focused widget if it has a semantic node |

The task errors are `HarnessError` variants, listed with the rest in [harness.md](harness.md).

## Tests

Unit tests:

- `Named` against a fake `Controller`: `Run` polls the inner future; `Hold` returns `Pending` and stores the waker; `Resolve` returns the payload's value and never polls the inner future (the inner future sets a flag when polled); a `Named` dropped mid-flight reports `Dropped`; with no controller installed it behaves as the plain wrapper. The same file runs under Miri in the scheduled job, which installs nightly ([ci-release.md](ci-release.md)).
- A named task without the `control` feature: `size_of_val` of what `task` returns equals the input future's, and the detail closure is never called.
- `Payload`: `take::<N>` on a payload made for `N` returns the value; for another name it returns the payload unchanged.
- `task_name!`: each entry has the declared `NAME` and `Output`.
- `task_name!`: a name declared in `notes::api` has `NAME == "notes::api::SaveNote"` and the declared `Output`; the generated struct is `Copy` and `TaskId<SaveNote>` is `Copy`.
- The rule engine: the most recent matching rule wins; `notes::api::*` matches `notes::api::SaveNote` and not `notes::apis::SaveNote`; `deny_unrouted` exempts `Calls` tasks; rules in `HarnessConfig::tasks` apply to tasks `boot` starts; an unused pattern gives its warning.
- The task table: `next::<N>` returns the oldest held task of that name not yet returned; state transitions reject acting on finished tasks.
- External sources: an in-flight `N::task(..).external()` future keeps a fake harness unsettled and the clock still; a declared subscription source makes an idle wait call `wait_for_external`; an undeclared foreign wake leaves the verdict alone and adds a diagnostic.
- `FakeClipboard`: standard and primary are separate; `deny` drops writes and records them; writes carry the right `Writer`.
- `fake::Calls`: records requests in order, answers from `reply_with`, returns `Unanswered` with the name and request when unset; `call_async::<N>` without a route answers from `reply_with`.
- `WindowRequest`: a `window::drag` task records `Drag` for that window.

Compile-fail tests with `trybuild`, in `crates/icedwright-probe/tests/compile_fail/` for the probe and `crates/icedwright/tests/compile_fail/` for the harness side, each with its committed `.stderr`:

- `task_wrong_output.rs`: `SaveNote::task(async { 3 })` fails, with and without `control` (the file is run twice, once per feature set).
- `resolve_wrong_type.rs`: `tasks().resolve::<SaveNote>(vec![summary()])` fails.
- `route_wrong_type.rs`: `rules().route::<ListNotes>(|_| Ok(note()))` fails.
- `fail_not_result.rs`: `tasks().fail::<PickFile>(..)` fails, because `PickFile::Output` is an `Option`; the committed `.stderr` decides the wording the docs quote.
- `fail_wrong_error.rs`: `tasks().fail::<SaveNote>("offline")` fails, because `SaveNote::Err` is `ApiError`.
- `task_id_mismatch.rs`: `resolve_task(save_id, ..)` where `save_id: TaskId<SaveNote>` and the value is `ListNotes::Output` fails.
- `calls_wrong_name.rs`: `Calls<(), Option<PathBuf>>::call_async::<SaveNote>` fails, because the outputs differ.
- `unused_named.rs`, with `#![deny(unused_must_use)]`: a `Named` built and dropped without being awaited or passed on fails.

End-to-end tests against the `examples/` apps, through each app's `common::harness()` or its entry point as [testing.md](testing.md) lists it. testing.md owns the catalogue and the list of milestone tags; each test carries, in brackets, the milestone of the latest feature it uses, and untagged tests are Core:

- `notes`: hold `SaveNote`, type, let the debounce fire, type again, resolve: the unsaved status stays. Resolve before the second typing: it goes.
- `notes`: `fail::<SaveNote>(ApiError::Offline)`: the offline banner with Retry appears; Retry starts a new held `SaveNote`.
- `notes`: a `SaveNote` held through `HarnessConfig::tasks` before boot is held on its first poll.
- `notes` [Tasks, fakes and iced-cube]: hold `notes::api::*`, refresh, resolve `OpenNote` before `ListNotes`, then the other order: each order shows the intermediate state it should, and the final trees are equal.
- `notes` [Tasks, fakes and iced-cube]: after a failed save, `next::<SaveNote>()` returns the retry as a different id from the first.
- `notes` [Tasks, fakes and iced-cube]: `replace::<SaveNote>` that changes the returned text: the real save runs, and the reader shows the replaced text.
- `notes` [Tasks, fakes and iced-cube]: `deny_unrouted("notes::api::*")` with a route missing: the step fails with `Unrouted` naming the location in `examples/notes/src`.
- `notes` [Tasks, fakes and iced-cube]: `hold_unnamed` on the message that starts an import, then `replace_with_message`: the trace marks the replacement and the imported note appears.
- `notes`: `pending()` after a click lists both the named probe and its enclosing unnamed task, with the spawning message's `Debug` text.
- `notes` [Tasks, fakes and iced-cube], against its channel-backed `NotesApi` fake: a save sends the edited text once, and the fake's async call held as a named task can be released after more typing with the same outcome as the route-based test.
- `notes` [Tasks, fakes and iced-cube] clipboard: copy fills the standard clipboard and not the primary; selecting reader text fills the primary; `deny(true)` makes paste insert nothing.
- `notes` [Tasks, fakes and iced-cube] files: `hover_files` shows the drop zone, `leave_files` hides it, `drop_files` with a Markdown file imports it; with `Platform::Wayland` the drop fails and the import through the `Desktop` picker, `resolve::<PickFile>(Some(path))`, imports the same note.
- `notes` [Tasks, fakes and iced-cube] IME: composing `nihon` then committing `日本` in the editor gives `日本`; the recorded request has purpose `Normal` and a cursor rectangle inside the editor; a commit with nothing focused fails with `ImeNotEnabled`.
- `notes` [Tasks, fakes and iced-cube] links: a link in a note opens through the `Desktop` fake, and `calls()` holds its URL.
- `windows` [Visual snapshots and the matrix] theme: boot dark, switch to light mid-test, and the window whose `theme` returns `None` follows; the one returning `Some` does not.
- `leaky` [Tasks, fakes and iced-cube]: its thread-fed channel declared as `ExternalSource::Subscriptions`, an `expect` on the ticker's next value waits for it and passes with virtual time unchanged; undeclared, the same `expect` ends idle with the foreign wake named first.

## Docs

Pages from docs-site.md's navigation:

- "Tasks and side effects": task names, routes, holds, release order, the race test, external sources, the system fakes, the trait pattern with the `Desktop` example, and the comparison of mocks, fakes and named tasks.
- "Coming from iced_test": replacing hand-fed reply messages with routes.
- Reference "Tasks": `TaskName`, `task_name!`, `SaveNote::task`, `Named::external`, `Named`, the `control` feature, `Tasks`, `TaskRules`, `TaskId`, `TaskInfo`.
- Reference "Fakes": `FakeClipboard`, `WindowRequest`, files, theme, IME, `Platform`, `fake::Calls`.
- Reference "Errors": the task and fake variants.

## Interfaces

What this part provides:

- In `icedwright-probe`, in every feature set: `TaskName` with `SaveNote::task(future)` as the one way to start a named task, `Fallible`, `task_name!`, `Named<N, F>` with `detail` and `external`. Under `control`, the hidden `Controller`, `Gate`, `Payload`, `Finish` and `ProbeMeta`. With `remote`, [remote.md](remote.md) implements `Controller` over its endpoint so a running binary's tasks can report and wait on a gate; its wire form carries `TaskName::NAME` and, for resolutions, a serialised output, which remote.md types per request. There is no `stream` and no `try_task`; remote.md drops both from its list.
- In `icedwright`: `Tasks`, `TaskRules<P>`, `TaskId<N>`, `UntypedTaskId`, `TaskInfo` with accessor methods including `detail()` and `is::<N>()`, `TaskState` (`Pending`, `Held`, `Resolved`, `Finished`, `Failed`, `Aborted`), `Spawn`, `RuleId` (untyped, for remote.md too), `ExternalSource`, `FakeClipboard`, `ClipboardWrite`, `Writer`, `WindowRequest`, `Platform`, `fake::Calls` and `fake::Unanswered`.
- Task lifecycle events for `StepObserver` ([tooling.md](tooling.md)): spawned, held, released, resolved, replaced, finished, failed and aborted, each with the `UntypedTaskId` and name.
- For [assertions.md](assertions.md): held tasks count as idle, since only the test can move them; declared external sources turn an idle wait into `wait_for_external`; `Tasks::pending()` for failure reports and `ui.expect_tasks()`. For [beyond.md](beyond.md): `h.tasks().held()` yields `TaskInfo`s with names, and `release_task` takes one at a time. This file defines no separate fixture handles for clipboard, files, windows or IME; beyond.md's fixtures set the `HarnessConfig` fields instead.

What this part assumes:

- [harness.md](harness.md): `Instrumented` task records, the thread-local controller slot, `HarnessConfig::{tasks, external_source, clipboard, platform}`, `WindowRef`, `Harness::input_method`, `wait_for_external` and its fixed ceiling, settle-after-act, `VirtualInstant` and `VirtualDuration`, and the hang detector.
- [actions.md](actions.md): `select_text`, `press_sequentially`, `keyboard().press`, `chord!`, the `Ime` device, `ActionError::ImeNotEnabled`, and `drag_to` calling `drop_files`.
- [assertions.md](assertions.md): `expect(handle)`, `ui.expect_tasks()` and `ui.expect_clipboard()`.
- [semantics.md](semantics.md) and [locators.md](locators.md): `role::Link`, `role::Status`, `role::ListItem`, `role::TextBox`, `role::Button`.
- [testing.md](testing.md): the `notes` catalogue entry gains a `Desktop` trait (opening links, and a file picker as the import fallback), a link inside a note, an unsaved-changes status, and its `task_name!` declarations; `leaky`'s ticker feeds a channel the tests can declare.

## Open questions

- Should unrouted named tasks run or fail by default? Running is right when the future calls an injected fake, failing is right when it would reach the real world. Recommendation: run by default, and have the `notes` example and the docs start every UI test helper with `deny_unrouted` for the names that leave the process.
- Should the module-path name be shortened for display (`api::SaveNote` rather than `notes::api::SaveNote`)? Traces and failure messages read better short, but patterns must match the full path. Recommendation: show the full path; it is what a pattern is written against.
- Should the probe offer `N::perform(future, map) -> Task<M>`? It reads better, but returns an `iced_runtime` type, and only `control` brings `iced_runtime` in, so the function would vanish from release builds. Recommendation: no; `Task::perform(N::task(..), ..)` is one extra call.
- Should the featureless probe take `futures-core` (no dependencies of its own) so it can offer a stream wrapper? Recommendation: not yet; naming the futures a stream awaits covers the cases in the examples.
- Should a probe register with the harness when it is constructed or when first polled? Construction happens inside `update`, before iced has spawned anything, and some futures are built and never run. Recommendation: first poll, with the location captured at construction through `#[track_caller]`.
- Should `fake::Calls` live in its own crate so an app can export fakes behind a `test-support` feature without depending on the whole harness? Recommendation: start inside `icedwright::fake`, and split it out if a consumer asks.
- Should `replace_with_message` exist at all, given it can produce states the real task never would? It is the only control over unnamed tasks, and the trace marks it. Recommendation: keep it, and say in its docs that a named task with `resolve` is the better tool.

## As built

The first implementation departs from the text above in these places, each for the reason given:

- `Tasks::next::<N>()` and `next_within` are `next_held::<N>()` and `next_held_within`, because a method named `next` is mistaken for `Iterator::next` (clippy's `should_implement_trait`) and the workspace denies warnings.
- `Tasks::release_unnamed(id)` lets an unnamed task held by `hold_unnamed` run, which the plan had no way to do.
- A `deny_unrouted` rule applies only when no hold, route or `hold_matching` rule matches the task; among those, the most recent matching rule wins.
- Tasks started by `fake::Calls::call_async` are recognised by the file their name was given in, so they are exempt from `deny_unrouted` without a field in the probe's `ProbeMeta`. An unanswered call reports `HarnessError::Unanswered` through a thread-local sink the harness installs, and the task stays pending.
- `ExternalSource::Named(pattern)` marks every named task whose name matches as external, as `Named::external` does for one task.
- A foreign wake is recorded only after the woken task has been scheduled, and a wait counts as delivered any foreign wake recorded since the start of the last runtime round, so a delivery that races the end of a settle is never lost.
- A wait on a declared subscription source no longer blocks as soon as nothing the harness can see is due. tokio does not expose its timer queue, so the harness cannot tell an app with a pending `tokio::time::sleep` or `iced::time::every` from an idle one, and blocking there starved those timers until the real-time ceiling. Jumping to the deadline instead would make the virtual instant a delivery lands at depend on whether the sending thread beat the jump. So foreign wakes of subscriptions, while `ExternalSource::Subscriptions` is declared, are held by the wake hub as blocking-thread wakes are, and handed over only when a wait blocks on its sources: at the deadline of `advance_until`, an `expect` or an action's wait, or in `wait_for_external`. Before that, the wait advances virtual time as it does without a source, so timers fire, and a delivery always lands at the deadline, however the thread races. Settles and explicit `advance` never hand deliveries over. A declared one-shot is unchanged: `settle` still waits for it with the clock still.
- `WindowRequest` compares iced's `Direction` and `UserAttention`, which have no `PartialEq`, by their `Debug` names, and also records `allow_automatic_tabbing`.
