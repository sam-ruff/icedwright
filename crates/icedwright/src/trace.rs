//! Recording every step a test takes, and writing it through `icedwright-trace` when the test
//! fails, or always under `ICEDWRIGHT_TRACE=always`.
//!
//! Steps are kept as plain values while the test runs and handed to a `TraceWriter` only
//! when the trace is written, so a passing test never pays for PNG encoding.

use std::collections::BTreeMap;
use std::panic::Location;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use icedwright_semantics::SemanticTree;
use icedwright_semantics::yaml::{self, YamlOptions};
use icedwright_trace::{
    BootInstant, FramePolicy, Png, RawSubscriptionId, RawTaskId, RawWindowId, RealSpan,
    SourceLocation, StepKind, StepOutcome, TraceConfig, TraceMessage, TraceMeta, TraceMode,
    TraceOrigin, TraceStart, TraceWriter, WindowMeta,
};
use icedwright_types::units::Logical;
use icedwright_types::{Frame, VirtualDuration};

use crate::error::{HarnessError, Result};
use crate::harness::{Harness, TestProgram};
use crate::headed::{Headed, HeadedLink, HeadedSession, Hello};
use crate::messages::MessageOrigin;

/// A message as the trace keeps it.
#[derive(Debug)]
struct Message {
    at: VirtualDuration,
    debug: String,
    origin: MessageOrigin,
}

/// A step as the trace keeps it until it is written.
#[derive(Debug)]
struct Pending {
    kind: StepKind,
    location: SourceLocation,
    start: VirtualDuration,
    end: VirtualDuration,
    messages: Vec<Message>,
    tree: Option<String>,
    frame: Option<Arc<Frame>>,
    outcome: StepOutcome,
    real: RealSpan,
}

/// One test's trace while it runs.
#[derive(Debug)]
pub(crate) struct TraceRecorder {
    config: TraceConfig,
    path: PathBuf,
    real_start: Instant,
    boot: Option<BootInstant>,
    boot_tree: String,
    boot_frame: Option<Arc<Frame>>,
    windows: Vec<(u64, Logical<icedwright_types::Size>)>,
    scale: icedwright_types::ScaleFactor,
    steps: Vec<Pending>,
    last_frame: Option<Arc<Frame>>,
    last_failure: Option<String>,
    widget_ids: BTreeMap<usize, usize>,
    /// Output directories whose paths failure messages may name.
    out_roots: Vec<PathBuf>,
}

/// The YAML of every window in a tree, one after another, with bounds and ids so a viewer can
/// outline nodes. Unique widget ids are renumbered in the order this trace first sees them.
fn tree_yaml(tree: &SemanticTree, widget_ids: &mut BTreeMap<usize, usize>) -> String {
    let mut tree = tree.clone();
    tree.renumber_widget_ids(|raw| {
        let next = widget_ids.len();
        *widget_ids.entry(raw).or_insert(next)
    });
    let options = YamlOptions {
        include_bounds: true,
        include_ids: true,
        ..YamlOptions::default()
    };
    tree.roots()
        .iter()
        .map(|root| yaml::write(&tree, *root, &options))
        .collect::<Vec<_>>()
        .join("\n")
}

/// What a stored failure message calls the output directory, so a trace reads the same
/// whichever directory a run wrote to.
pub(crate) const OUT_PLACEHOLDER: &str = "$ICEDWRIGHT_OUT_DIR";

/// `message` with every path under one of `roots` written relative to [`OUT_PLACEHOLDER`].
/// Longer roots are replaced first, so a root nested in another keeps its full length.
pub(crate) fn stable_message(message: &str, roots: &[PathBuf]) -> String {
    let mut roots: Vec<String> = roots
        .iter()
        .map(|root| root.to_string_lossy().trim_end_matches('/').to_owned())
        .filter(|root| !root.is_empty())
        .collect();
    roots.sort_by_key(|root| std::cmp::Reverse(root.len()));
    roots.dedup();
    roots.iter().fold(message.to_owned(), |text, root| {
        text.replace(root.as_str(), OUT_PLACEHOLDER)
    })
}

/// A relative output directory under `target/` names the target directory the test binary
/// was built into, wherever cargo runs it from: `target/icedwright` becomes
/// `<target dir>/icedwright`, which honours `CARGO_TARGET_DIR`.
pub(crate) fn resolve_out_dir(dir: &Path, exe: Option<&Path>) -> PathBuf {
    let Ok(under_target) = dir.strip_prefix("target") else {
        return dir.to_path_buf();
    };
    let target = exe
        .and_then(Path::parent)
        .filter(|deps| deps.ends_with("deps"))
        .and_then(Path::parent)
        .and_then(Path::parent);
    match target {
        Some(target) => target.join(under_target),
        None => dir.to_path_buf(),
    }
}

/// Where a test's trace goes: libtest names each test's thread after its path.
fn trace_path(config: &TraceConfig, trace_dir: Option<PathBuf>) -> PathBuf {
    let exe = std::env::current_exe().ok();
    let config = &config
        .clone()
        .out_dir(resolve_out_dir(config.output_dir(), exe.as_deref()));
    let crate_name = std::env::var("CARGO_PKG_NAME").unwrap_or_else(|_| "unknown".to_owned());
    let thread = std::thread::current();
    let test = thread.name().unwrap_or("main").to_owned();
    let (module, name) = match test.rsplit_once("::") {
        Some((module, name)) => (format!("{crate_name}::{module}"), name.to_owned()),
        None => (crate_name, test),
    };
    match trace_dir {
        Some(dir) => {
            let mut path = dir;
            module.split("::").for_each(|part| path.push(part));
            path.push(format!("{name}.iwtrace"));
            path
        }
        None => config.trace_path(&module, &name),
    }
}

fn png(frame: Option<&Arc<Frame>>) -> Option<Png> {
    frame.and_then(|frame| Png::encode(frame).ok())
}

impl TraceRecorder {
    /// Starts a trace from what the app shows at boot, or nothing when tracing is off.
    pub(crate) fn start<P: TestProgram>(
        harness: &mut Harness<P>,
        config: &TraceConfig,
    ) -> Option<Self> {
        if config.trace_mode() == TraceMode::Off {
            return None;
        }
        let trace_dir = crate::config::EnvOverrides::from_env()
            .ok()
            .and_then(|env| env.trace_dir.clone());
        let exe = std::env::current_exe().ok();
        let mut out_roots = vec![resolve_out_dir(config.output_dir(), exe.as_deref())];
        out_roots.extend(trace_dir.clone());
        out_roots.extend(
            crate::snapshot::SnapshotEnv::from_vars(
                |name| std::env::var(name).ok(),
                exe.as_deref(),
                None,
            )
            .ok()
            .map(|env| env.out_dir),
        );
        let mut widget_ids = BTreeMap::new();
        let boot_tree = harness
            .tree()
            .map(|tree| tree_yaml(&tree, &mut widget_ids))
            .unwrap_or_default();
        let boot_frame = match config.trace_mode() {
            TraceMode::Always => harness.trace_frame(config.frame_policy(), true),
            _ => None,
        };
        Some(Self {
            config: config.clone(),
            path: trace_path(config, trace_dir),
            real_start: harness.hang.now(),
            boot: BootInstant::from_std(&harness.clock.epoch().into_std()),
            boot_tree,
            last_frame: boot_frame.clone(),
            boot_frame,
            windows: harness
                .set
                .windows
                .values()
                .map(|state| (state.ordinal, state.info.logical_size))
                .collect(),
            scale: harness.system_scale,
            steps: Vec::new(),
            last_failure: None,
            widget_ids,
            out_roots,
        })
    }

    /// Where the trace will be written.
    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    /// Whether the trace will be written: a test passed if it is not panicking and its last
    /// step did not fail.
    pub(crate) fn will_write(&self, panicking: bool) -> bool {
        let passed = !panicking && self.last_failure.is_none();
        self.config.trace_mode().writes(passed)
    }

    /// Under `on-failure`, steps keep no frames while the test runs, so the frame after the
    /// last step is rendered when the trace is written.
    pub(crate) fn needs_final_frame(&self) -> bool {
        self.config.trace_mode() == TraceMode::OnFailure
            && self.config.frame_policy() != FramePolicy::None
    }

    pub(crate) fn set_final_frame(&mut self, frame: Option<Arc<Frame>>) {
        if let Some(last) = self.steps.last_mut() {
            last.frame = frame;
        }
    }

    pub(crate) fn frame_policy(&self) -> FramePolicy {
        self.config.frame_policy()
    }

    /// Writes the trace if the mode asks for it.
    pub(crate) fn finish(self, panicking: bool) {
        let passed = !panicking && self.last_failure.is_none();
        if !self.will_write(panicking) {
            return;
        }
        let path = self.path.clone();
        let Some(writer) = self.into_writer() else {
            return;
        };
        if let Some(parent) = path.parent()
            && std::fs::create_dir_all(parent).is_err()
        {
            return;
        }
        let Ok(mut file) = std::fs::File::create(&path) else {
            return;
        };
        if writer.write(&mut file).is_ok() && !passed {
            eprintln!("icedwright: trace written to {}", path.display());
        }
    }

    fn into_writer(self) -> Option<TraceWriter> {
        let thread = std::thread::current();
        let meta = TraceMeta {
            test: thread.name().unwrap_or("main").to_owned(),
            crate_name: std::env::var("CARGO_PKG_NAME").unwrap_or_default(),
            iced_version: "0.14".to_owned(),
            windows: Vec::new(),
            theme: None,
            scale_factor: self.scale,
            failure: self.last_failure.clone(),
        };
        let start = TraceStart {
            boot: self.boot,
            tree: self.boot_tree,
            frame: png(self.boot_frame.as_ref()),
        };
        let mut writer = TraceWriter::new(meta, &self.config, start);
        for (ordinal, size) in self.windows {
            let window = writer.ordinal(RawWindowId(ordinal));
            writer.meta_mut().windows.push(WindowMeta { window, size });
        }
        let mut previous: Option<Arc<Frame>> = self.boot_frame;
        for pending in self.steps {
            let _ = write_pending(&mut writer, pending, &mut previous);
        }
        Some(writer)
    }
}

/// Writes one recorded step. A frame is stored only when it differs from `previous`, the
/// last one stored, and its PNG is returned.
fn write_pending(
    writer: &mut TraceWriter,
    pending: Pending,
    previous: &mut Option<Arc<Frame>>,
) -> Option<Png> {
    let mut step = writer.begin_step(pending.kind, pending.location, pending.start);
    for message in pending.messages {
        let origin = match message.origin {
            MessageOrigin::Task(id) => TraceOrigin::Task(step.ordinal(RawTaskId(id.get()))),
            MessageOrigin::Subscription => {
                TraceOrigin::Subscription(step.ordinal(RawSubscriptionId(0)))
            }
            MessageOrigin::Input(_) => TraceOrigin::Widget { event: 0 },
            _ => TraceOrigin::Task(step.ordinal(RawTaskId(0))),
        };
        step.message(TraceMessage {
            at: message.at,
            debug: message.debug,
            full_len: None,
            variant: None,
            origin,
        });
    }
    if let Some(tree) = pending.tree {
        step.tree(tree);
    }
    let changed = match (&pending.frame, &*previous) {
        (Some(frame), Some(before)) => !Arc::ptr_eq(frame, before),
        (Some(_), None) => true,
        (None, _) => false,
    };
    let stored = changed.then(|| png(pending.frame.as_ref())).flatten();
    if let Some(frame) = &stored {
        step.frame(frame.clone());
    }
    if pending.frame.is_some() {
        *previous = pending.frame;
    }
    let _ = step.end(pending.outcome, pending.end, pending.real);
    stored
}

/// A headed test's stream: its own trace writer, so each step studio receives is the record a
/// trace would hold, and the link to studio.
#[derive(Debug)]
pub(crate) struct HeadedStream {
    session: HeadedSession,
    writer: TraceWriter,
    widget_ids: BTreeMap<usize, usize>,
    previous: Option<Arc<Frame>>,
    last_failure: Option<String>,
    real_start: Instant,
}

impl HeadedStream {
    pub(crate) fn pause(&mut self, next: Option<&str>) -> bool {
        self.session.pause(next)
    }
}

impl<P: TestProgram> Harness<P> {
    /// Connects headed mode once boot has settled, when the configuration asks for it.
    pub(crate) fn start_headed(
        &mut self,
        mode: Headed,
        slow_mo: Option<std::time::Duration>,
        socket: Option<PathBuf>,
        link: Option<Box<dyn HeadedLink>>,
    ) {
        if mode == Headed::Off {
            return;
        }
        let answer_within = crate::headed::answer_within(self.hang.window(), slow_mo);
        let link = match (link, socket) {
            (Some(link), _) => Some(link),
            (None, Some(socket)) => crate::headed::connect(&socket, answer_within),
            (None, None) => {
                eprintln!(
                    "icedwright: headed mode needs XDG_RUNTIME_DIR or a headed socket; running headless"
                );
                None
            }
        };
        let Some(link) = link else {
            return;
        };
        let thread = std::thread::current();
        let test = thread.name().unwrap_or("main");
        let scale = self
            .set
            .windows
            .values()
            .min_by_key(|state| state.ordinal)
            .map_or(1.0, |state| state.info.scale_factor.get());
        let hello = Hello {
            test,
            mode,
            slow_mo,
            scale,
            answer_within,
        };
        let Some(session) = HeadedSession::start(link, hello) else {
            return;
        };
        let mut widget_ids = BTreeMap::new();
        let tree = self
            .tree()
            .map(|tree| tree_yaml(&tree, &mut widget_ids))
            .unwrap_or_default();
        let meta = TraceMeta {
            test: test.to_owned(),
            crate_name: std::env::var("CARGO_PKG_NAME").unwrap_or_default(),
            iced_version: "0.14".to_owned(),
            windows: Vec::new(),
            theme: None,
            scale_factor: self.system_scale,
            failure: None,
        };
        let start = TraceStart {
            boot: BootInstant::from_std(&self.clock.epoch().into_std()),
            tree,
            frame: None,
        };
        let config = TraceConfig::new().frames(FramePolicy::EveryStep);
        self.headed = Some(HeadedStream {
            session,
            writer: TraceWriter::new(meta, &config, start),
            widget_ids,
            previous: None,
            last_failure: None,
            real_start: self.hang.now(),
        });
    }

    /// Sends a finished step and the frame after it to studio, and waits for studio to
    /// acknowledge it. The frame is drawn as a trace frame is, which changes nothing. Returns
    /// the hang when studio stalled.
    fn stream_step<T>(
        &mut self,
        kind: &StepKind,
        location: &'static Location<'static>,
        started: icedwright_types::VirtualInstant,
        first_message: usize,
        result: &Result<T>,
    ) -> Option<HarnessError> {
        self.headed.as_ref()?;
        let ended = self.now();
        let tree = self.tree().ok();
        let frame = self.trace_frame(FramePolicy::EveryStep, true);
        let real_ended = self.hang.now();
        let mut headed = self.headed.take()?;
        let outcome = match result {
            Ok(_) => {
                headed.last_failure = None;
                StepOutcome::Passed
            }
            Err(error) => {
                let message = error.to_string();
                headed.last_failure = Some(message.clone());
                StepOutcome::Failed { message }
            }
        };
        let messages = self
            .messages
            .get(first_message..)
            .unwrap_or_default()
            .iter()
            .map(|record| Message {
                at: record.at.since_boot(),
                debug: record.debug.clone(),
                origin: record.origin,
            })
            .collect();
        let real = RealSpan {
            start: std::time::Duration::ZERO,
            end: real_ended.saturating_duration_since(headed.real_start),
        };
        let pending = Pending {
            kind: kind.clone(),
            location: SourceLocation::from(location),
            start: started.since_boot(),
            end: ended.since_boot(),
            messages,
            tree: tree.map(|tree| tree_yaml(&tree, &mut headed.widget_ids)),
            frame,
            outcome,
            real,
        };
        let png = write_pending(&mut headed.writer, pending, &mut headed.previous);
        let stalled = headed.writer.last_step().cloned().and_then(|step| {
            headed
                .session
                .step(&step, png.as_ref().map(Png::as_bytes))
                .err()
        });
        if headed.session.connected() {
            self.headed = Some(headed);
        }
        if let Some(stalled) = stalled {
            return Some(HarnessError::Hung {
                step: format!("{}:{}", location.file(), location.line()),
                since_progress: stalled.after,
                cause: crate::error::HangCause::HeadedStudio,
            });
        }
        self.hang.progress();
        None
    }

    /// Tells studio the test ended.
    pub(crate) fn finish_headed(&mut self) {
        let Some(headed) = self.headed.take() else {
            return;
        };
        let failure = headed
            .last_failure
            .or_else(|| std::thread::panicking().then(|| "the test panicked".to_owned()));
        headed.session.finish(failure.as_deref());
    }
}

impl<P: TestProgram> Harness<P> {
    /// Stops recording this harness's trace, so nothing is written for it whatever the mode.
    /// Tracing never changes what the app does, so the rest of the test runs the same.
    pub fn stop_tracing(&mut self) {
        self.trace = None;
    }

    /// Whether this harness is recording a trace.
    #[must_use]
    pub fn is_tracing(&self) -> bool {
        self.trace.is_some()
    }

    /// Writes the trace, if the test's outcome asks for one.
    pub(crate) fn finish_trace(&mut self) {
        let Some(mut trace) = self.trace.take() else {
            return;
        };
        let panicking = std::thread::panicking();
        if !trace.will_write(panicking) {
            return;
        }
        if trace.needs_final_frame() {
            let frame = self.trace_frame(trace.frame_policy(), true);
            trace.set_final_frame(frame);
        }
        trace.finish(panicking);
    }

    /// A frame for the trace, when the frame policy keeps one for this kind of step.
    fn trace_frame(&mut self, policy: FramePolicy, is_action: bool) -> Option<Arc<Frame>> {
        let keep = match policy {
            FramePolicy::None => false,
            FramePolicy::EveryStep => true,
            FramePolicy::ActionsOnly => is_action,
        };
        if !keep {
            return None;
        }
        let window = self.set.windows.values().min_by_key(|s| s.ordinal)?.info.id;
        self.render_caret_hidden(window).ok().map(Arc::new)
    }

    /// Runs one public step, recording it in the trace when it is the outermost step.
    #[track_caller]
    pub(crate) fn step<T>(
        &mut self,
        kind: impl FnOnce() -> StepKind,
        run: impl FnOnce(&mut Self) -> Result<T>,
    ) -> Result<T> {
        let location = Location::caller();
        self.steps += 1;
        if self.step_depth == 0 {
            self.watch.context().set_step(location);
        }
        let recorded = self.trace.is_some() || self.headed.is_some() || !self.observers.is_empty();
        if self.step_depth > 0 || !recorded {
            self.step_depth += 1;
            let result = run(self);
            self.step_depth -= 1;
            return result;
        }
        if let Some(headed) = &mut self.headed {
            let next = format!("{}:{}", location.file(), location.line());
            if headed.pause(Some(&next)) {
                self.hang.progress();
            }
        }
        let started = self.now();
        self.observe(|observer| observer.step_started(location, started));
        let real_started = self.hang.now();
        let first_message = self.messages.len();
        self.step_depth += 1;
        let result = run(self);
        self.step_depth -= 1;
        let kind = kind();
        self.record_step(
            kind.clone(),
            location,
            started,
            real_started,
            first_message,
            &result,
        );
        let stalled = self.stream_step(&kind, location, started, first_message, &result);
        let result = match (result, stalled) {
            (Ok(_), Some(hung)) => Err(hung.into()),
            (result, _) => result,
        };
        let ended = self.now();
        let error = result.as_ref().err();
        self.observe(|observer| {
            observer.step_ended(&crate::observer::StepRecord {
                kind: &kind,
                location,
                started,
                ended,
                error,
            });
        });
        result
    }

    fn record_step<T>(
        &mut self,
        kind: StepKind,
        location: &'static Location<'static>,
        started: icedwright_types::VirtualInstant,
        real_started: Instant,
        first_message: usize,
        result: &Result<T>,
    ) {
        if self.trace.is_none() {
            return;
        }
        let ended = self.now();
        let real_ended = self.hang.now();
        let tree = self.tree().ok();
        let Some(mut trace) = self.trace.take() else {
            return;
        };
        let tree = tree.map(|tree| tree_yaml(&tree, &mut trace.widget_ids));
        let frame = if trace.config.trace_mode() != TraceMode::Always {
            None
        } else if self.traced_generation == Some(self.generation) {
            trace.last_frame.clone()
        } else {
            self.trace_frame(trace.config.frame_policy(), kind.is_action())
        };
        if frame.is_some() {
            self.traced_generation = Some(self.generation);
            trace.last_frame = frame.clone();
        }
        let outcome = match result {
            Ok(_) => {
                trace.last_failure = None;
                StepOutcome::Passed
            }
            Err(error) => {
                let message = stable_message(&error.to_string(), &trace.out_roots);
                trace.last_failure = Some(message.clone());
                StepOutcome::Failed { message }
            }
        };
        let messages = self
            .messages
            .get(first_message..)
            .unwrap_or_default()
            .iter()
            .map(|record| Message {
                at: record.at.since_boot(),
                debug: stable_message(&record.debug, &trace.out_roots),
                origin: record.origin,
            })
            .collect();
        trace.steps.push(Pending {
            kind,
            location: SourceLocation::from(location),
            start: started.since_boot(),
            end: ended.since_boot(),
            messages,
            tree,
            frame,
            outcome,
            real: RealSpan {
                start: real_started.saturating_duration_since(trace.real_start),
                end: real_ended.saturating_duration_since(trace.real_start),
            },
        });
        self.trace = Some(trace);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced::widget::{column, text_input};
    use iced::{Element, Theme};
    use icedwright_semantics::TreeBuilder;
    use icedwright_types::role;

    use crate::snapshot::RenderOptions;

    #[derive(Debug, Default)]
    struct Field {
        typed: String,
    }

    impl Field {
        fn update(&mut self, typed: String) {
            self.typed = typed;
        }

        fn view(&self) -> Element<'_, String> {
            column![text_input("Field", &self.typed).on_input(|typed| typed)].into()
        }
    }

    #[test]
    fn trace_frames_hide_the_caret_as_snapshots_do_and_change_nothing() -> Result {
        let mut h = Harness::new(
            iced::application(Field::default, Field::update, Field::view).theme(Theme::Light),
        )?;
        let _ = h.get_by_role(role::TextBox).fill("abc")?;
        let window = h.focused().ok_or(crate::error::HarnessError::NoWindow)?;
        let messages = h.messages.len();
        let generation = h.generation;
        let traced = h.render_caret_hidden(window)?;
        assert_eq!(h.messages.len(), messages);
        assert_eq!(h.generation, generation);
        let still_focused = h.tree()?.iter().any(|node| {
            node.role == icedwright_types::Role::TextBox && node.states.focused == Some(true)
        });
        assert!(still_focused, "the field lost focus");
        let snapshot = h.render_with(window, &RenderOptions::new())?;
        assert!(
            traced == snapshot,
            "the trace frame differs from the snapshot's"
        );
        Ok(())
    }

    #[test]
    fn stored_messages_name_paths_relative_to_the_output_root() {
        let roots = [
            PathBuf::from("/work/target/icedwright/determinism/a"),
            PathBuf::from("/work/target/icedwright/determinism/a/traces/"),
        ];
        assert_eq!(
            stable_message(
                "never stable\n  previous: /work/target/icedwright/determinism/a/snapshots-failed/x/previous.png\n  trace: /work/target/icedwright/determinism/a/traces/t.iwtrace",
                &roots,
            ),
            "never stable\n  previous: $ICEDWRIGHT_OUT_DIR/snapshots-failed/x/previous.png\n  trace: $ICEDWRIGHT_OUT_DIR/t.iwtrace"
        );
        assert_eq!(stable_message("no paths here", &roots), "no paths here");
        let picked = format!(
            "Picked({:?})",
            Some(PathBuf::from(
                "/work/target/icedwright/determinism/a/tmp/notes/plan.md"
            ))
        );
        assert_eq!(
            stable_message(&picked, &roots),
            "Picked(Some(\"$ICEDWRIGHT_OUT_DIR/tmp/notes/plan.md\"))"
        );
        assert_eq!(
            stable_message("/elsewhere/file", &[PathBuf::new()]),
            "/elsewhere/file"
        );
    }

    #[test]
    fn trace_trees_carry_bounds_and_ids_renumbered_per_trace() {
        let tree = TreeBuilder::window("Todo")
            .child(role::Button, "Add", |b| b.test_id("add"))
            .build();
        let mut ids = BTreeMap::new();
        let yaml = tree_yaml(&tree, &mut ids);
        assert!(yaml.contains("test-id=\"add\""), "{yaml}");
        assert!(yaml.contains(" @ "), "{yaml}");
        assert_eq!(yaml, tree_yaml(&tree, &mut BTreeMap::new()));
    }

    /// A tree whose two buttons have unique widget ids from iced's counter at `base`.
    fn uniquely_numbered(base: usize) -> SemanticTree {
        let builder = TreeBuilder::window("Todo")
            .child(role::Button, "Add", |b| b.widget_id("first"))
            .child(role::Button, "Clear", |b| b.widget_id("second"));
        let mut raw = builder.raw();
        fn number(node: &mut icedwright_protocol::RawNode, next: &mut usize) {
            if node.widget_id.is_some() {
                node.widget_id = Some(icedwright_protocol::WidgetId::Unique(*next));
                *next += 1;
            }
            node.children
                .iter_mut()
                .for_each(|child| number(child, next));
        }
        let mut next = base;
        raw.windows
            .iter_mut()
            .for_each(|window| number(&mut window.root, &mut next));
        icedwright_semantics::infer(&raw)
    }

    #[test]
    fn unique_widget_ids_are_numbered_from_zero_in_each_trace() {
        let mut first = BTreeMap::new();
        let mut second = BTreeMap::new();
        let early = tree_yaml(&uniquely_numbered(3), &mut first);
        let late = tree_yaml(&uniquely_numbered(9000), &mut second);
        assert_eq!(early, late);
        assert!(early.contains("widget-id=#0"), "{early}");
        assert!(early.contains("widget-id=#1"), "{early}");
        assert_eq!(tree_yaml(&uniquely_numbered(3), &mut first), early);
    }

    #[test]
    fn the_default_out_dir_follows_the_target_directory() {
        let exe = Path::new("/work/target/agent/debug/deps/counter-1234");
        assert_eq!(
            resolve_out_dir(Path::new("target/icedwright"), Some(exe)),
            PathBuf::from("/work/target/agent/icedwright")
        );
    }

    #[test]
    fn other_directories_are_left_alone() {
        let exe = Path::new("/work/target/debug/deps/counter-1234");
        assert_eq!(
            resolve_out_dir(Path::new("/tmp/out"), Some(exe)),
            PathBuf::from("/tmp/out")
        );
        assert_eq!(
            resolve_out_dir(Path::new("out"), Some(exe)),
            PathBuf::from("out")
        );
        assert_eq!(
            resolve_out_dir(
                Path::new("target/icedwright"),
                Some(Path::new("/usr/bin/tool"))
            ),
            PathBuf::from("target/icedwright")
        );
    }

    #[test]
    fn traces_are_laid_out_by_test_path() {
        let config = TraceConfig::new().out_dir("/out");
        let path = trace_path(&config, None);
        let text = path.to_string_lossy();
        assert!(text.starts_with("/out/traces/"), "{text}");
        assert!(
            text.ends_with("traces_are_laid_out_by_test_path.iwtrace"),
            "{text}"
        );
        assert!(text.contains("/trace/tests/"), "{text}");
        let elsewhere = trace_path(&config, Some(PathBuf::from("/traces")));
        assert!(elsewhere.starts_with("/traces"), "{}", elsewhere.display());
    }

    #[test]
    fn a_stopped_trace_is_never_written() -> Result {
        let out =
            std::env::temp_dir().join(format!("icedwright-stop-tracing-{}", std::process::id()));
        let config = crate::config::HarnessConfig::default()
            .trace(TraceConfig::new().mode(TraceMode::Always).out_dir(&out));
        let mut h = Harness::with_config(
            iced::application(Field::default, Field::update, Field::view).theme(Theme::Light),
            config,
        )?;
        let env_off = crate::config::EnvOverrides::from_env()?.trace == Some(TraceMode::Off);
        assert_eq!(h.is_tracing(), !env_off);
        if env_off {
            return Ok(());
        }
        let path = h.trace.as_ref().map(|trace| trace.path().to_path_buf());
        let path = path.ok_or(crate::error::HarnessError::NoWindow)?;
        let _ = std::fs::remove_file(&path);
        h.stop_tracing();
        assert!(!h.is_tracing());
        let _ = h.get_by_role(role::TextBox).fill("abc")?;
        drop(h);
        assert!(!path.exists(), "{} was written", path.display());
        let _ = std::fs::remove_dir_all(&out);
        Ok(())
    }
}
