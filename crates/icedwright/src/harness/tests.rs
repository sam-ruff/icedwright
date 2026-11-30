//! Harness decisions tested against small programs: when the clock moves, timer order, the
//! redraw kinds, the tooltip rule, the turn bound, panics, external sources, rules, fakes
//! reached through tasks, and the error type.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::{Tree, Widget};
use iced::advanced::{Clipboard, Shell, renderer};
use iced::widget::{Space, column, container, scrollable, text};
use iced::{Element, Event, Length, Rectangle, Size, Subscription, Task, Theme, mouse, window};
use icedwright_probe::{NamedTask as _, SemanticExt, TaskName};

use super::*;
use crate::config::RealClock;
use crate::error::{Error, HangCause};
use crate::fake::Calls;

#[derive(Debug, Clone)]
enum Message {
    Log(String),
    Start,
    Move(f32),
    Got(u32),
    Clip(Option<String>),
    Theme(theme::Mode),
    Look(Look),
}

type Starter = Box<dyn Fn() -> Task<Message>>;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
enum Look {
    #[default]
    Plain,
    RealRedraw,
    TimerRedraw,
    QuickTimerRedraw,
    /// A timer redraw at an offset chosen by the test, as a caret's phase is chosen by the
    /// real clock.
    TimerAfter(Duration),
    /// A long autoscrolling list beside an [`InputTimer`].
    AutoScroll(Duration),
    Tooltip,
}

#[derive(Default)]
struct App {
    log: Vec<String>,
    look: Look,
    offset: f32,
    got: Vec<u32>,
    clip: Option<Option<String>>,
    mode: Option<theme::Mode>,
    start: Option<Starter>,
    redraws: Arc<AtomicUsize>,
    seen: Arc<Mutex<Option<Instant>>>,
    feed: Option<u64>,
}

impl App {
    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Log(line) => self.log.push(line),
            Message::Start => {
                if let Some(start) = &self.start {
                    return start();
                }
            }
            Message::Move(offset) => self.offset = offset,
            Message::Got(value) => self.got.push(value),
            Message::Clip(value) => self.clip = Some(value),
            Message::Theme(mode) => self.mode = Some(mode),
            Message::Look(look) => self.look = look,
        }
        Task::none()
    }

    fn view(&self) -> Element<'_, Message> {
        match self.look {
            Look::Plain => text(self.log.join(",")).into(),
            Look::RealRedraw => Requester {
                real: true,
                after: Duration::ZERO,
                redraws: self.redraws.clone(),
            }
            .into(),
            Look::TimerRedraw => Requester {
                real: false,
                after: Duration::from_millis(500),
                redraws: self.redraws.clone(),
            }
            .into(),
            Look::QuickTimerRedraw => Requester {
                real: false,
                after: Duration::from_millis(5),
                redraws: self.redraws.clone(),
            }
            .into(),
            Look::TimerAfter(after) => Requester {
                real: false,
                after,
                redraws: self.redraws.clone(),
            }
            .into(),
            Look::AutoScroll(after) => column![
                Element::from(InputTimer {
                    after,
                    seen: self.seen.clone(),
                }),
                scrollable(Space::new().width(Length::Fill).height(100_000.0))
                    .width(Length::Fill)
                    .height(300)
                    .auto_scroll(true)
                    .on_scroll(|viewport| {
                        Message::Log(viewport.absolute_offset().y.to_bits().to_string())
                    }),
            ]
            .into(),
            Look::Tooltip => column![
                Space::new().height(self.offset),
                container(text("Save"))
                    .width(100)
                    .height(30)
                    .semantic()
                    .tooltip("Saves the note"),
            ]
            .into(),
        }
    }

    fn subscription(&self) -> Subscription<Message> {
        match self.feed {
            Some(key) => Subscription::run_with(key, feed),
            None => Subscription::none(),
        }
    }
}

type Feed = iced::futures::channel::mpsc::UnboundedReceiver<u32>;

static FEEDS: Mutex<BTreeMap<u64, Feed>> = Mutex::new(BTreeMap::new());

fn feed(key: &u64) -> impl iced::futures::Stream<Item = Message> + use<> {
    use iced::futures::StreamExt;
    let receiver = FEEDS.lock().unwrap().remove(key);
    iced::futures::stream::iter(receiver)
        .flatten()
        .map(Message::Got)
}

/// A widget that asks for a redraw on every redraw, on the real clock or `after` later on the
/// virtual one, and counts the redraws it is given.
struct Requester {
    real: bool,
    after: Duration,
    redraws: Arc<AtomicUsize>,
}

impl<M, T, R: iced::advanced::Renderer> Widget<M, T, R> for Requester {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fixed(10.0), Length::Fixed(10.0))
    }

    fn layout(&mut self, _: &mut Tree, _: &R, _: &layout::Limits) -> layout::Node {
        layout::Node::new(Size::new(10.0, 10.0))
    }

    fn draw(
        &self,
        _: &Tree,
        _: &mut R,
        _: &T,
        _: &renderer::Style,
        _: Layout<'_>,
        _: mouse::Cursor,
        _: &Rectangle,
    ) {
    }

    fn update(
        &mut self,
        _: &mut Tree,
        event: &Event,
        _: Layout<'_>,
        _: mouse::Cursor,
        _: &R,
        _: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        _: &Rectangle,
    ) {
        let Event::Window(window::Event::RedrawRequested(at)) = event else {
            return;
        };
        self.redraws.fetch_add(1, Ordering::SeqCst);
        let next = if self.real {
            at.checked_sub(Duration::from_secs(86_400))
        } else {
            Some(*at + self.after)
        };
        if let Some(next) = next {
            shell.request_redraw_at(next);
        }
    }
}

/// A widget that asks for a redraw `after` the last redraw it saw whenever the pointer moves,
/// as iced-cube's tappable asks on every event.
struct InputTimer {
    after: Duration,
    seen: Arc<Mutex<Option<Instant>>>,
}

impl<M, T, R: iced::advanced::Renderer> Widget<M, T, R> for InputTimer {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fixed(10.0), Length::Fixed(10.0))
    }

    fn layout(&mut self, _: &mut Tree, _: &R, _: &layout::Limits) -> layout::Node {
        layout::Node::new(Size::new(10.0, 10.0))
    }

    fn draw(
        &self,
        _: &Tree,
        _: &mut R,
        _: &T,
        _: &renderer::Style,
        _: Layout<'_>,
        _: mouse::Cursor,
        _: &Rectangle,
    ) {
    }

    fn update(
        &mut self,
        _: &mut Tree,
        event: &Event,
        _: Layout<'_>,
        _: mouse::Cursor,
        _: &R,
        _: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        _: &Rectangle,
    ) {
        match event {
            Event::Window(window::Event::RedrawRequested(at)) => {
                *self.seen.lock().unwrap() = Some(*at);
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                if let Some(seen) = *self.seen.lock().unwrap() {
                    shell.request_redraw_at(seen + self.after);
                }
            }
            _ => {}
        }
    }
}

impl<'a, M: 'a, T: 'a, R: iced::advanced::Renderer + 'a> From<InputTimer> for Element<'a, M, T, R> {
    fn from(timer: InputTimer) -> Self {
        Element::new(timer)
    }
}

impl<'a, M: 'a, T: 'a, R: iced::advanced::Renderer + 'a> From<Requester> for Element<'a, M, T, R> {
    fn from(requester: Requester) -> Self {
        Element::new(requester)
    }
}

fn program(
    boot: impl Fn() -> App + 'static,
    tasks: impl Fn() -> Task<Message> + 'static,
) -> impl TestProgram<State = App, Message = Message> {
    iced::application(move || (boot(), tasks()), App::update, App::view)
        .subscription(App::subscription)
        .theme(Theme::Light)
}

fn plain(
    tasks: impl Fn() -> Task<Message> + 'static,
) -> Result<Harness<impl TestProgram<State = App, Message = Message>>> {
    Harness::new(program(App::default, tasks))
}

#[expect(
    clippy::disallowed_methods,
    reason = "app timers in these tests run on the paused clock"
)]
fn after(ms: u64, message: Message) -> Task<Message> {
    Task::perform(tokio::time::sleep(Duration::from_millis(ms)), move |()| {
        message.clone()
    })
}

fn log(h: &Harness<impl TestProgram<State = App, Message = Message>>) -> Vec<String> {
    h.state().log.clone()
}

fn at(ms: u64) -> VirtualInstant {
    VirtualInstant::__from_offset(VirtualDuration::from_millis(ms))
}

#[test]
fn blocking_work_is_done_before_the_turn_after_it_started() -> Result {
    let mut orders = Vec::new();
    for _ in 0..20 {
        let order = Arc::new(Mutex::new(Vec::new()));
        let (blocking, yielding) = (order.clone(), order.clone());
        let _h = plain(move || {
            let blocking = blocking.clone();
            let yielding = yielding.clone();
            let read = async move {
                let job = move || blocking.lock().unwrap().push("blocking".to_owned());
                let _ = tokio::task::spawn_blocking(job).await;
            };
            let steps = async move {
                for step in 0..3 {
                    yielding.lock().unwrap().push(format!("step {step}"));
                    tokio::task::yield_now().await;
                }
            };
            Task::batch([
                Task::perform(read, |()| Message::Log("read".to_owned())),
                Task::perform(steps, |()| Message::Log("stepped".to_owned())),
            ])
        })?;
        orders.push(order.lock().unwrap().clone());
    }
    assert!(
        orders.windows(2).all(|pair| pair[0] == pair[1]),
        "{orders:?}"
    );
    assert_eq!(orders[0], ["step 0", "blocking", "step 1", "step 2"]);
    Ok(())
}

/// `update` calls `spawn_blocking` itself, then a second `update` runs in the same turn. The
/// job waits for every app call of the turn, so the second update never sees it run.
#[test]
fn blocking_work_started_by_update_waits_for_the_turns_app_calls() -> Result {
    let order = Arc::new(Mutex::new(Vec::new()));
    let starts = Arc::new(AtomicUsize::new(0));
    let (shared, counter) = (order.clone(), starts.clone());
    let boot = move || {
        let (shared, counter) = (shared.clone(), counter.clone());
        App {
            start: Some(Box::new(move || {
                let call = counter.fetch_add(1, Ordering::SeqCst);
                shared.lock().unwrap().push(format!("update {call}"));
                if call == 0 {
                    let job = shared.clone();
                    drop(tokio::task::spawn_blocking(move || {
                        job.lock().unwrap().push("job".to_owned());
                    }));
                }
                Task::none()
            })),
            ..App::default()
        }
    };
    let mut h = Harness::new(program(boot, || {
        Task::batch([Task::done(Message::Start), Task::done(Message::Start)])
    }))?;
    h.settle()?;
    assert_eq!(*order.lock().unwrap(), ["update 0", "update 1", "job"]);
    assert_eq!(h.blocking.in_flight(), 0);
    Ok(())
}

#[test]
fn the_longest_waits_end_at_the_horizon_instead_of_overflowing() -> Result {
    let mut h = plain(|| after(10, Message::Log("timer".to_owned())))?;
    let _ = h.to_iced(VirtualInstant::__from_offset(VirtualDuration::MAX));
    let waited = h.advance_until(VirtualInstant::__from_offset(VirtualDuration::MAX), |_| {
        false
    })?;
    assert_eq!(log(&h), vec!["timer"]);
    assert!(waited.at > at(10));
    h.advance(VirtualDuration::MAX)?;
    let _ = h.wait(VirtualInstant::__from_offset(VirtualDuration::MAX))?;
    Ok(())
}

#[test]
fn a_preset_boots_by_name_and_an_unknown_name_is_an_error() -> Result {
    let presets = || {
        let seeded = || {
            let app = App {
                log: vec!["seeded".to_owned()],
                ..App::default()
            };
            (app, Task::none())
        };
        iced::application(App::default, App::update, App::view)
            .theme(Theme::Light)
            .presets([iced::Preset::new("seeded", seeded)])
    };
    let h = Harness::builder(presets()).preset("seeded").build()?;
    assert_eq!(log(&h), vec!["seeded"]);
    let error = Harness::builder(presets()).preset("seedd").build().err();
    assert!(
        matches!(
            &error,
            Some(Error::Harness(HarnessError::UnknownPreset { name: "seedd", available }))
                if available == &["seeded"]
        ),
        "{error:?}"
    );
    Ok(())
}

#[test]
fn inside_another_runtime_the_harness_refuses() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    let error = runtime.block_on(async { plain(Task::none).err() });
    assert!(
        matches!(error, Some(Error::Harness(HarnessError::InsideRuntime))),
        "{error:?}"
    );
}

#[test]
fn the_clock_moves_only_when_every_task_is_idle() -> Result {
    let busy = || {
        Task::perform(
            async {
                for _ in 0..50 {
                    tokio::task::yield_now().await;
                }
            },
            |()| Message::Log("busy done".to_owned()),
        )
    };
    let mut h = plain(move || Task::batch([busy(), after(10, Message::Log("timer".to_owned()))]))?;
    assert_eq!(log(&h), vec!["busy done"]);
    assert_eq!(h.now(), at(0));
    h.advance(VirtualDuration::from_secs(1))?;
    assert_eq!(log(&h), vec!["busy done", "timer"]);
    assert_eq!(h.messages()[1].at, at(10));
    Ok(())
}

#[test]
fn timers_at_one_instant_fire_in_registration_order() -> Result {
    let timers = || Task::batch((0..6).map(|i| after(100, Message::Log(format!("t{i}")))));
    for _ in 0..5 {
        let mut h = plain(timers)?;
        h.advance(VirtualDuration::from_millis(100))?;
        assert_eq!(log(&h), vec!["t0", "t1", "t2", "t3", "t4", "t5"]);
        assert!(h.messages().iter().all(|m| m.at == at(100)));
    }
    Ok(())
}

#[test]
fn a_real_clock_redraw_is_never_pending_and_waits_for_a_frame() -> Result {
    let redraws = Arc::new(AtomicUsize::new(0));
    let counter = redraws.clone();
    let boot = move || App {
        look: Look::RealRedraw,
        redraws: counter.clone(),
        ..App::default()
    };
    let mut h = Harness::new(program(boot, Task::none))?;
    let window = h.focused().unwrap();
    assert!(h.real_clock_deadline(window)?.redraws > 0);
    assert_eq!(h.next_wake_up(), None);
    let before = redraws.load(Ordering::SeqCst);
    h.settle()?;
    assert_eq!(redraws.load(Ordering::SeqCst), before);
    h.next_frame()?;
    assert!(redraws.load(Ordering::SeqCst) > before);
    Ok(())
}

#[test]
fn a_widget_timer_redraw_is_delivered_at_its_instant_without_moving_the_generation() -> Result {
    let redraws = Arc::new(AtomicUsize::new(0));
    let counter = redraws.clone();
    let boot = move || App {
        look: Look::TimerRedraw,
        redraws: counter.clone(),
        ..App::default()
    };
    let mut h = Harness::new(program(boot, Task::none))?;
    let wake = h.next_wake_up().expect("the widget asked for a redraw");
    assert_eq!(wake.at, at(500));
    assert!(matches!(wake.kind, crate::time::WakeKind::WidgetTimer(_)));
    let (count, generation) = (redraws.load(Ordering::SeqCst), h.generation());
    h.advance(VirtualDuration::from_millis(1200))?;
    assert_eq!(redraws.load(Ordering::SeqCst), count + 2);
    assert_eq!(h.generation(), generation);
    assert!(h.messages().is_empty());
    Ok(())
}

#[test]
fn a_wait_does_not_end_at_a_widget_timer_that_changed_nothing() -> Result {
    let redraws = Arc::new(AtomicUsize::new(0));
    let counter = redraws.clone();
    let boot = move || App {
        look: Look::TimerRedraw,
        redraws: counter.clone(),
        ..App::default()
    };
    let mut h = Harness::new(program(boot, Task::none))?;
    let count = redraws.load(Ordering::SeqCst);
    let deadline = at(1200);
    let waited = h.wait(deadline)?;
    assert_eq!(
        waited.at, deadline,
        "the caret-like timers at 500 and 1000 ms were passed"
    );
    assert_eq!(redraws.load(Ordering::SeqCst), count + 2);
    assert_eq!(waited.idle_since, Some(at(0)));
    Ok(())
}

#[test]
fn an_app_timer_at_a_widget_timers_instant_ends_the_wait() -> Result {
    // A caret's blink can land on the instant an app timer fires; the app's work must end the
    // wait there, as it would a moment either side.
    for ms in [500, 1000] {
        let boot = || App {
            look: Look::TimerRedraw,
            ..App::default()
        };
        let mut h = Harness::new(program(boot, move || {
            after(ms, Message::Log("timer".to_owned()))
        }))?;
        let waited = h.wait(at(1200))?;
        assert_eq!(waited.at, at(ms), "the app timer at {ms} ms ended the wait");
        assert_eq!(waited.idle_since, None);
        assert_eq!(log(&h), ["timer"]);
    }
    Ok(())
}

#[test]
fn a_widget_timer_before_a_pending_frame_does_not_take_its_place() -> Result {
    let boot = || App {
        look: Look::QuickTimerRedraw,
        ..App::default()
    };
    let mut h = Harness::new(program(boot, Task::none))?;
    h.dispatch(Message::Log("changed".to_owned()))?;
    let generation = h.generation();
    let waited = h.wait(at(40))?;
    let boundary = crate::time::next_frame_boundary(at(0), h.frame_interval());
    assert!(
        waited.at >= boundary && waited.at < at(20),
        "the frame came on its boundary despite the 5 ms timer, at {:?}",
        waited.at
    );
    assert_eq!(h.generation(), generation + 1);
    Ok(())
}

#[test]
fn a_widget_asking_for_a_redraw_at_its_own_instant_waits_for_the_next_frame() -> Result {
    let boot = || App {
        look: Look::TimerAfter(Duration::ZERO),
        ..App::default()
    };
    let mut h = Harness::new(program(boot, Task::none))?;
    h.advance(VirtualDuration::from_millis(100))?;
    assert_eq!(h.now(), at(100));
    Ok(())
}

#[test]
fn a_widget_timer_ends_when_its_widget_stops_asking_whatever_its_instant() -> Result {
    for after in [5, 40, 600].map(Duration::from_millis) {
        let boot = move || App {
            look: Look::TimerAfter(after),
            ..App::default()
        };
        let mut h = Harness::new(program(boot, Task::none))?;
        assert!(h.next_wake_up().is_some(), "after {after:?}");
        h.dispatch(Message::Look(Look::Plain))?;
        h.next_frame()?;
        assert_eq!(
            h.next_wake_up(),
            None,
            "the widget that asked for a redraw {after:?} later is gone"
        );
    }
    Ok(())
}

#[test]
fn a_widget_timer_between_frames_never_splits_an_autoscroll_step() -> Result {
    let mut runs = Vec::new();
    for after in [3, 7, 11].map(Duration::from_millis) {
        let boot = move || App {
            look: Look::AutoScroll(after),
            ..App::default()
        };
        let mut h = Harness::new(program(boot, Task::none))?;
        let press = iced::Point::new(50.0, 100.0);
        let _ = h.send(&[
            Event::Mouse(mouse::Event::CursorMoved { position: press }),
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Middle)),
        ])?;
        for step in 0..10u8 {
            let _ = h.send(&[Event::Mouse(mouse::Event::CursorMoved {
                position: iced::Point::new(50.0, 180.0 + f32::from(step)),
            })])?;
            h.advance(VirtualDuration::from_millis(30))?;
        }
        let messages: Vec<(VirtualInstant, String)> = h
            .messages()
            .iter()
            .map(|m| (m.at, m.debug.clone()))
            .collect();
        assert!(log(&h).len() > 5, "the list autoscrolled after {after:?}");
        runs.push(messages);
    }
    assert!(runs.windows(2).all(|pair| pair[0] == pair[1]), "{runs:?}");
    Ok(())
}

fn tooltip_app() -> Result<Harness<impl TestProgram<State = App, Message = Message>>> {
    let boot = || App {
        look: Look::Tooltip,
        ..App::default()
    };
    Harness::new(program(boot, Task::none))
}

fn hover(
    h: &mut Harness<impl TestProgram<State = App, Message = Message>>,
    x: f32,
    y: f32,
) -> Result {
    let position = iced::Point::new(x, y);
    let _ = h.send(&[Event::Mouse(mouse::Event::CursorMoved { position })])?;
    Ok(())
}

#[test]
fn the_pointer_never_rests_on_a_delayed_tooltip_trigger() -> Result {
    let mut h = tooltip_app()?;
    let window = h.focused().unwrap();
    hover(&mut h, 20.0, 10.0)?;
    assert_eq!(h.real_clock_deadline(window)?.tooltip_leaves, 1);
    assert!(
        h.diagnostics()
            .iter()
            .any(|d| d.kind == DiagnosticKind::TooltipLeft { window })
    );
    assert_eq!(h.surface(window)?.cursor, mouse::Cursor::Unavailable);
    Ok(())
}

#[test]
fn the_tooltip_rule_runs_after_a_turn_with_no_pointer_action() -> Result {
    let mut h = tooltip_app()?;
    let window = h.focused().unwrap();
    hover(&mut h, 20.0, 110.0)?;
    assert_eq!(h.real_clock_deadline(window)?.tooltip_leaves, 0);
    h.dispatch(Message::Move(100.0))?;
    assert_eq!(h.real_clock_deadline(window)?.tooltip_leaves, 1);
    Ok(())
}

#[test]
fn a_task_that_never_stops_is_never_idle() {
    let forever = || {
        Task::perform(
            async {
                loop {
                    tokio::task::yield_now().await;
                }
            },
            |()| Message::Log(String::new()),
        )
    };
    let error = plain(forever).err();
    assert!(
        matches!(&error, Some(Error::Harness(HarnessError::NeverIdle { busiest, .. })) if !busiest.is_empty()),
        "{error:?}"
    );
}

#[test]
fn a_task_panic_fails_the_step() {
    let panics = || {
        Task::perform(async { panic!("the save exploded") }, |()| {
            Message::Log(String::new())
        })
    };
    let error = plain(panics).err();
    assert!(
        matches!(&error, Some(Error::Harness(HarnessError::TaskPanicked { message, .. })) if message == "the save exploded"),
        "{error:?}"
    );
}

/// A real clock that moves a minute on every reading.
struct Racing {
    start: Instant,
    reads: AtomicU64,
}

impl RealClock for Racing {
    fn now(&self) -> Instant {
        let reads = u32::try_from(self.reads.fetch_add(1, Ordering::SeqCst)).unwrap();
        self.start + Duration::from_secs(60) * reads
    }
}

fn racing() -> Arc<dyn RealClock> {
    Arc::new(Racing {
        start: crate::config::SystemClock.now(),
        reads: AtomicU64::new(0),
    })
}

static KEYS: AtomicU64 = AtomicU64::new(1);

/// A subscription fed through a channel, and its sender.
fn fed() -> (u64, iced::futures::channel::mpsc::UnboundedSender<u32>) {
    let key = KEYS.fetch_add(1, Ordering::SeqCst);
    let (sender, receiver) = iced::futures::channel::mpsc::unbounded();
    FEEDS.lock().unwrap().insert(key, receiver);
    (key, sender)
}

fn fed_program(key: u64) -> impl TestProgram<State = App, Message = Message> {
    program(
        move || App {
            feed: Some(key),
            ..App::default()
        },
        Task::none,
    )
}

#[test]
fn a_declared_subscription_delivery_lands_at_the_deadline_however_the_thread_races() -> Result {
    for _ in 0..20 {
        a_declared_delivery_is_waited_for()?;
    }
    Ok(())
}

/// The thread sends whenever it is scheduled: before the wait, during the settle, or while
/// the wait blocks. The delivery is held until the wait blocks on its sources at the
/// deadline, so every one of those ends at the same instant.
fn a_declared_delivery_is_waited_for() -> Result {
    let (key, sender) = fed();
    let mut h = Harness::builder(fed_program(key))
        .external_source(ExternalSource::Subscriptions)
        .hang_after(crate::config::HangAfter::After(
            crate::config::HangWindow::from_secs(std::num::NonZeroU64::new(15).unwrap()),
        ))
        .build()?;
    let thread = std::thread::spawn(move || sender.unbounded_send(7).is_ok());
    let deadline = h.now() + VirtualDuration::from_secs(5);
    let waited = h.advance_until(deadline, |h| h.state().got == [7])?;
    assert!(thread.join().unwrap());
    assert_eq!(h.state().got, vec![7]);
    assert_eq!(waited.at, at(5_000));
    Ok(())
}

#[test]
fn an_undeclared_foreign_wake_is_a_diagnostic_and_the_step_passes() -> Result {
    let (key, sender) = fed();
    let mut h = Harness::new(fed_program(key))?;
    std::thread::spawn(move || sender.unbounded_send(3).is_ok())
        .join()
        .unwrap();
    h.settle()?;
    assert_eq!(h.state().got, vec![3]);
    assert!(
        h.diagnostics()
            .iter()
            .any(|d| matches!(d.kind, DiagnosticKind::ForeignWake { .. }))
    );
    Ok(())
}

#[test]
fn a_wait_on_a_silent_declared_source_ends_at_the_fixed_ceiling() -> Result {
    let (key, _sender) = fed();
    let mut h = Harness::builder(fed_program(key))
        .external_source(ExternalSource::Subscriptions)
        .real_clock(racing())
        .build()?;
    let deadline = h.now() + VirtualDuration::from_secs(5);
    let error = h.advance_until(deadline, |_| false).unwrap_err();
    assert!(
        matches!(&error, Error::Harness(HarnessError::Hung { cause: HangCause::ExternalSources { sources }, .. }) if sources == &["subscriptions".to_owned()]),
        "{error:?}"
    );
    assert_eq!(h.now(), deadline);
    let began = h.real_now();
    let waited = h.wait(deadline)?;
    assert!(!waited.ceiling_reached);
    assert_eq!(waited.external, vec!["subscriptions".to_owned()]);
    let waited = h.wait_external(began)?;
    assert!(waited.ceiling_reached);
    assert_eq!(waited.external, vec!["subscriptions".to_owned()]);
    assert_eq!(h.now(), deadline, "virtual time stands still on the source");
    Ok(())
}

#[test]
fn blocking_work_reads_the_virtual_wall_clock() -> Result {
    let mut h = Harness::new(program(App::default, Task::none))?;
    h.advance(VirtualDuration::from_secs(3))?;
    let stamped = h.block_on(async {
        tokio::task::spawn_blocking(icedwright_probe::time::system_now).await
    })?;
    assert_eq!(stamped.ok(), Some(h.wall_clock()));
    Ok(())
}

#[test]
fn two_harnesses_on_one_thread_each_keep_their_wall_clock_whatever_the_drop_order() -> Result {
    let start = |secs| std::time::SystemTime::UNIX_EPOCH + Duration::from_secs(secs);
    let mut first = Harness::builder(program(App::default, Task::none))
        .wall_clock_start(start(1_000))
        .build()?;
    let mut second = Harness::builder(program(App::default, Task::none))
        .wall_clock_start(start(2_000))
        .build()?;
    let in_first = first.block_on(async { icedwright_probe::time::system_now() })?;
    assert_eq!(in_first, start(1_000));
    drop(first);
    let in_second = second.block_on(async { icedwright_probe::time::system_now() })?;
    assert_eq!(in_second, start(2_000));
    assert_eq!(icedwright_probe::time::system_now(), start(2_000));
    Ok(())
}

icedwright_probe::task_name!(Index: u32);

#[test]
fn errors_from_one_turn_fail_that_step_and_not_the_next() -> Result {
    let boot = || App {
        start: Some(Box::new(|| {
            Task::batch([
                Task::perform(Index::task(async { 7 }), Message::Got),
                Task::perform(async { panic!("the save exploded") }, |()| {
                    Message::Log(String::new())
                }),
            ])
        })),
        ..App::default()
    };
    let mut h = Harness::builder(program(boot, Task::none))
        .tasks(|rules| {
            rules.deny_unrouted("*");
        })
        .build()?;
    let first = h.dispatch(Message::Start).err();
    assert!(
        matches!(
            first,
            Some(Error::Harness(HarnessError::TaskPanicked { .. }))
        ),
        "{first:?}"
    );
    h.dispatch(Message::Log("after".to_owned()))?;
    Ok(())
}

#[test]
fn an_external_one_shot_keeps_settle_waiting_with_the_clock_still() -> Result {
    let (sender, receiver) = iced::futures::channel::oneshot::channel::<u32>();
    let receiver = Arc::new(Mutex::new(Some(receiver)));
    let boot = move || {
        let receiver = receiver.clone();
        App {
            start: Some(Box::new(move || {
                let receiver = receiver.lock().unwrap().take();
                let job = Index::task(async move {
                    match receiver {
                        Some(receiver) => receiver.await.unwrap_or_default(),
                        None => 0,
                    }
                })
                .external();
                Task::perform(job, Message::Got)
            })),
            ..App::default()
        }
    };
    let mut h = Harness::new(program(boot, Task::none))?;
    let worker = std::thread::spawn(move || sender.send(42).is_ok());
    h.dispatch(Message::Start)?;
    assert!(worker.join().unwrap());
    assert_eq!(h.state().got, vec![42]);
    assert_eq!(h.now(), at(0));
    Ok(())
}

icedwright_probe::task_name!(Pick: Option<String>);

fn picking(calls: Calls<(), Option<String>>) -> impl TestProgram<State = App, Message = Message> {
    let boot = move || {
        let calls = calls.clone();
        App {
            start: Some(Box::new(move || {
                Task::perform(calls.call_async::<Pick>(()), |picked| {
                    Message::Log(picked.unwrap_or_default())
                })
            })),
            ..App::default()
        }
    };
    program(boot, Task::none)
}

#[test]
fn a_fake_call_answers_from_reply_with_and_is_exempt_from_deny_unrouted() -> Result {
    let calls = Calls::new("desktop.pick").reply_with(|()| Some("notes.md".to_owned()));
    let mut h = Harness::builder(picking(calls.clone()))
        .tasks(|rules| {
            rules.deny_unrouted("*");
        })
        .build()?;
    h.dispatch(Message::Start)?;
    assert_eq!(log(&h), vec!["notes.md"]);
    assert_eq!(calls.calls(), vec![()]);
    Ok(())
}

#[test]
fn a_held_fake_call_is_resolved_like_any_named_task() -> Result {
    let mut h = Harness::builder(picking(Calls::new("desktop.pick")))
        .tasks(|rules| {
            rules.hold::<Pick>();
        })
        .build()?;
    h.dispatch(Message::Start)?;
    let held: Vec<_> = h
        .tasks()
        .held()
        .map(|t| t.detail().map(str::to_owned))
        .collect();
    assert_eq!(held, vec![Some("()".to_owned())]);
    h.tasks().resolve::<Pick>(Some("held.md".to_owned()))?;
    assert_eq!(log(&h), vec!["held.md"]);
    Ok(())
}

#[test]
fn an_untyped_id_becomes_typed_only_for_its_own_name() -> Result {
    icedwright_probe::task_name!(Other: u32);
    let mut h = Harness::builder(picking(Calls::new("desktop.pick")))
        .tasks(|rules| {
            rules.hold_matching(Pick::NAME);
        })
        .build()?;
    h.dispatch(Message::Start)?;
    let mut tasks = h.tasks();
    let held: Vec<_> = tasks.held().map(TaskInfo::id).collect();
    let [id] = held[..] else {
        panic!("expected one held task, got {held:?}");
    };
    assert!(tasks.typed::<Other>(id).is_err());
    let typed = tasks.typed::<Pick>(id)?;
    assert_eq!(typed.untyped(), id);
    tasks.resolve_task(typed, Some("typed.md".to_owned()))?;
    assert_eq!(log(&h), vec!["typed.md"]);
    Ok(())
}

#[test]
fn an_unanswered_fake_call_fails_the_step() -> Result {
    let mut h = Harness::new(picking(Calls::new("desktop.pick")))?;
    let error = h.dispatch(Message::Start).unwrap_err();
    assert!(
        matches!(
            &error,
            Error::Harness(HarnessError::Unanswered {
                fake: "desktop.pick",
                ..
            })
        ),
        "{error:?}"
    );
    Ok(())
}

#[test]
fn a_pattern_that_matched_a_task_is_used_even_when_a_newer_rule_decided() -> Result {
    let mut h = Harness::builder(picking(Calls::new("desktop.pick")))
        .tasks(|rules| {
            rules.hold_matching(Pick::NAME);
            rules.route::<Pick>(|_| Some("routed".to_owned()));
        })
        .build()?;
    h.dispatch(Message::Start)?;
    assert_eq!(log(&h), vec!["routed"]);
    assert!(h.rules().unused_patterns().is_empty());
    Ok(())
}

#[test]
fn the_most_recent_matching_rule_wins_and_unused_patterns_warn() -> Result {
    let mut h = Harness::builder(picking(Calls::new("desktop.pick")))
        .tasks(|rules| {
            rules.hold::<Pick>();
            rules.route::<Pick>(|_| Some("routed".to_owned()));
            rules.hold_matching("nothing::*");
        })
        .build()?;
    h.dispatch(Message::Start)?;
    assert_eq!(log(&h), vec!["routed"]);
    assert_eq!(h.rules().unused_patterns(), vec!["nothing::*".to_owned()]);
    let rule = h.rules().hold::<Pick>();
    h.dispatch(Message::Start)?;
    assert_eq!(h.tasks().held().count(), 1);
    let error = h.finish().unwrap_err();
    assert!(
        matches!(error, Error::Harness(HarnessError::HeldAtEnd(_))),
        "{error:?}"
    );
    let _ = rule;
    Ok(())
}

#[test]
fn hold_unnamed_holds_the_task_an_update_returns_and_replace_with_message_answers_it() -> Result {
    let boot = || App {
        start: Some(Box::new(|| after(10, Message::Log("real".to_owned())))),
        ..App::default()
    };
    let mut h = Harness::builder(program(boot, Task::none))
        .tasks(|rules| {
            rules.hold_unnamed(|m| matches!(m, Message::Start));
        })
        .build()?;
    h.dispatch(Message::Start)?;
    h.advance(VirtualDuration::from_secs(1))?;
    assert!(log(&h).is_empty());
    let id = h.tasks().held().next().map(TaskInfo::id).expect("held");
    h.tasks()
        .replace_with_message(id, Message::Log("replaced".to_owned()))?;
    assert_eq!(log(&h), vec!["replaced"]);
    assert_eq!(h.messages().last().unwrap().origin, MessageOrigin::Task(id));
    Ok(())
}

#[test]
fn clipboard_tasks_use_the_fake_with_the_task_as_writer() -> Result {
    let tasks = || {
        Task::batch([
            iced::clipboard::write("copied".to_owned()),
            iced::clipboard::read_primary().map(Message::Clip),
        ])
    };
    let mut h = Harness::builder(program(App::default, tasks))
        .clipboard({
            let mut clipboard = FakeClipboard::default();
            clipboard.set_primary("selected");
            clipboard
        })
        .build()?;
    assert_eq!(h.clipboard().text(), Some("copied"));
    assert!(matches!(
        h.clipboard().writes()[0].by,
        crate::fakes::Writer::Task(_)
    ));
    assert_eq!(h.state().clip, Some(Some("selected".to_owned())));
    Ok(())
}

#[test]
fn the_system_theme_answers_tasks() -> Result {
    let h = Harness::builder(program(App::default, || {
        iced::system::theme().map(Message::Theme)
    }))
    .system_theme(theme::Mode::Dark)
    .build()?;
    assert_eq!(h.state().mode, Some(theme::Mode::Dark));
    Ok(())
}

#[test]
fn file_drops_are_refused_on_wayland() -> Result {
    let mut h = Harness::builder(program(App::default, Task::none))
        .platform(crate::config::Platform::Wayland)
        .build()?;
    let error = h.main_window()?.drop_files(["notes.md"]).unwrap_err();
    assert!(
        matches!(error, Error::Harness(HarnessError::UnsupportedAction(_))),
        "{error:?}"
    );
    Ok(())
}

#[derive(Debug, thiserror::Error)]
#[error("the store is locked")]
struct StoreLocked(#[source] std::io::Error);

#[test]
fn errors_convert_and_print_their_report() {
    fn io() -> Result {
        Err(std::io::Error::other("disk full"))?;
        Ok(())
    }
    fn json() -> Result {
        let _: u32 = serde_json::from_str("not json")?;
        Ok(())
    }
    assert!(matches!(io(), Err(Error::Io(_))));
    assert!(matches!(json(), Err(Error::Json(_))));
    let error = Error::other(StoreLocked(std::io::Error::other("held by pid 7")));
    assert_eq!(error.to_string(), "the store is locked");
    let source = std::error::Error::source(&error).map(ToString::to_string);
    assert_eq!(source.as_deref(), Some("the store is locked"));
    assert_eq!(
        format!("{error:?}"),
        "the store is locked\n  caused by: held by pid 7"
    );
    let locator: Error =
        icedwright_locator::Locator::<icedwright_locator::AnyRole>::from_str_checked("role=")
            .unwrap_err();
    assert!(matches!(locator, Error::Locator(_)));
    let harness: Error = HarnessError::Exited.into();
    assert_eq!(format!("{harness:?}"), "the app has exited");
    let scale: Error = icedwright_types::ScaleFactor::new(0.0).unwrap_err().into();
    assert!(matches!(scale, Error::ScaleFactor(_)));
}

trait FromStrChecked: Sized {
    fn from_str_checked(text: &str) -> Result<Self>;
}

impl FromStrChecked for icedwright_locator::Locator<icedwright_locator::AnyRole> {
    fn from_str_checked(text: &str) -> Result<Self> {
        Ok(text.parse()?)
    }
}

#[derive(Debug, Default)]
struct Animated {
    wanted: u32,
    frames: Vec<iced::time::Instant>,
}

#[derive(Debug, Clone)]
enum Animate {
    Start(u32),
    Frame(iced::time::Instant),
}

impl Animated {
    fn update(&mut self, message: Animate) {
        match message {
            Animate::Start(frames) => self.wanted = frames,
            Animate::Frame(at) => self.frames.push(at),
        }
    }

    fn subscription(&self) -> Subscription<Animate> {
        if self.frames.len() >= self.wanted as usize {
            return Subscription::none();
        }
        window::frames().map(Animate::Frame)
    }

    fn view(&self) -> Element<'_, Animate> {
        text(self.frames.len()).into()
    }
}

#[test]
fn the_raw_tree_is_what_the_semantic_tree_is_inferred_from() -> Result {
    let mut h = plain(Task::none)?;
    h.dispatch(Message::Log("hello".to_owned()))?;
    let raw = h.raw_tree()?;
    assert_eq!(raw.windows.len(), 1);
    assert!(raw.windows[0].info.is_some());
    assert_eq!(icedwright_semantics::infer(&raw), *h.tree()?);
    Ok(())
}

#[test]
fn a_message_at_an_instant_already_drawn_asks_for_the_next_frame() -> Result {
    let program = iced::application(Animated::default, Animated::update, Animated::view)
        .subscription(Animated::subscription)
        .theme(Theme::Light);
    let mut h = Harness::builder(program)
        .frame_interval(Duration::from_millis(10))
        .build()?;
    let started = h.now();
    h.dispatch(Animate::Start(4))?;
    assert!(
        h.state().frames.is_empty(),
        "this instant's frame is already out"
    );
    h.advance(Duration::from_secs(1))?;
    let frames: Vec<VirtualInstant> = h
        .state()
        .frames
        .iter()
        .filter_map(|at| match h.classify(*at) {
            Clock::Virtual(at) => Some(at),
            Clock::Real => None,
        })
        .collect();
    let boundaries: Vec<VirtualInstant> =
        (1..=4).map(|n| started + h.frame_interval() * n).collect();
    assert_eq!(frames, boundaries);
    Ok(())
}

static DEBUG_CALLS: AtomicUsize = AtomicUsize::new(0);

/// A message whose `Debug` text is large and counted.
#[derive(Clone)]
struct Payload(u32);

impl std::fmt::Debug for Payload {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        DEBUG_CALLS.fetch_add(1, Ordering::SeqCst);
        write!(f, "Payload({}, {})", self.0, "x".repeat(64 * 1024))
    }
}

/// A task that produces `next` and then stays alive.
fn produce(next: u32) -> Task<Payload> {
    use iced::futures::StreamExt;
    let stream = iced::futures::stream::once(std::future::ready(Payload(next)))
        .chain(iced::futures::stream::pending());
    Task::run(stream, |payload| payload)
}

/// Five messages, each from a task that stays alive, so every turn after the first sees
/// several tasks that hold a large message's text.
#[test]
fn task_records_share_message_text_instead_of_copying_it() -> Result {
    fn update(seen: &mut u32, Payload(n): Payload) -> Task<Payload> {
        *seen = n;
        if n < 5 { produce(n + 1) } else { Task::none() }
    }
    fn view(seen: &u32) -> Element<'_, Payload> {
        text(seen.to_string()).into()
    }
    DEBUG_CALLS.store(0, Ordering::SeqCst);
    let program = iced::application(|| (0, produce(1)), update, view).theme(Theme::Light);
    let mut h = Harness::new(program)?;
    h.settle()?;
    assert_eq!(*h.state(), 5);
    assert_eq!(DEBUG_CALLS.load(Ordering::SeqCst), 5, "once per message");
    let (first, second) = (h.task_infos(), h.task_infos());
    assert_eq!(first.len(), second.len());
    let mut produced = 0;
    for (a, b) in first.iter().zip(&second) {
        assert!(std::ptr::eq(a.spawn(), b.spawn()), "{a:?}");
        if !a.produced().is_empty() {
            produced += 1;
            assert!(std::ptr::eq(a.produced(), b.produced()), "{a:?}");
        }
    }
    assert_eq!(produced, 5);
    assert_eq!(DEBUG_CALLS.load(Ordering::SeqCst), 5);
    Ok(())
}
