//! The harness's tokio runtime, its executor, and the instrumentation around every task: poll
//! counts, caught panics, held unnamed tasks, wakes from threads the harness does not own, and
//! the count of blocking work in flight.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::future::Future;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::pin::Pin;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::task::{Context, Poll, Wake, Waker};
use std::thread::ThreadId;
use std::time::Duration;

use iced_futures::futures::Stream;

use crate::effects::{Spawn, TaskState, UntypedTaskId};
use crate::time::VirtualClock;

/// The name of the harness's one blocking thread.
pub(crate) const BLOCKING_THREAD: &str = "icedwright-blocking";

/// Locks a mutex, carrying on past a poisoned one: a panic the harness caught already
/// reported itself.
pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A generation counter the harness thread can block on until another thread bumps it.
#[derive(Debug, Default)]
pub(crate) struct Signal {
    generation: Mutex<u64>,
    changed: Condvar,
}

impl Signal {
    pub(crate) fn notify(&self) {
        *lock(&self.generation) += 1;
        self.changed.notify_all();
    }

    pub(crate) fn generation(&self) -> u64 {
        *lock(&self.generation)
    }

    /// Blocks until the generation passes `seen` or `limit` passes, and returns the
    /// generation. A wait for a condition: the limit only bounds how long before the caller
    /// checks the hang detector again.
    pub(crate) fn wait_past(&self, seen: u64, limit: Duration) -> u64 {
        let guard = lock(&self.generation);
        let (guard, _) = self
            .changed
            .wait_timeout_while(guard, limit, |generation| *generation <= seen)
            .unwrap_or_else(PoisonError::into_inner);
        *guard
    }
}

/// Blocking work in flight: the count rises in `thread_name_fn`, which tokio calls on the
/// spawning thread before `spawn_blocking` returns, and falls in `on_thread_stop`. With one
/// thread and no keep-alive, a thread lives exactly while blocking work is queued or running.
///
/// A new blocking thread starts its work only while the gate is open, and the harness opens
/// it only while it waits for the count to reach zero, which it does before each turn, after
/// the turn's app calls and before its runtime round, and whenever it waits on owned work.
/// Work spawned from `update`, `view` or a task's poll therefore waits for the next of those
/// points, and a job queued behind another runs on the same thread before the wait ends, so
/// no round or app call can see blocking work run or finish, however the OS schedules the
/// threads.
#[derive(Debug, Clone, Default)]
pub(crate) struct Blocking {
    count: Arc<AtomicUsize>,
    signal: Arc<Signal>,
    gate: Arc<Gate>,
}

/// How many holders have the start gate open, and how many threads wait at it.
#[derive(Debug, Default)]
struct Gate {
    state: Mutex<GateState>,
    changed: Condvar,
}

#[derive(Debug, Default)]
struct GateState {
    openers: usize,
    parked: usize,
}

/// Keeps the start gate open until dropped, so an early return never leaves it open.
#[derive(Debug)]
#[must_use = "the gate closes again when this is dropped"]
pub(crate) struct Open {
    gate: Arc<Gate>,
}

impl Drop for Open {
    fn drop(&mut self) {
        let mut state = lock(&self.gate.state);
        state.openers = state.openers.saturating_sub(1);
    }
}

impl Blocking {
    pub(crate) fn new(signal: Arc<Signal>) -> Self {
        Self {
            count: Arc::default(),
            signal,
            gate: Arc::default(),
        }
    }

    /// Blocking work that starts at once, for a runtime with no app, such as the one fixtures
    /// of a test without `app` run on, where nothing drains it.
    pub(crate) fn ungated(signal: Arc<Signal>) -> Self {
        let gate = Gate {
            state: Mutex::new(GateState {
                openers: 1,
                parked: 0,
            }),
            changed: Condvar::new(),
        };
        Self {
            count: Arc::default(),
            signal,
            gate: Arc::new(gate),
        }
    }

    pub(crate) fn in_flight(&self) -> usize {
        self.count.load(Ordering::SeqCst)
    }

    /// Lets blocking threads start until the returned guard is dropped.
    pub(crate) fn open(&self) -> Open {
        lock(&self.gate.state).openers += 1;
        self.gate.changed.notify_all();
        Open {
            gate: self.gate.clone(),
        }
    }

    fn on_start(&self) -> impl Fn() + Send + Sync + 'static {
        let gate = self.gate.clone();
        move || {
            let mut state = lock(&gate.state);
            state.parked += 1;
            gate.changed.notify_all();
            while state.openers == 0 {
                state = gate
                    .changed
                    .wait(state)
                    .unwrap_or_else(PoisonError::into_inner);
            }
            state.parked = state.parked.saturating_sub(1);
        }
    }

    fn on_spawn(&self) -> impl Fn() -> String + Send + Sync + 'static {
        let count = self.count.clone();
        move || {
            count.fetch_add(1, Ordering::SeqCst);
            BLOCKING_THREAD.to_owned()
        }
    }

    fn on_stop(&self) -> impl Fn() + Send + Sync + 'static {
        let count = self.count.clone();
        let signal = self.signal.clone();
        move || {
            count.fetch_sub(1, Ordering::SeqCst);
            signal.notify();
        }
    }
}

/// The harness's runtime: one thread, a paused clock, one blocking thread with no keep-alive.
pub(crate) fn build(blocking: &Blocking) -> std::io::Result<tokio::runtime::Runtime> {
    tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .enable_io()
        .start_paused(true)
        .max_blocking_threads(1)
        .thread_keep_alive(Duration::ZERO)
        .thread_name_fn(blocking.on_spawn())
        .on_thread_start(blocking.on_start())
        .on_thread_stop(blocking.on_stop())
        .build()
}

/// What the harness knows of one unnamed task or subscription.
#[derive(Debug)]
pub(crate) struct TaskRecord {
    /// Shared with every [`TaskInfo`](crate::effects::TaskInfo) taken of it, since a message's
    /// text can be large and infos are taken every turn.
    pub(crate) spawn: Arc<Spawn>,
    pub(crate) spawned_at: icedwright_types::VirtualInstant,
    pub(crate) state: TaskState,
    pub(crate) polls: u64,
    /// Shared like `spawn`; a push copies the list only while an info still holds it.
    pub(crate) produced: Arc<Vec<String>>,
    pub(crate) foreign_wakes: u32,
    pub(crate) held: bool,
    pub(crate) waker: Option<Waker>,
    pub(crate) abort: Option<tokio::task::AbortHandle>,
    pub(crate) replaced: bool,
}

impl TaskRecord {
    pub(crate) fn new(spawn: Spawn, spawned_at: icedwright_types::VirtualInstant) -> Self {
        Self {
            spawn: Arc::new(spawn),
            spawned_at,
            state: TaskState::Pending,
            polls: 0,
            produced: Arc::default(),
            foreign_wakes: 0,
            held: false,
            waker: None,
            abort: None,
            replaced: false,
        }
    }
}

/// Every unnamed task and subscription, shared by the instrumented futures and the harness.
/// Named tasks are kept by the controller, which lives on the harness thread.
#[derive(Debug, Default)]
pub(crate) struct Book {
    next_id: u64,
    pub(crate) tasks: BTreeMap<UntypedTaskId, TaskRecord>,
    /// Polls of instrumented tasks, ever.
    pub(crate) polls: u64,
    /// Instrumented tasks that ran to completion, ever.
    pub(crate) completions: u64,
    pub(crate) panics: Vec<(UntypedTaskId, String)>,
    /// Foreign wakes not yet seen by a wait, by task.
    pub(crate) foreign: Vec<UntypedTaskId>,
}

impl Book {
    pub(crate) fn allocate(&mut self) -> UntypedTaskId {
        self.next_id += 1;
        UntypedTaskId::new(self.next_id)
    }

    pub(crate) fn insert(&mut self, record: TaskRecord) -> UntypedTaskId {
        let id = self.allocate();
        self.tasks.insert(id, record);
        id
    }
}

pub(crate) type SharedBook = Arc<Mutex<Book>>;

thread_local! {
    /// The instrumented task being polled on this thread, so a named probe inside it knows
    /// its parent.
    static CURRENT: Cell<Option<UntypedTaskId>> = const { Cell::new(None) };
}

pub(crate) fn current_task() -> Option<UntypedTaskId> {
    CURRENT.with(Cell::get)
}

/// Which thread woke a task.
#[derive(Debug)]
pub(crate) struct WakeHub {
    harness: ThreadId,
    book: SharedBook,
    signal: Arc<Signal>,
    /// Told whenever an instrumented task is polled, so a sleep can end early.
    activity: Arc<tokio::sync::Notify>,
    /// Wakes from the blocking thread, held until the harness starts its next turn.
    held: Mutex<Vec<Waker>>,
    /// Whether subscriptions are a declared external source, whose foreign wakes are held.
    hold_subscriptions: bool,
    /// Foreign wakes of declared subscriptions, held until a wait blocks on its sources.
    deliveries: Mutex<Vec<(UntypedTaskId, Waker)>>,
}

impl WakeHub {
    pub(crate) fn new(
        harness: ThreadId,
        book: SharedBook,
        signal: Arc<Signal>,
        activity: Arc<tokio::sync::Notify>,
        hold_subscriptions: bool,
    ) -> Self {
        Self {
            harness,
            book,
            signal,
            activity,
            held: Mutex::default(),
            hold_subscriptions,
            deliveries: Mutex::default(),
        }
    }

    /// Wakes a task, unless the wake comes from the blocking thread or delivers a declared
    /// subscription source. A blocking-thread wake waits for [`WakeHub::deliver_held`], so
    /// blocking work finishing mid-round is never seen by that round. A delivery waits for
    /// [`WakeHub::deliver_sources`], so the virtual instant it lands at never depends on how
    /// fast the sending thread is.
    fn wake(&self, inner: &Waker, task: UntypedTaskId) {
        let thread = std::thread::current();
        if thread.id() == self.harness {
            inner.wake_by_ref();
        } else if thread.name() == Some(BLOCKING_THREAD) {
            lock(&self.held).push(inner.clone());
        } else if self.is_held_source(task) {
            let mut deliveries = lock(&self.deliveries);
            if !deliveries.iter().any(|(held, _)| *held == task) {
                deliveries.push((task, inner.clone()));
            }
        } else {
            inner.wake_by_ref();
        }
        self.woke(task);
    }

    fn is_held_source(&self, task: UntypedTaskId) -> bool {
        self.hold_subscriptions
            && lock(&self.book)
                .tasks
                .get(&task)
                .is_some_and(|record| *record.spawn == Spawn::Subscription)
    }

    /// Delivers the wakes held from the blocking thread, in the order they came.
    pub(crate) fn deliver_held(&self) {
        let held = std::mem::take(&mut *lock(&self.held));
        held.into_iter().for_each(Waker::wake);
    }

    /// Delivers what declared subscription sources have sent, in the order it came, and
    /// returns the first task delivered to.
    pub(crate) fn deliver_sources(&self) -> Option<UntypedTaskId> {
        let deliveries = std::mem::take(&mut *lock(&self.deliveries));
        let first = deliveries.first().map(|(task, _)| *task);
        deliveries.into_iter().for_each(|(_, waker)| waker.wake());
        first
    }

    /// A wake from the harness thread is the runtime's own business; one from the blocking
    /// thread is owned work finishing; anything else is foreign and recorded.
    fn woke(&self, task: UntypedTaskId) {
        let thread = std::thread::current();
        if thread.id() == self.harness {
            return;
        }
        if thread.name() != Some(BLOCKING_THREAD) {
            let mut book = lock(&self.book);
            book.foreign.push(task);
            if let Some(record) = book.tasks.get_mut(&task) {
                record.foreign_wakes = record.foreign_wakes.saturating_add(1);
            }
        }
        self.signal.notify();
    }
}

struct ProbeWaker {
    inner: Waker,
    task: UntypedTaskId,
    hub: Arc<WakeHub>,
}

/// The task is scheduled, or its wake held, before the wake is recorded, so a recorded wake
/// always means a later runtime round polls the task.
impl Wake for ProbeWaker {
    fn wake(self: Arc<Self>) {
        self.hub.wake(&self.inner, self.task);
    }

    fn wake_by_ref(self: &Arc<Self>) {
        self.hub.wake(&self.inner, self.task);
    }
}

/// One task's stream, or one subscription's future, with the harness's bookkeeping around
/// every poll. Boxed streams and futures are `Unpin`, so no projection is needed.
pub(crate) struct Instrumented<T> {
    inner: T,
    id: UntypedTaskId,
    book: SharedBook,
    hub: Arc<WakeHub>,
    done: bool,
}

impl<T> Instrumented<T> {
    pub(crate) fn new(inner: T, id: UntypedTaskId, book: SharedBook, hub: Arc<WakeHub>) -> Self {
        Self {
            inner,
            id,
            book,
            hub,
            done: false,
        }
    }

    /// `None` to go on polling, or the answer when the task is held.
    fn before_poll(&mut self, cx: &Context<'_>) -> Option<()> {
        self.hub.activity.notify_waiters();
        let mut book = lock(&self.book);
        book.polls += 1;
        let record = book.tasks.get_mut(&self.id)?;
        record.polls += 1;
        if record.held {
            record.state = TaskState::Held;
            record.waker = Some(cx.waker().clone());
            return Some(());
        }
        None
    }

    fn poll_with<R>(
        &mut self,
        cx: &mut Context<'_>,
        poll: impl FnOnce(&mut T, &mut Context<'_>) -> Poll<R>,
    ) -> Option<Poll<R>> {
        if self.before_poll(cx).is_some() {
            return Some(Poll::Pending);
        }
        let waker = Waker::from(Arc::new(ProbeWaker {
            inner: cx.waker().clone(),
            task: self.id,
            hub: self.hub.clone(),
        }));
        let mut probed = Context::from_waker(&waker);
        let previous = CURRENT.with(|current| current.replace(Some(self.id)));
        let result = catch_unwind(AssertUnwindSafe(|| poll(&mut self.inner, &mut probed)));
        CURRENT.with(|current| current.set(previous));
        match result {
            Ok(poll) => Some(poll),
            Err(payload) => {
                let message = panic_message(payload.as_ref());
                let mut book = lock(&self.book);
                book.panics.push((self.id, message));
                if let Some(record) = book.tasks.get_mut(&self.id) {
                    record.state = TaskState::Failed;
                }
                self.done = true;
                None
            }
        }
    }

    fn finished(&mut self) {
        self.done = true;
        let mut book = lock(&self.book);
        book.completions += 1;
        if let Some(record) = book.tasks.get_mut(&self.id)
            && record.state != TaskState::Aborted
        {
            record.state = TaskState::Finished;
        }
    }
}

fn panic_message(payload: &(dyn std::any::Any + Send)) -> String {
    if let Some(text) = payload.downcast_ref::<&str>() {
        return (*text).to_owned();
    }
    if let Some(text) = payload.downcast_ref::<String>() {
        return text.clone();
    }
    "a panic with a non-string payload".to_owned()
}

impl<S: Stream + Unpin> Stream for Instrumented<S> {
    type Item = S::Item;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<S::Item>> {
        if self.done {
            return Poll::Ready(None);
        }
        let Some(poll) = self.poll_with(cx, |inner, cx| Pin::new(inner).poll_next(cx)) else {
            return Poll::Ready(None);
        };
        if let Poll::Ready(None) = poll {
            self.finished();
        }
        poll
    }
}

impl<F: Future<Output = ()> + Unpin> Future for Instrumented<F> {
    type Output = ();

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
        if self.done {
            return Poll::Ready(());
        }
        let Some(poll) = self.poll_with(cx, |inner, cx| Pin::new(inner).poll(cx)) else {
            return Poll::Ready(());
        };
        if poll.is_ready() {
            self.finished();
        }
        poll
    }
}

/// The executor iced's subscription tracker spawns into. Task streams are spawned by the
/// harness directly; everything that arrives here is a subscription.
#[derive(Debug, Clone)]
pub(crate) struct HarnessExecutor {
    handle: tokio::runtime::Handle,
    book: SharedBook,
    hub: Arc<WakeHub>,
    clock: VirtualClock,
}

impl HarnessExecutor {
    pub(crate) fn new(
        handle: tokio::runtime::Handle,
        book: SharedBook,
        hub: Arc<WakeHub>,
        clock: VirtualClock,
    ) -> Self {
        Self {
            handle,
            book,
            hub,
            clock,
        }
    }

    /// Spawns a task stream that is already instrumented.
    pub(crate) fn spawn_task(
        &self,
        future: impl Future<Output = ()> + Send + 'static,
        id: UntypedTaskId,
    ) {
        let _enter = self.handle.enter();
        let handle = self.handle.spawn(future);
        if let Some(record) = lock(&self.book).tasks.get_mut(&id) {
            record.abort = Some(handle.abort_handle());
        }
    }

    pub(crate) fn hub(&self) -> Arc<WakeHub> {
        self.hub.clone()
    }
}

impl iced_futures::Executor for HarnessExecutor {
    fn new() -> Result<Self, iced_futures::futures::io::Error> {
        Err(std::io::Error::other(
            "the harness executor is built by the harness, never by iced",
        ))
    }

    fn spawn(&self, future: impl Future<Output = ()> + Send + 'static) {
        let _enter = self.handle.enter();
        let at = self.clock.of(tokio::time::Instant::now());
        let id = lock(&self.book).insert(TaskRecord::new(Spawn::Subscription, at));
        let instrumented =
            Instrumented::new(Box::pin(future), id, self.book.clone(), self.hub.clone());
        let handle = self.handle.spawn(instrumented);
        if let Some(record) = lock(&self.book).tasks.get_mut(&id) {
            record.abort = Some(handle.abort_handle());
        }
    }

    fn block_on<T>(&self, future: impl Future<Output = T>) -> T {
        self.handle.block_on(future)
    }

    fn enter<R>(&self, f: impl FnOnce() -> R) -> R {
        let _enter = self.handle.enter();
        f()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced_futures::futures::{StreamExt, stream};

    fn book() -> SharedBook {
        Arc::default()
    }

    fn hub(book: &SharedBook) -> Arc<WakeHub> {
        Arc::new(WakeHub::new(
            std::thread::current().id(),
            book.clone(),
            Arc::default(),
            Arc::default(),
            false,
        ))
    }

    fn record(book: &SharedBook) -> UntypedTaskId {
        lock(book).insert(TaskRecord::new(
            Spawn::Boot,
            icedwright_types::VirtualInstant::__from_offset(
                icedwright_types::VirtualDuration::ZERO,
            ),
        ))
    }

    fn runtime(blocking: &Blocking) -> tokio::runtime::Runtime {
        build(blocking).unwrap()
    }

    #[test]
    fn blocking_work_counts_from_the_moment_spawn_blocking_returns() {
        let blocking = Blocking::new(Arc::default());
        let rt = runtime(&blocking);
        let _open = blocking.open();
        let (release, gate) = std::sync::mpsc::channel::<()>();
        let seen = rt.block_on(async {
            let handle = tokio::task::spawn_blocking(move || {
                let _ = gate.recv();
            });
            let seen = blocking.in_flight();
            release.send(()).unwrap();
            handle.await.unwrap();
            seen
        });
        assert_eq!(seen, 1);
        let signal = blocking.signal.clone();
        let mut generation = signal.generation();
        while blocking.in_flight() != 0 {
            generation = signal.wait_past(generation, Duration::from_secs(15));
        }
        assert_eq!(blocking.in_flight(), 0);
    }

    #[test]
    fn two_queued_jobs_keep_the_count_at_one_until_the_second_finishes() {
        let blocking = Blocking::new(Arc::default());
        let rt = runtime(&blocking);
        let _open = blocking.open();
        let (first_go, first_gate) = std::sync::mpsc::channel::<()>();
        let (second_go, second_gate) = std::sync::mpsc::channel::<()>();
        let order = Arc::new(Mutex::new(Vec::new()));
        let (a, b) = (order.clone(), order.clone());
        let counts = rt.block_on(async {
            let first = tokio::task::spawn_blocking(move || {
                let _ = first_gate.recv();
                lock(&a).push(1);
            });
            let second = tokio::task::spawn_blocking(move || {
                let _ = second_gate.recv();
                lock(&b).push(2);
            });
            let queued = blocking.in_flight();
            first_go.send(()).unwrap();
            first.await.unwrap();
            let between = blocking.in_flight();
            second_go.send(()).unwrap();
            second.await.unwrap();
            (queued, between)
        });
        assert_eq!(counts, (1, 1));
        assert_eq!(*lock(&order), vec![1, 2]);
    }

    #[test]
    fn a_panic_inside_a_poll_is_caught_and_recorded() {
        let book = book();
        let hub = hub(&book);
        let id = record(&book);
        let panicking = stream::once(async { panic!("boom") }).map(|()| 1).boxed();
        let mut instrumented = Instrumented::new(panicking, id, book.clone(), hub);
        let rt = runtime(&Blocking::default());
        let next = rt.block_on(instrumented.next());
        assert_eq!(next, None);
        let book = lock(&book);
        assert_eq!(book.panics, vec![(id, "boom".to_owned())]);
        assert_eq!(book.tasks[&id].state, TaskState::Failed);
    }

    #[test]
    fn a_held_task_is_not_polled() {
        let book = book();
        let id = record(&book);
        lock(&book).tasks.get_mut(&id).unwrap().held = true;
        let polled = Arc::new(AtomicUsize::new(0));
        let counter = polled.clone();
        let inner = stream::poll_fn(move |_| {
            counter.fetch_add(1, Ordering::SeqCst);
            Poll::Ready(Some(1))
        })
        .boxed();
        let mut instrumented = Instrumented::new(inner, id, book.clone(), hub(&book));
        let waker = Waker::noop();
        let mut cx = Context::from_waker(waker);
        assert!(Pin::new(&mut instrumented).poll_next(&mut cx).is_pending());
        assert_eq!(polled.load(Ordering::SeqCst), 0);
        assert_eq!(lock(&book).tasks[&id].state, TaskState::Held);
    }

    #[test]
    fn a_wake_from_a_joined_thread_is_foreign_and_one_from_the_harness_thread_is_not() {
        let book = book();
        let hub = hub(&book);
        let id = record(&book);
        let waker = Waker::from(Arc::new(ProbeWaker {
            inner: Waker::noop().clone(),
            task: id,
            hub: hub.clone(),
        }));
        waker.wake_by_ref();
        assert!(lock(&book).foreign.is_empty());
        let remote = waker.clone();
        std::thread::spawn(move || remote.wake()).join().unwrap();
        assert_eq!(lock(&book).foreign, vec![id]);
        assert_eq!(lock(&book).tasks[&id].foreign_wakes, 1);
    }

    #[test]
    fn a_wake_from_the_blocking_thread_is_owned_work() {
        let book = book();
        let hub = hub(&book);
        let id = record(&book);
        let waker = Waker::from(Arc::new(ProbeWaker {
            inner: Waker::noop().clone(),
            task: id,
            hub,
        }));
        std::thread::Builder::new()
            .name(BLOCKING_THREAD.to_owned())
            .spawn(move || waker.wake())
            .unwrap()
            .join()
            .unwrap();
        assert!(lock(&book).foreign.is_empty());
    }

    /// Blocks until `count` threads wait at the gate, or 15 s pass; returns how many do.
    fn parked(blocking: &Blocking, count: usize) -> usize {
        let gate = &blocking.gate;
        let state = lock(&gate.state);
        let (state, _) = gate
            .changed
            .wait_timeout_while(state, Duration::from_secs(15), |state| state.parked < count)
            .unwrap_or_else(PoisonError::into_inner);
        state.parked
    }

    /// The spawn is made outside any runtime round, as `update` makes one, and the job is
    /// seen waiting at the gate rather than running.
    #[test]
    fn blocking_work_spawned_outside_a_round_waits_until_the_gate_opens() {
        let blocking = Blocking::new(Arc::default());
        let rt = runtime(&blocking);
        let ran = Arc::new(AtomicUsize::new(0));
        let job = ran.clone();
        let handle = {
            let _entered = rt.enter();
            tokio::task::spawn_blocking(move || job.fetch_add(1, Ordering::SeqCst))
        };
        rt.block_on(tokio::task::yield_now());
        assert_eq!(parked(&blocking, 1), 1);
        assert_eq!(ran.load(Ordering::SeqCst), 0);
        let open = blocking.open();
        assert_eq!(rt.block_on(handle).unwrap(), 0);
        drop(open);
        assert_eq!(ran.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn an_ungated_runtime_runs_blocking_work_at_once() {
        let blocking = Blocking::ungated(Arc::default());
        let rt = runtime(&blocking);
        let done = rt
            .block_on(async { tokio::task::spawn_blocking(|| 7).await })
            .unwrap();
        assert_eq!(done, 7);
    }

    #[test]
    fn a_wake_from_the_blocking_thread_waits_for_the_next_turn() {
        struct Count(AtomicUsize);
        impl Wake for Count {
            fn wake(self: Arc<Self>) {
                self.0.fetch_add(1, Ordering::SeqCst);
            }
        }
        let book = book();
        let hub = hub(&book);
        let id = record(&book);
        let count = Arc::new(Count(AtomicUsize::new(0)));
        let waker = Waker::from(Arc::new(ProbeWaker {
            inner: Waker::from(count.clone()),
            task: id,
            hub: hub.clone(),
        }));
        std::thread::Builder::new()
            .name(BLOCKING_THREAD.to_owned())
            .spawn(move || waker.wake())
            .unwrap()
            .join()
            .unwrap();
        assert_eq!(count.0.load(Ordering::SeqCst), 0);
        hub.deliver_held();
        assert_eq!(count.0.load(Ordering::SeqCst), 1);
        hub.deliver_held();
        assert_eq!(count.0.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn a_declared_subscription_delivery_waits_until_the_sources_are_waited_on() {
        struct Count(AtomicUsize);
        impl Wake for Count {
            fn wake(self: Arc<Self>) {
                self.0.fetch_add(1, Ordering::SeqCst);
            }
        }
        let book = book();
        let hub = Arc::new(WakeHub::new(
            std::thread::current().id(),
            book.clone(),
            Arc::default(),
            Arc::default(),
            true,
        ));
        let id = lock(&book).insert(TaskRecord::new(
            Spawn::Subscription,
            icedwright_types::VirtualInstant::__from_offset(
                icedwright_types::VirtualDuration::ZERO,
            ),
        ));
        let count = Arc::new(Count(AtomicUsize::new(0)));
        let waker = Waker::from(Arc::new(ProbeWaker {
            inner: Waker::from(count.clone()),
            task: id,
            hub: hub.clone(),
        }));
        let twice = waker.clone();
        std::thread::spawn(move || {
            waker.wake();
            twice.wake();
        })
        .join()
        .unwrap();
        hub.deliver_held();
        assert_eq!(count.0.load(Ordering::SeqCst), 0);
        assert_eq!(lock(&book).foreign, vec![id, id]);
        assert_eq!(hub.deliver_sources(), Some(id));
        assert_eq!(count.0.load(Ordering::SeqCst), 1);
        assert_eq!(hub.deliver_sources(), None);
    }

    #[test]
    fn the_signal_wakes_a_waiter_from_another_thread() {
        let signal = Arc::new(Signal::default());
        let seen = signal.generation();
        let remote = signal.clone();
        let thread = std::thread::spawn(move || remote.notify());
        let after = signal.wait_past(seen, Duration::from_secs(15));
        thread.join().unwrap();
        assert!(after > seen);
    }
}
