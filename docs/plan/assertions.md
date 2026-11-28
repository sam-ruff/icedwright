# Assertions

`expect` retries its check against the running app until it passes or five seconds of virtual time have gone by, which usually takes a few milliseconds of real time because the harness jumps the paused clock straight to the next timer or frame instead of waiting. When nothing in the app can run and no timer is set, the clock jumps to the deadline in one step, so an assertion that can never pass costs no real time and gives the same verdict it would after a full wait. A failure prints what was expected and what was found, the part of the semantic tree around the closest match, locator suggestions, and the paths of a screenshot and a trace. Absence is asserted, not inferred: `expect(..).to_be_hidden()` waits for something to go, and `.during(..)` checks it stays gone, which a `find(..).is_err()` check with `iced_test` cannot tell apart from "not there yet".

The work is split across crates. `icedwright-check` holds what is pure: each built-in assertion as a value, its evaluation over a tree, custom node matchers, and the retry policy, generic over a `Driver` trait whose error, instant and duration types are associated. The driver crates hold `expect`: `icedwright` over the harness, returning `icedwright::Result`, and `icedwright-remote` over a running app, returning its own `Result` ([remote.md](remote.md)). The same test text compiles against either.

## Public API

### `expect` in `icedwright`

`expect` is a free function that takes a `Handle` by value. Everything that is not a widget is an expectation method on the harness.

```rust
pub fn expect<'h, P: TestProgram, R: RoleKind>(subject: Handle<'h, P, R>) -> Expect<'h, P, R>;

#[must_use = "an expectation does nothing until a matcher is called and its result is used"]
pub struct Expect<'h, P: TestProgram, R: RoleKind> { /* handle, timeout, during, negated, context */ }

impl<'h, P: TestProgram, R: RoleKind> Expect<'h, P, R> {
    pub fn not(self) -> Self;
    pub fn timeout(self, timeout: impl Into<VirtualDuration>) -> Self;
    pub fn during(self, window: impl Into<VirtualDuration>) -> Self;  // must hold for the whole window
    pub fn soft(self) -> Soft<'h, P, R>;               // same matchers, records instead of returning Err
    pub fn message(self, context: impl Into<String>) -> Self; // shown above the failure
    pub fn to_satisfy(self, matcher: impl NodeMatcher) -> icedwright::Result;
}

impl<P: TestProgram> Harness<P> {
    pub fn page(&mut self) -> Handle<'_, P, role::Window>;   // the focused window's root
    pub fn expect_state<T, F>(&mut self, project: F) -> StateExpect<'_, P, T, F>
    where
        T: Debug,
        F: for<'a> Fn(&'a P::State) -> T;
    pub fn expect_messages(&mut self) -> MessagesExpect<'_, P>;
    pub fn expect_clipboard(&mut self) -> ClipboardExpect<'_, P>;
    pub fn expect_tasks(&mut self) -> TasksExpect<'_, P>;
    pub fn expect_windows(&mut self) -> WindowsExpect<'_, P>;
    pub fn mark(&self) -> Mark;
}
```

`P: TestProgram` is harness.md's bound (`iced_program::Program` with a headless renderer and `Message: Clone + Debug + Send + 'static`). `expect(ui.get_by_text("Saved")).to_be_visible()?` reads the same as Playwright, and the same text works against a `RemoteHandle` with `icedwright_remote::expect`, which the recorder relies on. Every matcher returns `icedwright::Result`, so `?` converts into the one `icedwright::Error` ([harness.md](harness.md)), whose `Debug` prints the full report written here. Every matcher is `#[track_caller]` so the trace points at the test line.

`Expect`, `Soft` and every expectation type below carry `#[must_use]` on the type, and the `Result` a matcher returns is `#[must_use]` already, so `expect(x);`, `ui.expect_messages().since(mark);` and `expect(x).to_be_visible();` without `?` are all warnings, and the workspace and the recommended test setup deny warnings.

### Locator matchers

All matchers sit in one generic impl. Those that read a state only some roles have carry a method-level `where` clause naming a capability from semantics.md's capability table, so `to_be_checked` on a button is E0277 on `Checkable` with that trait's `#[diagnostic::on_unimplemented]` message.

```rust
impl<'h, P: TestProgram, R: RoleKind> Expect<'h, P, R> {
    // every role
    pub fn to_be_attached(self) -> icedwright::Result;
    pub fn to_be_visible(self) -> icedwright::Result;
    pub fn to_be_hidden(self) -> icedwright::Result;
    pub fn to_be_enabled(self) -> icedwright::Result;
    pub fn to_be_disabled(self) -> icedwright::Result;
    pub fn to_be_focused(self) -> icedwright::Result;
    pub fn to_be_in_viewport(self) -> icedwright::Result;
    pub fn to_be_in_viewport_ratio(self, ratio: Ratio) -> icedwright::Result;
    pub fn to_have_text(self, text: impl Into<TextMatch>) -> icedwright::Result;
    pub fn to_have_texts<T: Into<TextMatch>>(self, texts: impl IntoIterator<Item = T>) -> icedwright::Result;
    pub fn to_contain_text(self, text: impl Into<TextMatch>) -> icedwright::Result;
    pub fn to_have_count(self, count: usize) -> icedwright::Result;
    pub fn to_have_role(self, role: Role) -> icedwright::Result;
    pub fn to_have_accessible_name(self, name: impl Into<TextMatch>) -> icedwright::Result;
    pub fn to_have_accessible_description(self, text: impl Into<TextMatch>) -> icedwright::Result;

    // gated by semantics.md's capability table
    pub fn to_be_checked(self) -> icedwright::Result where R: Checkable;
    pub fn to_be_checked_with(self, state: Checked) -> icedwright::Result where R: Checkable;
    pub fn to_be_pressed(self) -> icedwright::Result where R: Pressable;
    pub fn to_be_expanded(self) -> icedwright::Result where R: Expandable;
    pub fn to_be_selected(self) -> icedwright::Result where R: SelectableItem;
    pub fn to_have_value(self, value: impl Into<ValueMatch>) -> icedwright::Result where R: HasValue;
    pub fn to_have_level(self, level: u16) -> icedwright::Result where R: Leveled;
    pub fn to_be_editable(self) -> icedwright::Result where R: Editable;
}
```

`to_have_value` is defined once. `ValueMatch` has `From<&str>`, `From<TextMatch>` and `From<f64>`, and `ValueMatch::within(value, tolerance)`, so a text box and a slider use the same matcher, and `HasValue` is the capability every role with a value implements. `Ratio` is `icedwright-types`' value checked at construction to lie in `0..=1` (`Ratio::new(f32) -> Result<Ratio, InvalidRatio>`).

A handle from `get_by_text` or `get_by_test_id` is `AnyRole` and has none of the gated matchers until it is narrowed with `.into_role::<role::CheckBox>()` ([locators.md](locators.md)). A wrong narrowing is `ResolveError::RoleMismatch` when the locator resolves, which the matcher reports on its first attempt.

`TextMatch` is `icedwright-locator`'s. A bare `&str` means the whole text, exactly, after whitespace normalisation, in every matcher; `TextMatch::contains(..)` is a substring and `TextMatch::regex(..)` a regular expression. `to_contain_text` takes any `TextMatch` and tests it as a substring, so `to_contain_text("beds")` and `to_have_text(TextMatch::contains("beds"))` are the same check.

| Matcher | Passes when | Reads |
|---|---|---|
| `to_be_attached` | the locator resolves to exactly one node | `icedwright_locator::resolve` |
| `to_be_visible` | attached, not `hidden`, and `visible_bounds` is non-empty | `States::hidden`, `Node::visible_bounds` |
| `to_be_hidden` | not attached, or attached with no visible part | the same; never fails on strictness, as in Playwright |
| `to_be_enabled`, `to_be_disabled` | `States::disabled` is `Some` and matches | `States::disabled` |
| `to_be_focused` | `focused` is `Some(true)` | `States::focused`, from `Focusable::is_focused` for built-in focusables (`iced_core-0.14.0/src/widget/operation/focusable.rs:9`) |
| `to_be_in_viewport` | some part of the node is inside the window and every ancestor viewport; with a ratio, at least that share of its area | `bounds`, `visible_bounds` |
| `to_have_text`, `to_contain_text` | the node's text content matches | `SemanticTree::text_content` |
| `to_have_texts` | a multi-node locator's nodes have these texts, in order | the same, per node from `Locator::all` |
| `to_have_count` | the locator matches this many nodes | `Locator::count` |
| `to_have_role`, `to_have_accessible_name`, `to_have_accessible_description` | role, name or description matches | the node |
| `to_be_checked`, `to_be_checked_with` | `checked` is `Some` and matches | `States::checked` |
| `to_be_pressed` | `pressed` is `Some(true)` | `States::pressed` |
| `to_be_expanded` | `expanded` is `Some(true)` | `States::expanded` |
| `to_be_selected` | `selected` is `Some(true)` | `States::selected` |
| `to_have_value` | the node's value matches as text or as a number | `Node::value`, which semantics fills from `TextInput::text()` for inferred inputs (`operation/text_input.rs:11`) and from the annotated range otherwise |
| `to_have_level` | the node's level equals it | `Node::set` level |
| `to_be_editable` | `disabled` and `readonly` are both `Some(false)` | `States::readonly`, `disabled` |

A state iced does not report is `None` ([semantics.md](semantics.md)), and `None` is unknown, not false. A plain iced `button` only reports a container (`iced_widget-0.14.2/src/button.rs:257`), so its `disabled` is `None`, and `to_be_enabled` and `to_be_disabled` both fail on it with `CheckError::StateUnknown`. Under `not()` an unknown state still fails, since "not enabled" is no better known than "enabled". The message names the sources that could supply the state: a `semantic(..)` annotation, or an iced-cube component built with its `icedwright` feature. Assertions never move the mouse, so the pointer probe that actions use for unknown states ([actions.md](actions.md)) is not available here.

### Expectations that are not about widgets

```rust
#[must_use]
pub struct MessagesExpect<'h, P: TestProgram> { /* .. */ }

impl<'h, P: TestProgram> MessagesExpect<'h, P> {
    pub fn since(self, mark: Mark) -> Self;
    pub fn not(self) -> Self;
    pub fn timeout(self, timeout: impl Into<VirtualDuration>) -> Self;
    pub fn during(self, window: impl Into<VirtualDuration>) -> Self;
    pub fn soft(self) -> SoftMessages<'h, P>;
    pub fn to_contain(self, message: P::Message) -> icedwright::Result where P::Message: PartialEq;
    pub fn to_match(self, pattern: MessagePattern<P::Message>) -> icedwright::Result;
    pub fn to_match_count(self, pattern: MessagePattern<P::Message>, count: usize) -> icedwright::Result;
    pub fn to_match_in_order(self, patterns: impl IntoIterator<Item = MessagePattern<P::Message>>)
        -> icedwright::Result;
    pub fn to_be_empty(self) -> icedwright::Result;
}

/// Built by `message!(Pattern)` or `message!(Pattern if guard)`.
pub struct MessagePattern<M> { matches: Box<dyn Fn(&M) -> bool>, pattern_text: &'static str }

#[must_use]
pub struct TasksExpect<'h, P: TestProgram> { /* .. */ }

impl<'h, P: TestProgram> TasksExpect<'h, P> {
    pub fn not(self) -> Self;
    pub fn timeout(self, timeout: impl Into<VirtualDuration>) -> Self;
    pub fn to_be_idle(self) -> icedwright::Result;
    pub fn to_have_pending<T: TaskName>(self) -> icedwright::Result;
    pub fn to_have_held<T: TaskName>(self) -> icedwright::Result;
    pub fn to_have_pending_count(self, count: usize) -> icedwright::Result;
}

#[must_use]
pub struct ClipboardExpect<'h, P: TestProgram> { /* .. */ }

impl<'h, P: TestProgram> ClipboardExpect<'h, P> {
    pub fn not(self) -> Self;
    pub fn timeout(self, timeout: impl Into<VirtualDuration>) -> Self;
    pub fn to_have_text(self, text: impl Into<TextMatch>) -> icedwright::Result;
    pub fn to_have_primary_text(self, text: impl Into<TextMatch>) -> icedwright::Result;
    pub fn to_be_empty(self) -> icedwright::Result;
}

#[must_use]
pub struct WindowsExpect<'h, P: TestProgram> { /* .. */ }

impl<'h, P: TestProgram> WindowsExpect<'h, P> {
    pub fn window(self, id: window::Id) -> Self;          // default: the focused window
    pub fn not(self) -> Self;
    pub fn timeout(self, timeout: impl Into<VirtualDuration>) -> Self;
    pub fn to_have_count(self, count: usize) -> icedwright::Result;
    pub fn to_have_title(self, title: impl Into<TextMatch>) -> icedwright::Result;
    pub fn to_have_theme_mode(self, mode: theme::Mode) -> icedwright::Result;
}

#[must_use]
pub struct StateExpect<'h, P: TestProgram, T, F> { /* .. */ }

impl<'h, P: TestProgram, T: Debug, F: for<'a> Fn(&'a P::State) -> T> StateExpect<'h, P, T, F> {
    pub fn not(self) -> Self;
    pub fn timeout(self, timeout: impl Into<VirtualDuration>) -> Self;
    pub fn to_equal(self, expected: T) -> icedwright::Result where T: PartialEq;
    pub fn to_satisfy<G>(self, check: G) -> icedwright::Result where G: for<'a> Fn(&'a T) -> bool;
}
```

All of them retry, and those with `soft()` and `during(..)` work like `Expect`, through the same loop. The harness keeps every message `update` received, with its value, `Debug` text, origin, virtual time and frame ([harness.md](harness.md)), so `to_match_in_order` can check that `Saved` came after `Saving`, and `since(mark)` limits the log to messages after a point the test chose.

Message assertions are typed. `to_contain(Message::Saved)` compares values and only compiles when the message type is `PartialEq`; many are not, because they carry errors, and for those `to_match(message!(Message::Opened(_)))` takes a pattern. `message!` is a `macro_rules!` macro in `icedwright` that expands to `$crate::MessagePattern::new(move |m| matches!(m, $pattern), stringify!($pattern))`, so a misspelt variant or a pattern of the wrong type is a compile error in the test, and the failure prints `Expected a message matching Message::Opened(_)`. A guard works as in `matches!` and may capture locals: `message!(Message::Opened(id) if *id == expected)`, which is why the closure is boxed rather than a `fn` pointer. The message type is inferred from the harness, so a pattern for another app's enum does not compile.

Task expectations take the task's name type, declared in the app with the probe's `task_name!(pub SaveNote: Result<Note, SaveError>)` and started there with `SaveNote::task(future)` ([effects.md](effects.md)); its name string comes from `module_path!()`, so `to_have_held::<notes::api::SaveNote>()` cannot name a task that does not exist.

`expect_state` reads the app's state through a projection, which keeps the received value printable: `ui.expect_state(|app| app.items.len()).to_equal(2)` fails with `Expected: 2, Received: 1`, where a bare boolean closure could only say `false`. It is for state the window does not show; anything a person can see should be asserted through a locator.

### Example

From `examples/notes/tests/saving.rs`, where the app saves a note 500 ms after typing stops through the task `SaveNote`, which the test holds:

```rust
use notes::{Message, api::SaveNote};

#[test]
fn saving_shows_progress_and_then_saved() -> icedwright::Result {
    let mut ui = common::harness()?;
    ui.tasks().hold::<SaveNote>()?;
    ui.get_by_role(role::Link).name("Garden plan").click()?;
    ui.get_by_role(role::TextBox).name("Title").fill("Vegetable plan")?;

    let mark = ui.mark();
    ui.expect_tasks().to_have_held::<SaveNote>()?;
    expect(ui.get_by_role(role::Status)).to_have_text("Saving")?;

    ui.tasks().release::<SaveNote>()?;
    expect(ui.get_by_role(role::Status)).to_have_text("Saved")?;
    ui.expect_messages().since(mark).to_match(message!(Message::Saved(_)))?;
    expect(ui.get_by_text("Saving")).during(Duration::from_secs(2)).to_be_hidden()?;
    Ok(())
}
```

The second `expect` waits through the 500 ms debounce in virtual time; nothing in the test advances the clock by hand.

### Soft assertions

`.soft()` has the same matchers, returns `()`, and records the failure on the harness instead of returning it. The test carries on, and `Harness::finish(self)` returns every recorded failure as one `Error::Expect(ExpectError::Soft(Vec<ExpectError>))`, each with its own screenshot; `#[icedwright::test]` calls `finish` for you ([beyond.md](beyond.md)). A harness dropped with unreported soft failures panics in `Drop`, unless the thread is already panicking, so a test that forgets `finish` cannot lose them. Soft assertions still retry, so each soft failure costs its full timeout in virtual time, which is free in real time when the app is idle.

### Custom matchers

```rust
// icedwright-check
pub trait NodeMatcher {
    fn name(&self) -> Cow<'static, str>;
    fn check(&self, view: &NodeView<'_>) -> Outcome;
}

pub struct Outcome {
    pub pass: bool,
    pub expected: String,
    pub received: String,
    pub detail: Option<String>,
}
```

`NodeView` is what a widget expectation exposes on each attempt: the tree, the resolution and the window. Its lifetime is the method's own, so a matcher works for every borrow the retry loop makes and `to_satisfy(impl NodeMatcher)` needs no lifetime from the caller. A custom matcher gets `not`, `timeout`, `during`, `soft` and the failure output without writing any of it. Teams expose their own as extension traits, and `icedwright-audit`'s `to_pass_audit` is built this way:

```rust
pub trait TableExpect {
    fn to_have_rows(self, rows: usize) -> icedwright::Result;
}

impl<'h, P: TestProgram, R: RoleKind> TableExpect for Expect<'h, P, R> {
    fn to_have_rows(self, rows: usize) -> icedwright::Result {
        self.to_satisfy(RowCount(rows))
    }
}

struct RowCount(usize);

impl NodeMatcher for RowCount {
    fn name(&self) -> Cow<'static, str> {
        "to_have_rows".into()
    }

    fn check(&self, view: &NodeView<'_>) -> Outcome {
        let rows = view.descendants().filter(|n| n.role == Role::Row).count();
        Outcome::compare(self.0, rows)
    }
}
```

`check` must be pure: it may not change the app or depend on how many times it is called, since the retry loop calls it once per attempt.

### Pure evaluation and the retry policy in `icedwright-check`

Every built-in matcher is also a value, and the retry loop is a function over a `Driver`. Both live in `icedwright-check`, which depends on `icedwright-types`, `icedwright-semantics` and `icedwright-locator` only:

```rust
pub enum Assertion { Attached, Visible, Hidden, Enabled, Disabled, Checked(Checked), Value(ValueMatch), /* one per matcher */ }

impl Assertion {
    pub fn evaluate(&self, tree: &SemanticTree, locator: &Locator<AnyRole>) -> Evaluation;
}

pub struct Evaluation {
    pub outcome: Outcome,
    pub matches: usize,                  // for the trace
    pub nearest: Option<String>,         // printed nearest match, for the trace
}

pub trait Driver {
    type Error: From<CheckError>;
    type Instant: Copy + Ord + Debug;
    type Duration: Copy + Ord + Debug;

    fn settle(&mut self) -> Result<(), Self::Error>;
    fn tree(&mut self) -> Result<&SemanticTree, Self::Error>;
    fn now(&self) -> Self::Instant;
    fn deadline(&self, after: Self::Duration) -> Self::Instant;
    fn wait(&mut self, deadline: Self::Instant) -> Result<Waited<Self::Instant>, Self::Error>;
}

pub struct Waited<I> { pub at: I, pub idle_since: Option<I>, pub external: Vec<String> }

pub struct RetryPolicy<D: Driver> { pub timeout: D::Duration, pub during: Option<D::Duration>, pub negated: bool }

pub fn retry<D: Driver>(driver: &mut D, evaluate: &dyn Fn(&SemanticTree) -> Evaluation,
    policy: &RetryPolicy<D>) -> Result<Passed<D::Instant>, D::Error>;

#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum CheckError {
    #[error("{matcher} failed after {attempts} attempts: expected {expected}, received {received}")]
    Failed { matcher: Cow<'static, str>, expected: String, received: String, attempts: u32, failure: Box<Failure> },
    #[error("{state} of {node} is not known: {remedy}")]
    StateUnknown { state: StateName, node: String, remedy: &'static str },
    #[error(transparent)]
    Resolve(#[from] ResolveError),
}
```

Every variant carries an `#[error(..)]`, and no field is called `source`, which thiserror would take for the error source. `Failure` holds the attempt log, `idle_since` and the last `Evaluation` for the full report.

The harness implements `Driver` with `Error = icedwright::Error`, `Instant = VirtualInstant` and `Duration = VirtualDuration`, over `settle` and `advance_until`. `RemoteHandle`'s driver uses `RemoteError` and `std::time` types with condition-based real-time waits ([remote.md](remote.md)). `CheckError` reaches each driver's error through its `From`, which `icedwright::Error` provides as `Check(#[from] CheckError)`; `expect` then adds the screenshot and trace paths into the `ExpectError` it reports. Each attempt's `matches` and `nearest` go to the `StepObserver` ([tooling.md](tooling.md)), so the trace viewer can show how close each attempt came.

## Retry semantics in virtual time

Each assertion runs this loop. The order is what makes a result the same on every machine.

1. `settle()`: poll every runnable task until none is, wait for in-flight blocking work, feed messages through `update`, and rebuild and collect the tree. Timers do not fire during settling ([harness.md](harness.md)).
2. Evaluate on the fresh tree. If the result is what the assertion wants (a pass, or a failure under `not`), return. With `during`, a pass only records the time and the loop carries on until the window has passed, failing on the first attempt that breaks it. A `CheckError::Resolve` that is a refusal rather than "not found yet" (strictness, a role mismatch) is returned at once.
3. Call `Driver::wait(deadline)`, which the harness implements as `advance_until(deadline, ..)`. tokio's paused clock auto-advances to the earliest pending timer when every task is idle (`tokio-1.54.1/src/time/clock.rs:120`), and the harness keeps its own sleeps at the next frame boundary a redraw needs and at the deadline. So the wait returns at the first instant anything can change: an app timer firing, a frame due, or the deadline. Go back to the first step.
4. When `wait` returns at the deadline, run one last settle and evaluation and fail if it does not pass.

Assertions never ask tokio which timers are pending, and they do not need to: tokio does not expose its timer queue, but it fires the earliest timer itself, and the harness only has to tell whether waiting to the deadline woke anything. `Waited::idle_since` is the virtual instant after which no task, timer or frame ran. An app with nothing pending therefore reaches the deadline in one jump, which is the "fail fast" case: no real time spent, and the same verdict as a full wait, because nothing could have changed. The report then says "the app was idle from 0.000 s: no task, timer or redraw could change this" and lists held tasks, which [effects.md](effects.md) counts as idle because only the test can release them. Redraws the harness delivers because of a real-clock instant, such as a caret blink, are drawn on the next frame and do not count as work ([harness.md](harness.md)).

Work from threads the harness does not own is the exception. An app that feeds the UI from its own threads declares each source, with `probe::external(..)` or `HarnessConfig::<P>::external_sources` ([effects.md](effects.md)). While a declared source is live and the app is otherwise idle, `wait` does not jump to the deadline: it blocks until the source delivers, then the loop settles and evaluates again, and virtual time does not move while it waits. Such a waiting `expect` has a fixed real-time ceiling equal to the hang window (120 seconds by default, `HarnessConfig::<P>::hang_after`), counted from when the wait began and reset by nothing: not by deliveries, nor by the messages, tasks and frames they cause. An assertion that passes after some delivery passes as soon as it does; one that never passes fails when the ceiling is reached, with an `ExpectError` that names the declared sources and says the assertion was waiting on them. The ceiling is the owner's generous timeout that holds under any load: a source that delivers what the test waits for does so long before it. Without a declared source, idle means idle and no real time is involved.

An app that redraws every frame, a spinner for example, makes the loop step frame by frame: 300 attempts in a 5 second timeout at 60 frames a second, each of which settles, rebuilds and collects the tree. That is the slow case and the one to measure; the trace records the attempt count for every assertion.

The default timeout is `Harness::default_timeout()`, 5 seconds of virtual time unless `HarnessConfig<P>` says otherwise, as in Playwright. `.timeout(d)` sets one call, and `.timeout(VirtualDuration::ZERO)` evaluates once with no retry. The harness's hang detector fails a step only when nothing has made progress for 120 seconds of real time, and reports it as a hang, not as an assertion failure.

`not()` reverses what counts as success, not the matcher's logic: `not().to_be_visible()` retries until the node is not visible. It passes at once if the node is already hidden, as in Playwright, which is why `during` exists. `to_be_hidden` and `not().to_be_visible()` are the same check, kept both for readability.

## Failure output

```text
expect(get_by_role(Button).name("Restore")).to_be_enabled() failed
after 5.000 s of virtual time, 312 attempts
  at examples/notes/tests/trash.rs:42:5

  Expected: enabled
  Received: disabled (annotation from iced_cube::button)

  Resolved to:
    button "Restore" [disabled]  at 840,112 96x32  layer base

  Around it:
    - dialog "Trash":
      - list:
        - listitem "Old plan":
          - text: Old plan
          - button "Restore" [disabled]   <- here
          - button "Delete for ever"

  Call log:
    +0.000s  resolved, disabled
    +0.000s  task "notes.restore" held
    +5.000s  timeout

  Screenshot: target/icedwright/traces/examples_notes/trash/restoring.expect-3.png
  Trace:      target/icedwright/traces/examples_notes/trash/restoring.iwtrace
              cargo icedwright trace open target/icedwright/traces/examples_notes/trash/restoring.iwtrace
```

Times print as offsets since boot (`+1.250s`), never as absolute instants, so reports are the same on every run and can be snapshot-tested. When the locator matches nothing, "Resolved to" becomes the `Diagnosis` from `icedwright-locator`: how far each step of the locator got and up to five suggestions (for example `get_by_role(Button).name("Restore all")` when the test asked for `"Restore"`, or a node with the right name and the role `MenuItem`). "Around it" is the nearest semantic subtree: the closest common ancestor of the best suggestion and the locator's scope, written by `icedwright_semantics::yaml::write` from that node with a depth limit, cut to 40 lines with elided siblings marked `- ...`. Strictness failures list every match with a locator that picks it out.

Everything icedwright writes goes under `target/icedwright/`, or `ICEDWRIGHT_OUT_DIR` when set. The screenshot sits next to the test's trace in `traces/<crate>/<module path>/`, as `<test name>.expect-N.png`, where N counts the test's assertions; it is `render(window)` of the failing frame with the resolved node outlined, encoded by `icedwright::snapshot::encode_png` ([snapshots.md](snapshots.md)). It costs one tiny-skia render per failure, so it is on by default and turned off with `ICEDWRIGHT_SCREENSHOTS=off`. The render sends no events, so taking it changes nothing the test does next. The trace path and the `cargo icedwright trace open` command come from [tooling.md](tooling.md).

For non-UI expectations the same sections apply where they make sense: a message failure prints the last 20 messages with their times and origins, a task failure prints every task with its name and `TaskState`, and an `expect_state` failure prints the projected value with `{:#?}`.

The other `icedwright::Error` variants print through the same formatter, since [harness.md](harness.md) leaves their wording here: the hang detector names the step and says the process hung; `NeverIdle` lists the tasks that kept running; `ClockLeak` names the leak and the iced file and line behind it; a task panic gives the message and the task's name or spawn origin; an unsupported action quotes its reason. Each also lists the harness `Diagnostic`s collected so far.

## Edge cases and failure modes

| Situation | What the user sees |
|---|---|
| The matcher passes on the first attempt | it returns with no frame advanced, so assertions do not move time on their own |
| The app is idle and the matcher fails | the clock jumps to the deadline and the assertion fails with "idle from" the instant work stopped, held tasks listed |
| A declared external source is live and the condition never holds | the assertion runs virtual time to its deadline, then waits for deliveries with virtual time standing still, then fails when the fixed real-time ceiling is reached, naming the sources |
| The app panics during a retry | the harness's task-panic error with the panic message and the message that caused it |
| A projection passed to `expect_state` panics | the panic propagates, since it is a bug in the test |
| `during` with `VirtualDuration::ZERO` | the same as without it |
| `to_have_text` on a locator matching several nodes | strictness error at once; `to_have_texts` is the multi-node form |
| A state is `None` | `CheckError::StateUnknown`, saying which source could provide it |
| An `into_role` narrowing names the wrong role | `ResolveError::RoleMismatch` on the first attempt |
| Soft failures and then a hard failure | the hard failure is returned with the soft ones listed under it |

## Tests

Unit tests in `icedwright-check`:

- `retry` over a scripted fake `Driver` whose instants are integers: a pass on the first attempt, a pass on the nth wake-up, a deadline reached in one jump when idle, a deadline between two wake-ups, `not`, `during` broken halfway, zero timeout, a refusal returned on the first attempt, and a driver with a live external source whose every delivery produces a message and a finished task, which still fails once its injected real clock passes the ceiling counted from the start of the wait.
- `Assertion::evaluate` for each matcher against trees from `TreeBuilder`: hidden through clipping, zero size, `None` states under `not`, `disabled` known from an annotation, the three text readings, regex, a numeric `ValueMatch` with tolerance, level, count with zero matches, and viewport ratio at the boundaries.

Compile-fail tests in `icedwright/tests/compile_fail/` with their committed `.stderr`, run by the crate's `compile_fail` target ([testing.md](testing.md)):

- `checked_on_button.rs`: `expect(ui.get_by_role(role::Button)).to_be_checked()` fails with E0277 and the `Checkable` message.
- `value_on_checkbox.rs`, `pressed_on_button.rs`, `selected_on_textbox.rs`, `level_on_button.rs`, `editable_on_link.rs`, `expanded_on_text.rs`: the same for `HasValue`, `Pressable`, `SelectableItem`, `Leveled`, `Editable` and `Expandable`.
- `checked_on_any_role.rs`: `to_be_checked` on `get_by_text(..)` without `.into_role::<..>()` fails on `Checkable`.
- `unused_expectation.rs`, under `#![deny(unused_must_use)]`: `expect(handle);`, `expect(handle).to_be_visible();` without `?`, and `ui.expect_messages().since(mark);` are all errors.
- `contain_without_partial_eq.rs`: `to_contain(value)` for a message type without `PartialEq` does not compile, and the `.stderr` shows the bound.
- `message_wrong_variant.rs` and `message_wrong_enum.rs`: `message!(Message::Nonexistent)` and a pattern for another enum do not compile.
- `message_guard_captures.rs`: a guard that captures a local compiles (a pass case).
- `task_wrong_type.rs`: `to_have_held::<NotATaskName>()` does not compile.
- `real_instant_deadline.rs`: passing a `std::time::Instant` to an API that takes a `VirtualInstant` does not compile.

Unit tests in `icedwright`:

- Message expectations against a fixed log with marks, counts and ordering; `message!` with a capturing guard; a `MessagePattern`'s source text in the report.
- Failure formatting: `insta` snapshots of the full report for a mismatch, a not-found locator with its diagnosis, a strictness failure, an idle failure, an external-source failure, a soft-failure bundle and each other `icedwright::Error` variant. Times are offsets, so the snapshots are stable.
- Soft-failure collection: `finish` aggregates, and `Drop` panics only when not already panicking.
- The harness's `Driver::wait`: a pending `tokio::time::sleep` in a task wakes the loop at its instant, an idle app reaches the deadline in one call, and a declared external source blocks without moving virtual time.

End-to-end tests, each against an app from [testing.md](testing.md), with the milestone of the latest feature each uses in brackets (testing.md's table is the single list of these tags):

- `todo` [Core]: `to_have_texts` on the list after adding three items; `to_be_hidden().during(..)` after a delete; the "Saved" toast appears and leaves after 3 s with no clock advanced by the test; a failing-test fixture, run in a child process, checks that the printed report has each section and that the screenshot and trace files exist under `target/icedwright/`.
- `notes` [Tasks, fakes and iced-cube]: the saving example above; the debounce asserted with `ui.expect_tasks().not().to_have_pending::<SaveNote>()` with a 499 ms timeout and then `to_have_pending::<SaveNote>()`; `expect_clipboard` after copying; `expect_state` on the undo stack length.
- `motion` [Core]: the toast appears and leaves after 4 s without the test advancing time itself; `during(..).to_be_hidden()` after it leaves; an assertion against the spinner records its attempt count.
- `widget-zoo` [Core]: `to_have_value` after `fill`; `to_be_focused` after `focus()`; `to_be_checked` after a click; `StateUnknown` on the forms page's plain button and a pass on the annotated one beside it; `to_have_value(42.0)` on the annotated slider; `to_be_pressed` on the toggler annotated as a `ToggleButton`; `to_be_in_viewport` on the scrolling page before and after `scroll_into_view`.
- `cube` [Tasks, fakes and iced-cube]: `to_be_expanded` on a tree row, `to_be_selected` on a tab and `to_have_level(2)` on a nested tree row.
- `windows` [Tasks, fakes and iced-cube]: `ui.expect_windows().to_have_count(2)` after opening Preferences; `to_have_theme_mode(Dark)` on the window whose `theme` returns `None` after `set_system_theme(Dark)`.
- `leaky` [Tasks, fakes and iced-cube]: its thread-fed channel declared as an external source and a condition that never holds fail at the ceiling (shortened through `HarnessConfig::<P>::hang_after` for the test), with the source named, although every delivery applies a message.

## Docs

- Guide "Assertions": retrying, `not`, `during`, timeouts, the non-widget expectations, typed messages, soft assertions, custom matchers and reading a failure, with samples included from the `notes` and `motion` tests.
- Reference "Expect": every matcher and expectation type, with the capability each gated matcher needs.
- Reference "Errors": how each `icedwright::Error` variant prints.

## Interfaces

Assumed from other parts:

- README crate table: `icedwright-check` holds `Assertion`, `Evaluation`, `Outcome`, `NodeMatcher`, `NodeView`, `Driver`, `Waited`, `RetryPolicy`, `retry` and `CheckError`; `icedwright` holds `expect`, `Expect`, the harness expectation methods, `Soft`, `MessagePattern`, `message!` and `ExpectError`.
- `icedwright-types`: `VirtualInstant`, `VirtualDuration` (with `From<std::time::Duration>`), `Ratio`, the role types, `RoleKind`, and the capability traits.
- [semantics.md](semantics.md): the capability table with `Checkable`, `Pressable`, `Expandable`, `SelectableItem`, `HasValue`, `Leveled` and `Editable` (which gates `to_be_editable`, as semantics.md and locators.md have it); `SemanticTree`, `Node`, `States` with `Option` for reported states, `text_content`, `yaml::write`, `TreeBuilder`.
- [harness.md](harness.md): `TestProgram`; `Handle<'h, P, R: RoleKind = AnyRole>`; `icedwright::Error` with `Expect(ExpectError)` and `Check(#[from] CheckError)`; `settle`, `default_timeout`, `render(window) -> Frame`, `state`, `finish`; the message log with values; `advance_until(deadline, condition) -> Waited` with `idle_since` and the external sources still live, jumping to the deadline when nothing wakes and blocking without moving virtual time while a declared source is live, for at most `hang_after` of real time counted from the start of the wait and reset by nothing; real-clock redraws treated as no work; the hang detector and `Diagnostic`, whose printing lives here; `Debug` of virtual instants as offsets since boot.
- [locators.md](locators.md): `Locator<R>`, `TextMatch` with `contains` and `regex`, `resolve`, `ResolveError` with `RoleMismatch`, `Locator::count`, `Locator::all`, `diagnose` and the `Display` form used in reports.
- [effects.md](effects.md): `task_name!` and `TaskName`, `TaskState`, `hold::<T>()` and `release::<T>()`, the fake clipboard, `WindowInfo` theme mode, held tasks counted as idle, and `probe::external` and `HarnessConfig::<P>::external_sources`.
- [snapshots.md](snapshots.md): `icedwright::snapshot::encode_png`.
- [tooling.md](tooling.md): the trace path layout, `cargo icedwright trace open`, and `StepObserver` callbacks for each attempt's `Evaluation`.
- [remote.md](remote.md): `icedwright_remote::expect` mirrors every matcher here over `RemoteHandle`, with its own `Driver`.
- [beyond.md](beyond.md): `#[icedwright::test]` calls `finish`; `to_pass_audit` is an extension through `NodeMatcher`.

Provided to others: everything in the first bullet, `ValueMatch`, and the report printing.

## Open questions

- Should assertions advance at least one frame before the first attempt, so that a message sent just before is drawn? Recommended: no. Settling already rebuilds the interface after every message; advancing time would make "assert before the toast animates" impossible to write.
- Should `to_be_visible` include "not covered"? Playwright's does not. Recommended: keep it geometric and add `to_be_unobscured` later if users ask, since covering needs the pointer probe and assertions do not move the mouse.
- Is 300 attempts for a 5 second wait on a 60 fps app fast enough? Recommended: measure it on `motion` in the first milestone and, if a rebuild costs more than about 1 ms, collect the tree only when `generation()` changed.
- The ceiling for an assertion waiting on an external source is real time. Is that a determinism breach? Recommended: no, as review.md rules. It is a generous fixed bound counted from the start of the wait, and a source that delivers what the test waits for does so far inside it.

## As built

`icedwright-check` departs from the sketch under "Pure evaluation and the retry policy" where the sketch could not work as written:

- `Driver::wait` moves the driver's clock whether or not external sources are live and lists the live ones in `Waited::external`. A second method, `Driver::wait_external(began)`, blocks on them without moving the clock, and has a default that reports none. The retry loop calls it only once the deadline is reached with the assertion still failing, and goes on calling it until the assertion holds, no source is left or the ceiling is reached. An open `during` window never calls it, since the window only needs the clock to pass its end; a window whose `wait` reports the ceiling before its end fails with `Failure::window_stalled`, which the report states, rather than as a break. This replaces blocking inside `wait` while sources were live, which starved the app's tokio timers and kept a `during` window from ever ending (harness.md and effects.md, "As built").
- The ceiling on external sources has to be counted from the start of the wait, which only the retry loop knows. `Driver` therefore has `type RealInstant` and `real_now()`, read once when an assertion begins, and `wait(deadline, began)` gets it back, so the driver bounds a blocked wait and reports `Waited::ceiling_reached`. The report also prints offsets, so `Instant: Sub<Output = Duration>` and `Duration: Into<std::time::Duration>`.
- `Assertion::evaluate` returns `Result<Evaluation, CheckError>`: an `Err` is a refusal (strictness, a wrong narrowing, an invalid pattern) and is returned on the first attempt. `retry(driver, matcher, evaluate, policy)` takes the matcher's name for the error; `retry_with` hands the closure the driver itself, for expectations that read the message log or tasks rather than the tree.
- `Evaluation` also carries `resolved`, `diagnosis` and `blocked`. `Blocked::Unknown` is a state no source reports and `Blocked::NotAttached` a missing node for a matcher that reads one; neither counts as a pass under `not()`. `to_be_attached`, `to_be_visible`, `to_be_hidden`, `to_have_count` and `to_have_texts` take absence as an answer. An unknown state is retried, since a later frame may report it, and becomes `CheckError::StateUnknown` at the deadline.
- `Outcome` has `new`, `compare` and `detail`. `to_contain_text` turns a whole-text match into a substring match with the same case and whitespace flags, and uses a regex as it is.
- `CheckError` also folds in `NotActionable` and `ClickRefused`, and `is_refusal` says which errors are never retried. `Failure` holds the call log (each change of reading, then the timeout), the time waited, `idle_since`, the external sources, `ceiling_reached`, `negated`, `broke_during` and the last evaluation.
- The report is `FailureReport`, a `Display` value the driver fills with what only it knows: the subject (`report::subject(&locator)`), the test line, the `.message(..)` text, which clock it waited on, the last tree, held tasks and the screenshot and trace paths.
- The pure halves of the non-widget expectations are functions in `expectations` returning an `Outcome`, generic over the values: messages through a `Pattern<M>` trait that `MessagePattern` implements, tasks as `TaskView { name, held }`, windows as `WindowView { title, theme_mode }`. `to_be_idle` passes while every task in flight is held.

The harness side, in `icedwright::expect`, departs from this file here:

- `not()` is `std::ops::Not` on every expectation, so `!expect(x)` works too, and the prelude imports the trait for the method form. An inherent `not` trips clippy's `should_implement_trait`, which the workspace denies.
- Soft matchers return `icedwright::Result`: an expectation failure is recorded and gives `Ok`, while a harness error such as a hang is still returned. `Harness::finish` reports the soft failures first. A harness dropped with unreported soft failures prints them and unwinds with `resume_unwind`, since `Drop` cannot return an error.
- `ExpectError` is `Failed { report, check, earlier }` or `Soft(Vec<ExpectError>)`; a hard failure carries the soft failures recorded before it in `earlier`.
- `Harness::page()` is the locator crate's `page()` step bound to the focused window, typed `role::Window`. Scope steps search below the window roots, so `page` is a scope step of its own that resolves to the root of each current match's window (`locators.md`, "As built"). With no window focused the handle searches every window, so it resolves while one window is open and is ambiguous with more. `WindowRef::page()` gives a named window's root.
- Expectations that are not about widgets are traced as `StepKind::Action` steps named like `ui.expect_messages().to_match()`, because `StepKind::Expect` needs a selector.
- The screenshot is written only while the harness keeps a trace, next to the trace file, with the resolved node outlined at the window's scale factor and encoded with `icedwright_trace::Png`. Expectations that are not about widgets have none. `ICEDWRIGHT_SCREENSHOTS=off` turns them off.
- The harness implements `Driver` over every window's tree; a handle scoped to one window retries through a crate-private driver over that window's tree.
- Task expectations count live tasks other than subscriptions: a named task by its name, and an unnamed task only when it is not just carrying a named one.
