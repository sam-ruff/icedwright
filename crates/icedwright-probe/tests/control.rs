//! Named tasks under a fake controller, polled by a small fake executor.

#![cfg(feature = "control")]

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::task::{Context, Poll, Wake, Waker};
use std::time::{Duration, Instant, SystemTime};

use icedwright_probe::control::{
    Controller, Finish, Gate, Payload, ProbeId, ProbeMeta, Replace, install,
};
use icedwright_probe::{NamedTask, TaskName};

#[derive(Debug, Clone, PartialEq)]
pub struct Note(&'static str);

#[derive(Debug, Clone, PartialEq)]
pub enum ApiError {
    Offline,
}

icedwright_probe::task_name! {
    pub SaveNote: Result<Note, ApiError>;
    pub OpenNote: Result<Note, ApiError>;
    pub PickFile: Option<&'static str>;
}

/// What the fake controller does with each started task.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Rule {
    Run,
    Hold,
}

/// A controller that holds or runs tasks by rule, and lets the test release, resolve, fail or
/// replace a held one, the way the harness's task table does.
#[derive(Default)]
struct Fake {
    rule: RefCell<Option<Rule>>,
    started: RefCell<Vec<ProbeMeta>>,
    held: RefCell<BTreeMap<ProbeId, Option<Waker>>>,
    answers: RefCell<BTreeMap<ProbeId, Payload>>,
    replacements: RefCell<BTreeMap<ProbeId, Replace>>,
    finished: RefCell<Vec<(ProbeId, Finish)>>,
    rejected: RefCell<Vec<&'static str>>,
    timers: RefCell<Vec<&'static str>>,
}

impl Fake {
    fn release(&self, id: ProbeId) {
        if let Some(Some(waker)) = self.held.borrow_mut().remove(&id) {
            waker.wake();
        }
    }

    fn resolve(&self, id: ProbeId, payload: Payload) {
        self.answers.borrow_mut().insert(id, payload);
        self.release(id);
    }

    fn replace(&self, id: ProbeId, replace: Replace) {
        self.replacements.borrow_mut().insert(id, replace);
        self.release(id);
    }
}

impl Controller for Fake {
    fn start(&self, meta: ProbeMeta) -> ProbeId {
        let mut started = self.started.borrow_mut();
        let id = ProbeId(started.len() as u64);
        started.push(meta);
        if *self.rule.borrow() == Some(Rule::Hold) {
            self.held.borrow_mut().insert(id, None);
        }
        id
    }

    fn gate(&self, id: ProbeId, cx: &mut Context<'_>) -> Gate {
        if let Some(payload) = self.answers.borrow_mut().remove(&id) {
            return Gate::Resolve(payload);
        }
        let mut held = self.held.borrow_mut();
        let Some(waker) = held.get_mut(&id) else {
            return Gate::Run;
        };
        *waker = Some(cx.waker().clone());
        Gate::Hold
    }

    fn complete(&self, id: ProbeId) -> Option<Replace> {
        self.replacements.borrow_mut().remove(&id)
    }

    fn finish(&self, id: ProbeId, how: Finish) {
        self.finished.borrow_mut().push((id, how));
    }

    fn rejected(&self, _id: ProbeId, payload: Payload) {
        self.rejected.borrow_mut().push(payload.name());
    }

    fn real_timer(&self, component: &'static str) {
        self.timers.borrow_mut().push(component);
    }
}

#[derive(Default)]
struct Wakes(AtomicUsize);

impl Wake for Wakes {
    fn wake(self: Arc<Self>) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
}

/// A one-task executor: polls when woken, counting wakes.
struct Exec<F: Future> {
    future: Pin<Box<F>>,
    wakes: Arc<Wakes>,
    output: Option<F::Output>,
}

impl<F: Future> Exec<F> {
    fn new(future: F) -> Self {
        Self {
            future: Box::pin(future),
            wakes: Arc::default(),
            output: None,
        }
    }

    fn poll(&mut self) -> bool {
        let waker = Waker::from(self.wakes.clone());
        match self.future.as_mut().poll(&mut Context::from_waker(&waker)) {
            Poll::Ready(output) => {
                self.output = Some(output);
                true
            }
            Poll::Pending => false,
        }
    }

    fn woken(&self) -> usize {
        self.wakes.0.load(Ordering::SeqCst)
    }
}

fn fake(rule: Rule) -> Rc<Fake> {
    let fake = Rc::new(Fake::default());
    *fake.rule.borrow_mut() = Some(rule);
    fake
}

/// A future that records whether it was ever polled.
fn tracked<T>(flag: &Arc<AtomicBool>, output: T) -> impl Future<Output = T> + Send + 'static
where
    T: Send + 'static,
{
    let flag = flag.clone();
    async move {
        flag.store(true, Ordering::SeqCst);
        output
    }
}

#[test]
fn a_run_gate_polls_the_real_future_and_reports_its_start() {
    let controller = fake(Rule::Run);
    let _installed = install(controller.clone());
    let polled = Arc::new(AtomicBool::new(false));
    let line = line!() + 1;
    let named = SaveNote::task(tracked(&polled, Ok(Note("real"))))
        .detail(|| "n1".to_owned())
        .external();
    let mut exec = Exec::new(named);
    assert!(exec.poll());
    assert_eq!(exec.output, Some(Ok(Note("real"))));
    assert!(polled.load(Ordering::SeqCst));

    let started = controller.started.borrow();
    assert_eq!(started.len(), 1);
    let meta = &started[0];
    assert_eq!(meta.name, "control::SaveNote");
    assert!(meta.is::<SaveNote>());
    assert!(!meta.is::<OpenNote>());
    assert!(meta.external);
    assert_eq!(meta.detail.as_deref(), Some("n1"));
    assert_eq!(meta.location.file(), file!());
    assert_eq!(meta.location.line(), line);
    assert!(meta.output.contains("Result"));
    assert_eq!(
        *controller.finished.borrow(),
        [(ProbeId(0), Finish::Completed)]
    );
}

#[test]
fn a_held_task_stays_pending_until_released() {
    let controller = fake(Rule::Hold);
    let _installed = install(controller.clone());
    let polled = Arc::new(AtomicBool::new(false));
    let mut exec = Exec::new(SaveNote::task(tracked(&polled, Ok(Note("real")))));

    assert!(!exec.poll());
    assert!(!exec.poll());
    assert!(
        !polled.load(Ordering::SeqCst),
        "held tasks are never polled"
    );
    assert_eq!(exec.woken(), 0);

    controller.release(ProbeId(0));
    assert_eq!(exec.woken(), 1, "release wakes the stored waker");
    assert!(exec.poll());
    assert_eq!(exec.output, Some(Ok(Note("real"))));
    assert_eq!(
        *controller.finished.borrow(),
        [(ProbeId(0), Finish::Completed)]
    );
}

#[test]
fn resolving_answers_without_polling_the_real_future() {
    let controller = fake(Rule::Hold);
    let _installed = install(controller.clone());
    let polled = Arc::new(AtomicBool::new(false));
    let mut exec = Exec::new(SaveNote::task(tracked(&polled, Ok(Note("real")))));
    assert!(!exec.poll());

    controller.resolve(ProbeId(0), Payload::new::<SaveNote>(Ok(Note("fake"))));
    assert!(exec.poll());
    assert_eq!(exec.output, Some(Ok(Note("fake"))));
    assert!(!polled.load(Ordering::SeqCst));
    assert_eq!(
        *controller.finished.borrow(),
        [(ProbeId(0), Finish::Resolved)]
    );
}

#[test]
fn failing_answers_with_the_error_type() {
    let controller = fake(Rule::Hold);
    let _installed = install(controller.clone());
    let mut exec = Exec::new(SaveNote::task(async { Ok(Note("real")) }));
    assert!(!exec.poll());
    controller.resolve(ProbeId(0), Payload::fail::<SaveNote>(ApiError::Offline));
    assert!(exec.poll());
    assert_eq!(exec.output, Some(Err(ApiError::Offline)));
}

#[test]
fn replacing_runs_the_real_future_and_maps_its_output() {
    let controller = fake(Rule::Hold);
    let _installed = install(controller.clone());
    let polled = Arc::new(AtomicBool::new(false));
    let mut exec = Exec::new(SaveNote::task(tracked(&polled, Ok(Note("real")))));
    assert!(!exec.poll());

    controller.replace(
        ProbeId(0),
        Replace::new::<SaveNote>(|output| output.map(|_| Note("replaced"))),
    );
    assert!(exec.poll());
    assert!(polled.load(Ordering::SeqCst));
    assert_eq!(exec.output, Some(Ok(Note("replaced"))));
    assert_eq!(
        *controller.finished.borrow(),
        [(ProbeId(0), Finish::Completed)]
    );
}

#[test]
fn a_payload_for_another_name_is_handed_back_and_the_task_runs() {
    let controller = fake(Rule::Hold);
    let _installed = install(controller.clone());
    let mut exec = Exec::new(SaveNote::task(async { Ok(Note("real")) }));
    assert!(!exec.poll());
    // OpenNote has the same output type, so only the name tells them apart.
    controller.resolve(ProbeId(0), Payload::new::<OpenNote>(Ok(Note("wrong"))));
    assert!(exec.poll());
    assert_eq!(exec.output, Some(Ok(Note("real"))));
    assert_eq!(*controller.rejected.borrow(), ["control::OpenNote"]);
}

#[test]
fn a_replacement_for_another_name_leaves_the_output_alone() {
    let replace = Replace::new::<OpenNote>(|_| Ok(Note("wrong")));
    assert_eq!(replace.name(), "control::OpenNote");
    assert_eq!(
        replace.apply::<SaveNote>(Ok(Note("real"))),
        Ok(Note("real"))
    );
}

#[test]
fn payloads_open_only_for_their_name() {
    let payload = Payload::new::<PickFile>(Some("notes.md"));
    assert!(payload.is::<PickFile>());
    assert_eq!(payload.name(), "control::PickFile");
    let payload = match payload.take::<SaveNote>() {
        Ok(_) => panic!("opened for the wrong name"),
        Err(payload) => payload,
    };
    assert_eq!(payload.take::<PickFile>().ok(), Some(Some("notes.md")));
}

#[test]
fn a_task_dropped_before_it_finishes_reports_dropped() {
    let controller = fake(Rule::Hold);
    let _installed = install(controller.clone());
    let mut exec = Exec::new(SaveNote::task(async { Ok(Note("real")) }));
    assert!(!exec.poll());
    drop(exec);
    assert_eq!(
        *controller.finished.borrow(),
        [(ProbeId(0), Finish::Dropped)]
    );
}

#[test]
fn a_task_never_polled_reports_nothing() {
    let controller = fake(Rule::Hold);
    let _installed = install(controller.clone());
    drop(SaveNote::task(async { Ok(Note("real")) }));
    assert!(controller.started.borrow().is_empty());
    assert!(controller.finished.borrow().is_empty());
}

#[test]
fn without_a_controller_a_task_runs_plainly_and_stays_uncontrolled() {
    let mut exec = Exec::new(SaveNote::task(async { Ok(Note("real")) }));
    assert!(exec.poll());
    assert_eq!(exec.output, Some(Ok(Note("real"))));

    // Started without a controller, it never reports to one installed later.
    let mut late = Exec::new(PickFile::task(std::future::pending()));
    assert!(!late.poll());
    let controller = fake(Rule::Hold);
    let _installed = install(controller.clone());
    assert!(!late.poll());
    assert!(controller.started.borrow().is_empty());
}

#[test]
fn installing_nests_and_restores_the_previous_controller() {
    let outer = fake(Rule::Run);
    let inner = fake(Rule::Run);
    let first = install(outer.clone());
    {
        let _second = install(inner.clone());
        assert!(Exec::new(PickFile::task(async { None })).poll());
    }
    assert!(Exec::new(PickFile::task(async { None })).poll());
    drop(first);
    assert!(Exec::new(PickFile::task(async { None })).poll());
    assert_eq!(inner.started.borrow().len(), 1);
    assert_eq!(outer.started.borrow().len(), 1);
}

#[test]
fn real_timers_are_declared_to_the_controller() {
    let controller = fake(Rule::Run);
    let _installed = install(controller.clone());
    icedwright_probe::time::real_timer("iced_cube::ticker");
    assert_eq!(*controller.timers.borrow(), ["iced_cube::ticker"]);
}

#[test]
fn the_probe_clock_answers_from_installed_hooks() {
    fn fixed() -> Instant {
        static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
        *START.get_or_init(|| icedwright_probe::time::now() + Duration::from_secs(86_400))
    }
    fn wall() -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(1_767_225_600)
    }
    let expected = fixed();
    icedwright_probe::time::install(fixed, wall);
    assert_eq!(icedwright_probe::time::now(), expected);
    assert_eq!(icedwright_probe::time::system_now(), wall());
}

#[test]
fn names_type_check_the_same_with_control() {
    let _: <SaveNote as TaskName>::Output = Err(ApiError::Offline);
}
