//! The update, view and redraw loop, virtual time, and the runtime actions the harness
//! performs itself.

use std::sync::Arc;
use std::time::Duration;

use iced_core::renderer::Headless;
use iced_core::theme::Base;
use iced_core::widget::{Operation, operation};
use iced_core::{Event, event, mouse, renderer, theme, window};
use iced_futures::futures::{FutureExt, StreamExt};
use iced_futures::subscription;
use iced_runtime::{Action, Task};
use icedwright_protocol::{RawTree, RawWindowInfo, WindowId};
use icedwright_semantics::SemanticTree;
use icedwright_types::units::{Logical, ScaleFactor};
use icedwright_types::{Point, Size, VirtualDuration, VirtualInstant};

use icedwright_check::actionability::LayerCursors;

use super::surface::{CursorReadings, delayed_tooltip_under, with_ui};
use super::{
    DiagnosticKind, Envelope, ExternalWait, Harness, Origin, Probed, Severity, Surface, TestProgram,
};
use crate::config::Draw;
use crate::effects::{ExternalSource, Spawn, TaskState, UntypedTaskId};
use crate::error::{HangCause, HarnessError, Result};
use crate::fakes::Writer;
use crate::messages::{MessageOrigin, MessageRecord};
use crate::runtime::{Instrumented, TaskRecord, lock};
use crate::time::{VirtualClock, Waited, WakeKind, busiest};
use crate::windows::{Effect, WindowInfo};

/// A window's tree and layer readings, recorded in the interface that handled an event.
type Recorded = (RawTree, LayerCursors);

/// `settle` gives up after this many turns that each did something.
const MAX_TURNS: u32 = 100_000;

/// How often a blocked wait looks at the hang detector again. Only the hang detector's own
/// window decides whether a wait has failed.
const RECHECK: Duration = Duration::from_millis(50);

impl<P: TestProgram> Harness<P> {
    pub(crate) fn check_live(&self) -> Result {
        if self.exited {
            return Err(HarnessError::Exited.into());
        }
        Ok(())
    }

    fn enter(tokio: &Option<tokio::runtime::Runtime>) -> Option<tokio::runtime::EnterGuard<'_>> {
        tokio.as_ref().map(tokio::runtime::Runtime::enter)
    }

    /// Runs turns until one does nothing. Never moves virtual time.
    #[track_caller]
    pub fn settle(&mut self) -> Result {
        self.step(
            || icedwright_trace::StepKind::Action {
                action: "settle".to_owned(),
                locator: None,
                resolved: None,
                point: None,
                input: None,
            },
            Self::run_until_settled,
        )
    }

    pub(crate) fn run_until_settled(&mut self) -> Result {
        if self.exited {
            return Ok(());
        }
        let mut quiet = 0u8;
        for _ in 0..MAX_TURNS {
            let seen = self.signal.generation();
            let worked = self.turn()?;
            self.observe_tasks();
            self.take_errors()?;
            if self.exited {
                return Ok(());
            }
            if worked {
                quiet = 0;
                self.hang.progress();
                self.last_work_at = self.now();
                self.finish_blocking(seen)?;
                continue;
            }
            if self.blocking.in_flight() > 0
                || !self.control.borrow().external_in_flight().is_empty()
            {
                self.wait_owned_work(seen)?;
                continue;
            }
            let alive = self
                .tokio
                .as_ref()
                .map_or(0, |tokio| tokio.metrics().num_alive_tasks());
            if alive == self.alive {
                quiet += 1;
            } else {
                quiet = 0;
                self.alive = alive;
            }
            if quiet < 2 {
                continue;
            }
            if !self.devices.pointer_held() && self.leave_delayed_tooltips()? {
                quiet = 0;
                continue;
            }
            let at = self.now();
            self.observe(|observer| observer.settled(at));
            return Ok(());
        }
        let polls: Vec<(UntypedTaskId, u64)> = lock(&self.book)
            .tasks
            .iter()
            .map(|(id, record)| (*id, record.polls))
            .collect();
        Err(HarnessError::NeverIdle {
            turns: MAX_TURNS,
            busiest: busiest(polls),
        }
        .into())
    }

    /// Lets the blocking work in flight finish before the next turn, so which turn sees its
    /// result, and whether that is before or after the instant's frame, never depends on how
    /// fast its thread runs.
    fn finish_blocking(&mut self, seen: u64) -> Result {
        let mut seen = seen;
        while self.blocking.in_flight() > 0 {
            self.wait_owned_work(seen)?;
            seen = self.signal.generation();
        }
        Ok(())
    }

    /// Blocks until blocking work or a declared one-shot reports, failing if nothing
    /// progresses for the hang window.
    fn wait_owned_work(&mut self, seen: u64) -> Result {
        let _open = self.blocking.open();
        let mut seen = seen;
        loop {
            let external = self.control.borrow().external_in_flight().len();
            if self.blocking.in_flight() == 0 && external == 0 {
                return Ok(());
            }
            let now = self.signal.wait_past(seen, RECHECK);
            if now != seen {
                return Ok(());
            }
            seen = now;
            let sources = self.declared_sources();
            let blocking = self.blocking.in_flight() > 0;
            self.hang.check("settle", || {
                if blocking {
                    HangCause::BlockingWork { job: None }
                } else {
                    HangCause::ExternalSources { sources }
                }
            })?;
        }
    }

    /// Opens the blocking threads' start gate and waits until no blocking work is in flight,
    /// failing if nothing progresses for the hang window. This is the only place blocking
    /// work spawned by app code runs, so it never runs beside app code or a round.
    pub(crate) fn drain_blocking(&mut self) -> Result {
        let _open = self.blocking.open();
        let mut seen = self.signal.generation();
        while self.blocking.in_flight() > 0 {
            let now = self.signal.wait_past(seen, RECHECK);
            if now != seen {
                seen = now;
                continue;
            }
            self.hang
                .check("settle", || HangCause::BlockingWork { job: None })?;
        }
        Ok(())
    }

    /// One turn: input, actions from tasks, messages, a frame if anything changed, and one
    /// round of the runtime. Returns whether it did anything.
    fn turn(&mut self) -> Result<bool> {
        self.drain_blocking()?;
        // A foreign wake recorded before this turn's runtime round has had its task polled.
        self.foreign_polled = lock(&self.book).foreign.len();
        let mut worked = false;
        let input = std::mem::take(&mut self.input);
        for (id, events) in input {
            if !self.surfaces.contains_key(&id) {
                continue;
            }
            worked = true;
            let _ = self.deliver_input(id, events, true, false)?;
        }
        while let Ok(envelope) = self.receiver.try_recv() {
            worked = true;
            self.perform(envelope)?;
            if self.exited {
                return Ok(true);
            }
        }
        let applied = self.apply_messages();
        worked |= applied;
        if self.dirty {
            self.dirty = false;
            worked = true;
            let ids: Vec<window::Id> = self.surfaces.keys().copied().collect();
            let broadcast = self.broadcast_at != Some(self.now());
            for id in ids {
                self.deliver_redraw(id, broadcast)?;
            }
            if broadcast {
                self.broadcast_at = Some(self.now());
            } else if applied {
                // iced's shell requests a redraw of every window after an update; this
                // instant's frame is already out, so it is the next frame's.
                for surface in self.surfaces.values_mut() {
                    surface.redraw.frame = true;
                }
            }
        }
        if worked {
            self.generation += 1;
        }
        // Blocking work `update` or `view` started has waited at the gate; it runs now, after
        // every app call of the turn and before the round.
        self.drain_blocking()?;
        let polls = lock(&self.book).polls;
        self.executor.hub().deliver_held();
        if let Some(tokio) = &self.tokio {
            crate::watchdog::app_call("a task's poll", || {
                tokio.block_on(tokio::task::yield_now());
            });
        }
        if lock(&self.book).polls != polls {
            worked = true;
        }
        Ok(worked)
    }

    /// Fails the step with the first error a task or the controller reported.
    fn take_errors(&mut self) -> Result {
        let foreign: Vec<UntypedTaskId> = {
            let book = lock(&self.book);
            book.foreign
                .get(self.foreign_seen..)
                .unwrap_or_default()
                .to_vec()
        };
        self.foreign_seen += foreign.len();
        for task in foreign {
            self.diagnose(Severity::Warning, DiagnosticKind::ForeignWake { task });
        }
        // Both lists are emptied, so what this turn did fails this step and never a later one.
        let panic = lock(&self.book).panics.drain(..).next();
        let error = self.control.borrow_mut().errors.drain(..).next();
        if let Some((task, message)) = panic {
            return Err(HarnessError::TaskPanicked { task, message }.into());
        }
        match error {
            Some(error) => Err(error.into()),
            None => Ok(()),
        }
    }

    fn layout_size(&self, id: window::Id) -> Result<iced_core::Size, HarnessError> {
        Ok(self.set.get(id)?.info.layout_size())
    }

    fn raw_info(&self, id: window::Id) -> Result<RawWindowInfo, HarnessError> {
        let state = self.set.get(id)?;
        let size = state.info.layout_size();
        Ok(RawWindowInfo {
            id: WindowId(state.ordinal),
            title: state.info.title.clone(),
            size: Size::new(size.width, size.height),
            scale_factor: state.info.scale_factor,
        })
    }

    /// Runs `events` through the window's interface, broadcasts them to subscriptions unless
    /// `broadcast` is off, queues the messages, and records the tree in the same interface
    /// when `probe` is on, so annotations' cursor readings are this event's.
    pub(crate) fn deliver_input(
        &mut self,
        id: window::Id,
        events: Vec<Event>,
        broadcast: bool,
        probe: bool,
    ) -> Result<(Vec<event::Status>, Option<Recorded>)> {
        let now = self.now();
        let size = self.layout_size(id)?;
        let info = self.raw_info(id)?;
        let Self {
            program,
            state,
            surfaces,
            clipboard,
            clock,
            tokio,
            queue,
            subscriptions,
            ..
        } = self;
        let surface = surfaces
            .get_mut(&id)
            .ok_or(HarnessError::NoSuchWindow(id))?;
        for event in &events {
            match event {
                Event::Mouse(mouse::Event::CursorMoved { position }) => {
                    surface.cursor = mouse::Cursor::Available(*position);
                }
                Event::Mouse(mouse::Event::CursorLeft) => {
                    surface.cursor = mouse::Cursor::Unavailable
                }
                _ => {}
            }
        }
        let cursor = surface.cursor;
        clipboard.attribute(Writer::Widget(id), now);
        let _enter = Self::enter(tokio);
        let mut messages = Vec::new();
        let (ui_state, statuses, raw) = with_ui(
            program,
            state,
            id,
            size,
            &mut surface.cache,
            &mut surface.renderer,
            |ui, renderer| {
                let (ui_state, statuses) =
                    ui.update(&events, cursor, renderer, clipboard, &mut messages);
                let raw = probe.then(|| {
                    let mut readings = CursorReadings::default();
                    ui.operate(renderer, &mut readings);
                    (
                        icedwright_semantics::record(ui, renderer, info),
                        readings.into_layers(),
                    )
                });
                (ui_state, statuses, raw)
            },
        );
        surface.record(ui_state, clock, false);
        if broadcast {
            for (event, status) in events.iter().zip(&statuses) {
                subscriptions.broadcast(subscription::Event::Interaction {
                    window: id,
                    event: event.clone(),
                    status: *status,
                });
            }
        }
        queue.extend(messages.into_iter().map(|m| (m, MessageOrigin::Input(id))));
        self.dirty = true;
        self.observe(|observer| {
            for (event, status) in events.iter().zip(&statuses) {
                observer.event(id, event, *status);
            }
        });
        Ok((statuses, raw))
    }

    /// Delivers `RedrawRequested` at the current instant, up to three times while it produces
    /// messages or changes the layout, as winit does.
    fn deliver_redraw(&mut self, id: window::Id, broadcast: bool) -> Result<bool> {
        let now = self.now();
        let at = self.clock.to_iced(now);
        let size = self.layout_size(id)?;
        let event = Event::Window(window::Event::RedrawRequested(at));
        let Self {
            program,
            state,
            surfaces,
            clipboard,
            clock,
            tokio,
            queue,
            subscriptions,
            draw,
            ..
        } = self;
        let surface = surfaces
            .get_mut(&id)
            .ok_or(HarnessError::NoSuchWindow(id))?;
        surface.redraw = surface.redraw.before_redraw(now);
        let _enter = Self::enter(tokio);
        let cursor = surface.cursor;
        let style = program.style(state, &surface.theme);
        let mut changed_any = false;
        let mut first_status = None;
        for _ in 0..3 {
            let mut messages = Vec::new();
            let theme = &surface.theme;
            let (ui_state, statuses) = with_ui(
                program,
                state,
                id,
                size,
                &mut surface.cache,
                &mut surface.renderer,
                |ui, renderer| {
                    let out = ui.update(
                        std::slice::from_ref(&event),
                        cursor,
                        renderer,
                        clipboard,
                        &mut messages,
                    );
                    if *draw == Draw::EveryFrame {
                        ui.draw(
                            renderer,
                            theme,
                            &renderer::Style {
                                text_color: style.text_color,
                            },
                            cursor,
                        );
                    }
                    out
                },
            );
            let layout_changed = surface.record(ui_state, clock, true);
            first_status = first_status.or(statuses.first().copied());
            let changed = !messages.is_empty() || layout_changed;
            queue.extend(messages.into_iter().map(|m| (m, MessageOrigin::Input(id))));
            changed_any |= changed;
            if !changed {
                break;
            }
        }
        if broadcast {
            subscriptions.broadcast(subscription::Event::Interaction {
                window: id,
                event,
                status: first_status.unwrap_or(event::Status::Ignored),
            });
        }
        Ok(changed_any)
    }

    /// Applies queued messages in order, logging each, and starts the tasks they return.
    fn apply_messages(&mut self) -> bool {
        if self.queue.is_empty() {
            return false;
        }
        while let Some((message, origin)) = self.queue.pop_front() {
            let record = MessageRecord::new(message.clone(), self.now(), origin, self.generation);
            if let MessageOrigin::Task(id) = origin
                && let Some(task) = lock(&self.book).tasks.get_mut(&id)
            {
                Arc::make_mut(&mut task.produced).push(record.debug.clone());
            }
            let held = self.rules.borrow().holds_unnamed(&message);
            let spawn = Spawn::Update {
                message: record.debug.clone(),
            };
            self.watch.context().set_message(&record.debug);
            self.observe(|observer| observer.message(&record));
            self.messages.push(record);
            let task = {
                let _enter = Self::enter(&self.tokio);
                crate::watchdog::app_call("update", || {
                    self.program.update(&mut self.state, message)
                })
            };
            self.spawn_task(task, spawn, held);
        }
        self.resubscribe();
        self.refresh_windows();
        self.dirty = true;
        true
    }

    /// Spawns a task's stream, instrumented, on the harness runtime.
    pub(crate) fn spawn_task(&mut self, task: Task<P::Message>, spawn: Spawn, held: bool) {
        let Some(stream) = iced_runtime::task::into_stream(task) else {
            return;
        };
        let mut record = TaskRecord::new(spawn, self.now());
        record.held = held;
        if held {
            record.state = TaskState::Held;
        }
        let id = lock(&self.book).insert(record);
        let instrumented = Instrumented::new(stream, id, self.book.clone(), self.executor.hub());
        let future = instrumented
            .map(move |action| {
                Ok(Envelope {
                    origin: Origin::Task(id),
                    action,
                })
            })
            .forward(self.sender.clone())
            .map(|_| ());
        self.executor.spawn_task(future, id);
    }

    pub(crate) fn resubscribe(&mut self) {
        let subscription = {
            let _enter = Self::enter(&self.tokio);
            self.program.subscription(&self.state)
        };
        let recipes = subscription::into_recipes(subscription.map(Envelope::subscription));
        self.subscriptions.track(recipes);
    }

    /// Re-reads every window's title, theme and scale factor, as winit does after an update.
    pub(crate) fn refresh_windows(&mut self) {
        let ids: Vec<window::Id> = self.surfaces.keys().copied().collect();
        for id in ids {
            let title = self.program.title(&self.state, id);
            let theme = self
                .program
                .theme(&self.state, id)
                .unwrap_or_else(|| <P::Theme as Base>::default(self.system_theme));
            let program_scale = self.program.scale_factor(&self.state, id);
            let Some(window) = self.set.windows.get_mut(&id) else {
                continue;
            };
            window.info.title = title;
            window.info.theme_mode = theme.mode();
            let effective = ScaleFactor::new(window.system_scale.get() * program_scale)
                .unwrap_or(window.system_scale);
            if effective != window.info.scale_factor {
                window.info.scale_factor = effective;
                self.input
                    .entry(id)
                    .or_default()
                    .push(Event::Window(window::Event::Rescaled(effective.get())));
            }
            if let Some(surface) = self.surfaces.get_mut(&id) {
                surface.theme = theme;
            }
        }
    }

    pub(crate) fn apply_effects(&mut self, effects: Vec<Effect>) {
        for effect in effects {
            match effect {
                Effect::Event(id, event) => {
                    self.input.entry(id).or_default().push(Event::Window(event));
                }
                Effect::Broadcast(id, event) => {
                    if let Some(surface) = self.surfaces.remove(&id) {
                        self.keep_renderer(surface);
                    }
                    self.input.remove(&id);
                    self.subscriptions
                        .broadcast(subscription::Event::Interaction {
                            window: id,
                            event: Event::Window(event),
                            status: event::Status::Ignored,
                        });
                }
                Effect::Exit => self.exited = true,
            }
        }
        self.dirty = true;
    }

    /// Hands a closed window's renderer on to the next window this thread opens.
    pub(crate) fn keep_renderer(&self, surface: Surface<P>) {
        super::renderers::keep(
            surface.renderer,
            self.settings.default_font,
            self.settings.default_text_size,
        );
    }

    /// Opens a window: a renderer of its own, `Opened`, then focus.
    pub(crate) fn open_window(&mut self, id: window::Id, settings: window::Settings) -> Result {
        let size = self
            .size_override
            .take()
            .unwrap_or(Logical(Size::from(settings.size)));
        let font = self.settings.default_font;
        let text_size = self.settings.default_text_size;
        let tokio = self.tokio.as_ref().ok_or(HarnessError::Exited)?;
        let renderer = match super::renderers::take::<P::Renderer>(font, text_size) {
            Some(renderer) => renderer,
            None => tokio
                .block_on(<P::Renderer as Headless>::new(
                    font,
                    text_size,
                    Some("tiny-skia"),
                ))
                .ok_or(HarnessError::Renderer)?,
        };
        let effects = self.set.open(id, settings, size, self.system_scale);
        let theme = <P::Theme as Base>::default(self.system_theme);
        self.surfaces.insert(id, Surface::new(renderer, theme));
        self.refresh_windows();
        self.apply_effects(effects);
        Ok(())
    }

    /// Performs one action from a task or subscription.
    fn perform(&mut self, envelope: Envelope<P::Message>) -> Result {
        let task = match envelope.origin {
            Origin::Task(id) => Some(id),
            Origin::Subscription => None,
        };
        match envelope.action {
            Action::Output(message) => {
                let origin = task.map_or(MessageOrigin::Subscription, MessageOrigin::Task);
                self.queue.push_back((message, origin));
            }
            Action::LoadFont { bytes, channel } => {
                crate::snapshot::fonts::load_program_font(bytes)?;
                let _ = channel.send(Ok(()));
            }
            Action::Widget(operation) => self.operate_all(operation, None),
            Action::Clipboard(iced_runtime::clipboard::Action::Read { target, channel }) => {
                let _ = channel.send(self.clipboard.read_kind(target));
            }
            Action::Clipboard(iced_runtime::clipboard::Action::Write { target, contents }) => {
                let writer = task.map_or(Writer::Test, Writer::Task);
                let now = self.now();
                self.clipboard.attribute(writer, now);
                self.clipboard.write_kind(target, contents);
            }
            Action::Window(action) => self.perform_window(action)?,
            Action::System(action) => self.perform_system(action),
            Action::Image(iced_runtime::image::Action::Allocate(handle, sender)) => {
                use iced_core::Renderer as _;
                if let Some(surface) = self.surfaces.values_mut().next() {
                    surface.renderer.allocate_image(&handle, move |allocation| {
                        let _ = sender.send(allocation);
                    });
                }
            }
            Action::Reload => self.dirty = true,
            Action::Exit => self.exited = true,
        }
        Ok(())
    }

    fn perform_system(&mut self, action: iced_runtime::system::Action) {
        use iced_runtime::system::{Action as System, Information};
        match action {
            System::GetInformation(sender) => {
                let _ = sender.send(Information {
                    system_name: Some("icedwright".to_owned()),
                    system_kernel: None,
                    system_version: None,
                    system_short_version: None,
                    cpu_brand: String::new(),
                    cpu_cores: None,
                    memory_total: 0,
                    memory_used: None,
                    graphics_backend: "tiny-skia".to_owned(),
                    graphics_adapter: String::new(),
                });
            }
            System::GetTheme(sender) => {
                let _ = sender.send(self.system_theme);
            }
            System::NotifyTheme(mode) => self.change_system_theme(mode),
        }
    }

    fn change_system_theme(&mut self, mode: theme::Mode) {
        if mode == self.system_theme {
            return;
        }
        self.system_theme = mode;
        self.subscriptions
            .broadcast(subscription::Event::SystemThemeChanged(mode));
        self.refresh_windows();
        self.dirty = true;
    }

    fn perform_window(&mut self, action: iced_runtime::window::Action) -> Result {
        use iced_runtime::window::Action as Window;
        match action {
            Window::Open(id, settings, sender) => {
                self.open_window(id, settings)?;
                let _ = sender.send(id);
            }
            Window::Run(..) => self.diagnose(
                Severity::Warning,
                DiagnosticKind::Unsupported {
                    action: "window::run",
                },
            ),
            Window::Screenshot(id, sender) => {
                let screenshot = self.screenshot(id)?;
                let _ = sender.send(screenshot);
            }
            Window::RedrawAll | Window::RelayoutAll => self.dirty = true,
            other => {
                if let Some(effects) = self.set.apply(other) {
                    self.apply_effects(effects);
                }
            }
        }
        Ok(())
    }

    /// Runs an operation on every window's interface, or one window's, in `window::Id` order,
    /// following `Outcome::Chain`.
    fn operate_all(&mut self, operation: Box<dyn Operation>, only: Option<window::Id>) {
        let ids: Vec<window::Id> = self
            .surfaces
            .keys()
            .copied()
            .filter(|id| only.is_none_or(|only| only == *id))
            .collect();
        let mut current = Some(operation);
        while let Some(mut operation) = current.take() {
            for id in &ids {
                let Ok(size) = self.layout_size(*id) else {
                    continue;
                };
                let Self {
                    program,
                    state,
                    surfaces,
                    tokio,
                    ..
                } = self;
                let Some(surface) = surfaces.get_mut(id) else {
                    continue;
                };
                let _enter = Self::enter(tokio);
                with_ui(
                    program,
                    state,
                    *id,
                    size,
                    &mut surface.cache,
                    &mut surface.renderer,
                    |ui, renderer| ui.operate(renderer, operation.as_mut()),
                );
            }
            if let operation::Outcome::Chain(next) = operation.finish() {
                current = Some(next);
            }
        }
        self.dirty = true;
    }

    /// Runs a widget operation on one window and returns its outcome, then settles.
    #[track_caller]
    pub fn operate<T: Send + 'static>(
        &mut self,
        window: window::Id,
        operation: impl Operation<T> + 'static,
    ) -> Result<Option<T>> {
        self.check_live()?;
        self.set.get(window)?;
        let slot = Arc::new(std::sync::Mutex::new(None));
        let sink = slot.clone();
        let mapped = operation::map(operation, move |value| {
            *lock(&sink) = Some(value);
        });
        self.operate_all(Box::new(mapped), Some(window));
        self.run_until_settled()?;
        Ok(lock(&slot).take())
    }

    /// Applies a message as if a widget had produced it, then settles.
    #[track_caller]
    pub fn dispatch(&mut self, message: P::Message) -> Result {
        let debug = format!("{message:?}");
        self.step(
            || icedwright_trace::StepKind::Action {
                action: format!("dispatch {debug}"),
                locator: None,
                resolved: None,
                point: None,
                input: None,
            },
            |h| {
                h.check_live()?;
                h.queue.push_back((message, MessageOrigin::Test));
                h.run_until_settled()
            },
        )
    }

    /// Sends events to the focused window, then settles.
    #[track_caller]
    pub fn send(&mut self, events: &[Event]) -> Result<Vec<event::Status>> {
        let window = self.focused().ok_or(HarnessError::NoWindow)?;
        self.send_to(window, events)
    }

    /// Sends events to one window, broadcasts them to subscriptions, then settles.
    #[track_caller]
    pub fn send_to(&mut self, window: window::Id, events: &[Event]) -> Result<Vec<event::Status>> {
        self.step(
            || icedwright_trace::StepKind::Action {
                action: "send".to_owned(),
                locator: None,
                resolved: None,
                point: None,
                input: None,
            },
            |h| {
                h.check_live()?;
                let (statuses, _) = h.deliver_input(window, events.to_vec(), true, false)?;
                h.run_until_settled()?;
                Ok(statuses)
            },
        )
    }

    /// Sends events to one window's widgets only, without broadcasting them, then settles.
    pub fn send_to_widgets(&mut self, window: window::Id, events: &[Event]) -> Result {
        self.check_live()?;
        let _ = self.deliver_input(window, events.to_vec(), false, false)?;
        self.run_until_settled()
    }

    /// Sends events to one window and collects the tree in the same interface that handled
    /// them, before its cache is kept, so the probe root's cursor readings are this event's.
    /// Settles afterwards. For actions that need to know which layer took the pointer.
    pub fn send_probed(&mut self, window: window::Id, events: &[Event]) -> Result<Probed> {
        self.check_live()?;
        let (statuses, raw) = self.deliver_input(window, events.to_vec(), true, true)?;
        let (raw, cursors) = raw.unwrap_or_else(|| {
            (
                RawTree {
                    windows: Vec::new(),
                },
                LayerCursors::new(),
            )
        });
        let tree = Arc::new(icedwright_semantics::infer(&raw));
        self.run_until_settled()?;
        Ok(Probed {
            statuses,
            tree,
            cursors,
        })
    }

    /// The layers' cursor readings now: what each layer was handed for the last mouse event
    /// in this interface instance, which is none, since the interface is rebuilt. Use
    /// [`send_probed`](Self::send_probed) for the readings of an event.
    pub fn layer_cursors(&mut self, window: window::Id) -> Result<LayerCursors> {
        let size = self.layout_size(window)?;
        let Self {
            program,
            state,
            surfaces,
            tokio,
            ..
        } = self;
        let surface = surfaces
            .get_mut(&window)
            .ok_or(HarnessError::NoSuchWindow(window))?;
        let _enter = Self::enter(tokio);
        let readings = with_ui(
            program,
            state,
            window,
            size,
            &mut surface.cache,
            &mut surface.renderer,
            |ui, renderer| {
                let mut readings = CursorReadings::default();
                ui.operate(renderer, &mut readings);
                readings
            },
        );
        Ok(readings.into_layers())
    }

    /// The tree of the generation before the current one, for stability checks, if one was
    /// collected.
    #[must_use]
    pub fn previous_tree(&self) -> Option<Arc<SemanticTree>> {
        self.previous_tree.clone()
    }

    /// Delivers window events, such as file drops, to a window, then settles.
    pub(crate) fn window_events(&mut self, id: window::Id, events: Vec<window::Event>) -> Result {
        self.check_live()?;
        self.set.get(id)?;
        let events = events.into_iter().map(Event::Window).collect();
        let _ = self.deliver_input(id, events, true, false)?;
        self.run_until_settled()
    }

    pub(crate) fn window_action(&mut self, action: iced_runtime::window::Action) -> Result {
        self.check_live()?;
        self.perform_window(action)?;
        self.run_until_settled()
    }

    pub(crate) fn resize_window(
        &mut self,
        id: window::Id,
        size: Logical<Size>,
        force: bool,
    ) -> Result {
        self.check_live()?;
        let effects = self.set.resize(id, size, force)?;
        self.apply_effects(effects);
        self.run_until_settled()
    }

    pub(crate) fn rescale_window(&mut self, id: window::Id, factor: ScaleFactor) -> Result {
        self.check_live()?;
        let program_scale = self.program.scale_factor(&self.state, id);
        let effects = self.set.rescale(id, factor, program_scale)?;
        self.apply_effects(effects);
        self.run_until_settled()
    }

    /// Presses the window's close button: closes it if its settings say so, otherwise sends
    /// `CloseRequested` for the app to handle.
    pub(crate) fn request_close(&mut self, id: window::Id) -> Result {
        self.check_live()?;
        let close = self.set.get(id)?.info.settings.exit_on_close_request;
        if close {
            let effects = self.set.close(id)?;
            self.apply_effects(effects);
        } else {
            self.input
                .entry(id)
                .or_default()
                .push(Event::Window(window::Event::CloseRequested));
        }
        self.run_until_settled()
    }

    /// Changes the system theme, broadcasting the change, then settles.
    pub fn set_system_theme(&mut self, mode: theme::Mode) -> Result {
        self.check_live()?;
        self.change_system_theme(mode);
        self.run_until_settled()
    }

    pub(crate) fn release_unnamed(&mut self, id: UntypedTaskId) -> Result {
        let mut book = lock(&self.book);
        let record = book
            .tasks
            .get_mut(&id)
            .ok_or(HarnessError::UnknownTask(id))?;
        if record.state != TaskState::Held {
            return Err(HarnessError::TaskGone {
                task: id,
                state: record.state,
            }
            .into());
        }
        record.held = false;
        record.state = TaskState::Pending;
        if let Some(waker) = record.waker.take() {
            waker.wake();
        }
        Ok(())
    }

    /// Aborts a task, or the unnamed task a named one runs inside, and queues `message` in
    /// its place if one is given.
    pub(crate) fn cancel_task(&mut self, id: UntypedTaskId, message: Option<P::Message>) -> Result {
        let owner = self
            .task_infos()
            .into_iter()
            .find(|info| info.id() == id)
            .ok_or(HarnessError::UnknownTask(id))?;
        if !matches!(owner.state(), TaskState::Pending | TaskState::Held) {
            return Err(HarnessError::TaskGone {
                task: id,
                state: owner.state(),
            }
            .into());
        }
        let target = owner.parent().unwrap_or(id);
        {
            let mut book = lock(&self.book);
            let record = book
                .tasks
                .get_mut(&target)
                .ok_or(HarnessError::UnknownTask(target))?;
            record.state = TaskState::Aborted;
            record.replaced = message.is_some();
            if let Some(abort) = record.abort.take() {
                abort.abort();
            }
        }
        if let Some(message) = message {
            self.queue.push_back((message, MessageOrigin::Task(target)));
        }
        Ok(())
    }

    /// The tree of every window, collected once per generation.
    pub fn tree(&mut self) -> Result<Arc<SemanticTree>> {
        self.collect_tree(None)
    }

    /// One window's tree.
    pub fn tree_of(&mut self, window: window::Id) -> Result<Arc<SemanticTree>> {
        self.set.get(window)?;
        self.collect_tree(Some(window))
    }

    /// What the probe recorded in every window, before inference: the tree a live app's
    /// endpoint sends, for in-process connections that speak the remote protocol.
    pub fn raw_tree(&mut self) -> Result<RawTree> {
        self.check_live()?;
        self.record_raw(None)
    }

    fn collect_tree(&mut self, only: Option<window::Id>) -> Result<Arc<SemanticTree>> {
        if let Some((generation, window, tree)) = &self.trees
            && *generation == self.generation
            && *window == only
        {
            return Ok(tree.clone());
        }
        let raw = self.record_raw(only)?;
        let tree = Arc::new(icedwright_semantics::infer(&raw));
        if only.is_none()
            && let Some((generation, None, old)) = self.trees.take()
            && generation != self.generation
        {
            self.previous_tree = Some(old);
        }
        self.trees = Some((self.generation, only, tree.clone()));
        Ok(tree)
    }

    fn record_raw(&mut self, only: Option<window::Id>) -> Result<RawTree> {
        let ids: Vec<window::Id> = self
            .surfaces
            .keys()
            .copied()
            .filter(|id| only.is_none_or(|only| only == *id))
            .collect();
        let mut raw = RawTree {
            windows: Vec::new(),
        };
        for id in ids {
            let size = self.layout_size(id)?;
            let info = self.raw_info(id)?;
            let Self {
                program,
                state,
                surfaces,
                tokio,
                ..
            } = self;
            let Some(surface) = surfaces.get_mut(&id) else {
                continue;
            };
            let _enter = Self::enter(tokio);
            let recorded = with_ui(
                program,
                state,
                id,
                size,
                &mut surface.cache,
                &mut surface.renderer,
                |ui, renderer| icedwright_semantics::record(ui, renderer, info),
            );
            raw.windows.extend(recorded.windows);
        }
        Ok(raw)
    }

    /// After a settled turn, moves the pointer off any tooltip trigger whose overlay is not
    /// open, so a delayed tooltip can never open on real time. Returns whether it did.
    fn leave_delayed_tooltips(&mut self) -> Result<bool> {
        let resting: Vec<(window::Id, iced_core::Point)> = self
            .surfaces
            .iter()
            .filter_map(|(id, surface)| match surface.cursor {
                mouse::Cursor::Available(point) => Some((*id, point)),
                _ => None,
            })
            .collect();
        let mut left = false;
        for (id, point) in resting {
            let tree = self.tree_of(id)?;
            let window = WindowId(self.set.get(id)?.ordinal);
            if !delayed_tooltip_under(&tree, window, Point::new(point.x, point.y)) {
                continue;
            }
            if let Some(surface) = self.surfaces.get_mut(&id) {
                surface.deadlines.tooltip_leaves =
                    surface.deadlines.tooltip_leaves.saturating_add(1);
            }
            self.input
                .entry(id)
                .or_default()
                .push(Event::Mouse(mouse::Event::CursorLeft));
            self.diagnose(Severity::Note, DiagnosticKind::TooltipLeft { window: id });
            left = true;
        }
        Ok(left)
    }

    /// Advances virtual time by `by`, firing every timer and frame on the way at its instant.
    #[track_caller]
    pub fn advance(&mut self, by: impl Into<VirtualDuration>) -> Result {
        let by = by.into();
        self.step(
            || icedwright_trace::StepKind::Advance { by },
            |h| {
                let target = h.now() + by;
                h.advance_to_inner(target)
            },
        )
    }

    /// Advances virtual time to `at`.
    #[track_caller]
    pub fn advance_to(&mut self, at: VirtualInstant) -> Result {
        let by = at.duration_since(self.now());
        self.step(
            || icedwright_trace::StepKind::Advance { by },
            |h| h.advance_to_inner(at),
        )
    }

    /// Unlike [`Harness::advance_until`], this never blocks on a declared external source at
    /// the target: an explicit advance hands no deliveries over.
    fn advance_to_inner(&mut self, at: VirtualInstant) -> Result {
        let at = at.min(VirtualClock::horizon());
        loop {
            self.run_until_settled()?;
            if self.exited || self.now() >= at {
                return Ok(());
            }
            let _quiet = self.wait_once(at)?;
        }
    }

    /// Advances to the next frame boundary and delivers a frame to every window. Traced as an
    /// advance.
    #[track_caller]
    pub fn next_frame(&mut self) -> Result {
        let by = crate::time::next_frame_boundary(self.now(), self.frame_interval)
            .duration_since(self.now());
        self.step(
            || icedwright_trace::StepKind::Advance { by },
            Self::next_frame_inner,
        )
    }

    /// [`Harness::next_frame`] inside an action or wait that is already the step.
    pub(crate) fn next_frame_inner(&mut self) -> Result {
        let target = crate::time::next_frame_boundary(self.now(), self.frame_interval);
        self.advance_to_inner(target)?;
        if self.broadcast_at != Some(self.now()) {
            self.dirty = true;
        }
        self.run_until_settled()
    }

    /// Settles, then checks `condition` after every settle, moving virtual time only when
    /// nothing is runnable, until it holds or `deadline` passes. Virtual time moves the same
    /// way whether or not external sources are declared, so the app's own timers fire on the
    /// way. At the deadline, while a declared source is live, it blocks on the source with
    /// virtual time standing still, until the condition holds or the fixed real-time ceiling
    /// counted from the start of the wait.
    pub fn advance_until(
        &mut self,
        deadline: VirtualInstant,
        mut condition: impl FnMut(&mut Self) -> bool,
    ) -> Result<Waited<VirtualInstant>> {
        let deadline = deadline.min(VirtualClock::horizon());
        let began = self.hang.now();
        let mut external = Vec::new();
        loop {
            self.run_until_settled()?;
            let evaluated = self.now();
            if condition(self) {
                return Ok(Waited {
                    at: evaluated,
                    idle_since: None,
                    external,
                    ceiling_reached: false,
                });
            }
            let idle = Waited {
                at: evaluated,
                idle_since: Some(self.last_work_at),
                external: external.clone(),
                ceiling_reached: false,
            };
            if self.exited {
                return Ok(idle);
            }
            if evaluated < deadline {
                let _quiet = self.wait_once(deadline)?;
                continue;
            }
            if !self.external_live() {
                return Ok(idle);
            }
            self.note_sources(&mut external);
            if matches!(self.wait_for_external_since(began)?, ExternalWait::NoneLive) {
                return Ok(idle);
            }
        }
    }

    /// One wait, for `icedwright_check::Driver`: settles, then waits until something can
    /// change or `deadline` passes, on virtual time, whether or not external sources are
    /// declared. `external` lists the declared sources still live when it returns, which
    /// [`Harness::wait_external`] can then block on.
    pub fn wait(&mut self, deadline: VirtualInstant) -> Result<Waited<VirtualInstant>> {
        let deadline = deadline.min(VirtualClock::horizon());
        self.run_until_settled()?;
        let work_before = self.last_work_at;
        let steps_before = self.generation;
        // A widget timer that changed nothing, such as a caret blink, falls at an instant
        // taken from the real clock, so it must not end the wait or the attempt count would
        // depend on real time. An app timer due at the same instant runs in the settle after
        // it, and that work ends the wait as it would at any other instant.
        while !self.exited && self.now() < deadline {
            let before = (self.last_work_at, self.generation);
            let quiet = self.wait_once(deadline)?;
            self.run_until_settled()?;
            if !quiet || (self.last_work_at, self.generation) != before {
                break;
            }
        }
        let idle = self.last_work_at == work_before && self.generation == steps_before;
        let mut external = Vec::new();
        if self.external_live() {
            self.note_sources(&mut external);
        }
        Ok(Waited {
            at: self.now(),
            idle_since: idle.then_some(work_before),
            external,
            ceiling_reached: false,
        })
    }

    /// For `icedwright_check::Driver`: blocks on the declared external sources with virtual
    /// time standing still, until one delivers or ends, then settles. At the fixed ceiling
    /// counted from `began` it returns with `ceiling_reached` instead of failing. `external`
    /// is empty when no declared source was live.
    pub fn wait_external(&mut self, began: std::time::Instant) -> Result<Waited<VirtualInstant>> {
        self.run_until_settled()?;
        let mut external = Vec::new();
        if !self.external_live() {
            return Ok(Waited {
                at: self.now(),
                idle_since: Some(self.last_work_at),
                external,
                ceiling_reached: false,
            });
        }
        self.note_sources(&mut external);
        let ceiling_reached = match self.wait_for_external_since(began) {
            Ok(_) => false,
            Err(crate::Error::Harness(HarnessError::Hung {
                cause: HangCause::ExternalSources { .. },
                ..
            })) => true,
            Err(error) => return Err(error),
        };
        self.run_until_settled()?;
        Ok(Waited {
            at: self.now(),
            idle_since: None,
            external,
            ceiling_reached,
        })
    }

    fn note_sources(&self, external: &mut Vec<String>) {
        for source in self.declared_sources() {
            if !external.contains(&source) {
                external.push(source);
            }
        }
    }

    /// The real clock the hang detector and the external-source ceiling read.
    #[must_use]
    pub fn real_now(&self) -> std::time::Instant {
        self.hang.now()
    }

    /// Moves time forward to the next thing that can happen, or to `deadline`, delivering a
    /// frame or widget timer that falls due; the app's tokio timers fire on the way. Returns
    /// whether the only thing that happened was a widget timer that produced no message and
    /// changed no layout.
    fn wait_once(&mut self, deadline: VirtualInstant) -> Result<bool> {
        {
            let wake = self.next_wake_up().filter(|wake| wake.at <= deadline);
            let target = wake.map_or(deadline, |wake| wake.at);
            let woke = self.sleep_until(target)?;
            if woke || self.now() < target {
                return Ok(false);
            }
            let Some(wake) = wake else {
                return Ok(false);
            };
            match wake.kind {
                WakeKind::Frame => {
                    let ids: Vec<window::Id> = self
                        .surfaces
                        .iter()
                        .filter(|(_, s)| s.redraw.frame || s.redraw.real)
                        .map(|(id, _)| *id)
                        .collect();
                    for id in ids {
                        self.deliver_redraw(id, true)?;
                    }
                    self.broadcast_at = Some(self.now());
                    self.generation += 1;
                    Ok(false)
                }
                WakeKind::WidgetTimer(id) => {
                    // The timer's instant can come from the real clock, so it must not stand
                    // in for a frame the window is already waiting for.
                    let waiting = self
                        .surfaces
                        .get(&id)
                        .map(|surface| (surface.redraw.frame, surface.redraw.real));
                    let changed = self.deliver_redraw(id, false)?;
                    if let (Some((frame, real)), Some(surface)) =
                        (waiting, self.surfaces.get_mut(&id))
                    {
                        surface.redraw.frame |= frame;
                        surface.redraw.real |= real;
                    }
                    if changed {
                        self.generation += 1;
                    }
                    Ok(!changed)
                }
            }
        }
    }

    /// Waits on the paused clock until `target` or until an instrumented task is polled,
    /// whichever comes first. Returns whether a task ran.
    #[expect(
        clippy::disallowed_methods,
        reason = "sleeps on the harness's paused clock, which tokio advances only when idle"
    )]
    fn sleep_until(&mut self, target: VirtualInstant) -> Result<bool> {
        let tokio = self.tokio.as_ref().ok_or(HarnessError::Exited)?;
        let deadline = self.clock.to_tokio(target);
        let activity = self.activity.clone();
        let polls = lock(&self.book).polls;
        tokio.block_on(async move {
            tokio::select! {
                biased;
                () = activity.notified() => {}
                () = tokio::time::sleep_until(deadline) => {}
            }
        });
        Ok(lock(&self.book).polls != polls)
    }

    /// `advance_until` with the default timeout, returning whether the condition held.
    pub(crate) fn wait_for(
        &mut self,
        timeout: VirtualDuration,
        mut condition: impl FnMut(&mut Self) -> bool,
    ) -> Result<bool> {
        let deadline = self.now() + timeout;
        let mut held = false;
        let _ = self.advance_until(deadline, |h| {
            held = condition(h);
            held
        })?;
        Ok(held)
    }

    /// Advances virtual time until a window matching `matches` is open.
    pub fn wait_for_window(
        &mut self,
        mut matches: impl FnMut(&WindowInfo) -> bool,
    ) -> Result<window::Id> {
        let mut found = None;
        let timeout = self.default_timeout;
        let _ = self.wait_for(timeout, |h| {
            found = h
                .set
                .windows
                .values()
                .find(|state| matches(&state.info))
                .map(|state| state.info.id);
            found.is_some()
        })?;
        found.ok_or_else(|| {
            HarnessError::NoMatchingWindow {
                timeout,
                open: self
                    .set
                    .windows
                    .values()
                    .map(|state| state.info.title.clone())
                    .collect(),
            }
            .into()
        })
    }

    /// The declared external sources, by name.
    pub(crate) fn declared_sources(&self) -> Vec<String> {
        self.external_sources
            .iter()
            .map(ToString::to_string)
            .collect()
    }

    /// Whether a declared source could still deliver: a declared subscription source with a
    /// live subscription, or a declared named task still running.
    fn external_live(&self) -> bool {
        if !self.control.borrow().external_in_flight().is_empty() {
            return true;
        }
        self.external_sources
            .contains(&ExternalSource::Subscriptions)
            && lock(&self.book).tasks.values().any(|record| {
                *record.spawn == Spawn::Subscription
                    && matches!(record.state, TaskState::Pending | TaskState::Held)
            })
    }

    /// Blocks the test thread, with virtual time standing still, until a foreign thread wakes
    /// a declared source's task or that task ends.
    pub fn wait_for_external(&mut self) -> Result<ExternalWait> {
        let began = self.hang.now();
        self.wait_for_external_since(began)
    }

    fn wait_for_external_since(&mut self, began: std::time::Instant) -> Result<ExternalWait> {
        let sources = self.declared_sources();
        let mut seen = self.signal.generation();
        let mut foreign = self.foreign_polled;
        let mut tracked: Vec<UntypedTaskId> = self.live_external_tasks();
        let hub = self.executor.hub();
        loop {
            if let Some(task) = hub.deliver_sources() {
                return Ok(ExternalWait::Delivered(task));
            }
            if !self.external_live() {
                return Ok(tracked
                    .first()
                    .map_or(ExternalWait::NoneLive, |id| ExternalWait::Ended(*id)));
            }
            let delivered = {
                let book = lock(&self.book);
                let fresh = book.foreign.get(foreign..).unwrap_or_default().to_vec();
                foreign = book.foreign.len();
                fresh
            };
            if let Some(task) = delivered.into_iter().find(|task| self.is_declared(*task)) {
                let _ = hub.deliver_sources();
                return Ok(ExternalWait::Delivered(task));
            }
            let live = self.live_external_tasks();
            if let Some(ended) = tracked.iter().find(|id| !live.contains(id)) {
                return Ok(ExternalWait::Ended(*ended));
            }
            tracked = live;
            self.hang
                .check_ceiling("wait for external sources", began, &sources)?;
            seen = self.signal.wait_past(seen, RECHECK);
        }
    }

    fn live_external_tasks(&self) -> Vec<UntypedTaskId> {
        let mut live: Vec<UntypedTaskId> = self
            .control
            .borrow()
            .external_in_flight()
            .iter()
            .map(|info| info.id())
            .collect();
        if self
            .external_sources
            .contains(&ExternalSource::Subscriptions)
        {
            live.extend(lock(&self.book).tasks.iter().filter_map(|(id, record)| {
                (*record.spawn == Spawn::Subscription && record.state == TaskState::Pending)
                    .then_some(*id)
            }));
        }
        live
    }

    /// Whether a foreign wake of `task` counts as a declared source delivering.
    fn is_declared(&self, task: UntypedTaskId) -> bool {
        let control = self.control.borrow();
        if control
            .external_in_flight()
            .iter()
            .any(|info| info.parent() == Some(task) || info.id() == task)
        {
            return true;
        }
        self.external_sources
            .contains(&ExternalSource::Subscriptions)
            && lock(&self.book)
                .tasks
                .get(&task)
                .is_some_and(|record| *record.spawn == Spawn::Subscription)
    }
}
