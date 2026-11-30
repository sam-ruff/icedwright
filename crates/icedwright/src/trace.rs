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
    TraceOrigin, TraceStart, TraceTask, TraceWriter, WindowMeta,
};
use icedwright_types::units::Logical;
use icedwright_types::{Frame, VirtualDuration};

use crate::error::{HarnessError, Result};
use crate::harness::{Harness, TestProgram};
use crate::headed::{Headed, HeadedLink, HeadedSession, Hello};
use crate::messages::MessageOrigin;
use crate::notes::StepNotes;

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
    notes: StepNotes,
    tree: Option<String>,
    frame: Option<FrameKey>,
    outcome: StepOutcome,
    real: RealSpan,
}

/// Where and when an outermost step began, for its trace record.
#[derive(Debug, Clone, Copy)]
struct Begun {
    location: &'static Location<'static>,
    started: icedwright_types::VirtualInstant,
    real_started: Instant,
    first_message: usize,
}

/// A frame in a [`FrameStore`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct FrameKey(usize);

#[derive(Debug)]
enum Kept {
    Raw(Arc<Frame>),
    Encoded(Png),
}

/// The frames a trace keeps while its test runs. They stay raw, so a passing test never pays
/// for encoding, until the raw bytes pass `limit`; then the oldest are encoded to PNG, so a
/// long test's memory stays bounded. PNG encoding is pure, so when a frame is encoded never
/// changes the trace.
#[derive(Debug)]
struct FrameStore {
    frames: Vec<Kept>,
    raw_bytes: u64,
    limit: u64,
    oldest_raw: usize,
}

impl FrameStore {
    fn new(limit: u64) -> Self {
        Self {
            frames: Vec::new(),
            raw_bytes: 0,
            limit,
            oldest_raw: 0,
        }
    }

    fn push(&mut self, frame: Arc<Frame>) -> FrameKey {
        let key = FrameKey(self.frames.len());
        self.raw_bytes = self.raw_bytes.saturating_add(raw_len(&frame));
        self.frames.push(Kept::Raw(frame));
        self.encode_oldest();
        key
    }

    fn png(&self, key: FrameKey) -> Option<Png> {
        match self.frames.get(key.0)? {
            Kept::Raw(frame) => Png::encode(frame).ok(),
            Kept::Encoded(png) => Some(png.clone()),
        }
    }

    fn encode_oldest(&mut self) {
        while self.raw_bytes > self.limit && self.oldest_raw < self.frames.len() {
            let index = self.oldest_raw;
            self.oldest_raw += 1;
            let Some(kept) = self.frames.get_mut(index) else {
                continue;
            };
            let Kept::Raw(frame) = kept else {
                continue;
            };
            let Ok(png) = Png::encode(frame) else {
                continue;
            };
            self.raw_bytes = self.raw_bytes.saturating_sub(raw_len(frame));
            *kept = Kept::Encoded(png);
        }
    }

    #[cfg(test)]
    fn raw_count(&self) -> usize {
        self.frames
            .iter()
            .filter(|kept| matches!(kept, Kept::Raw(_)))
            .count()
    }
}

fn raw_len(frame: &Frame) -> u64 {
    u64::try_from(frame.rgba().len()).unwrap_or(u64::MAX)
}

/// One test's trace while it runs.
#[derive(Debug)]
pub(crate) struct TraceRecorder {
    config: TraceConfig,
    path: PathBuf,
    real_start: Instant,
    boot: Option<BootInstant>,
    boot_tree: String,
    boot_frame: Option<FrameKey>,
    windows: Vec<(u64, Logical<icedwright_types::Size>)>,
    scale: icedwright_types::ScaleFactor,
    steps: Vec<Pending>,
    frames: FrameStore,
    last_frame: Option<FrameKey>,
    attachments: BTreeMap<String, Vec<u8>>,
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
    roots
        .iter()
        .fold(message.to_owned(), |text, root| replace_root(&text, root))
}

/// `text` with `root` replaced wherever it ends at a path boundary, so `/out/a` leaves
/// `/out/ab` alone.
fn replace_root(text: &str, root: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(root) {
        let end = at + root.len();
        let (before, after) = rest.split_at(end);
        let boundary = after
            .chars()
            .next()
            .is_none_or(|c| !(c.is_alphanumeric() || matches!(c, '_' | '-')));
        match before.get(..at) {
            Some(head) if boundary => {
                out.push_str(head);
                out.push_str(OUT_PLACEHOLDER);
            }
            _ => out.push_str(before),
        }
        rest = after;
    }
    out.push_str(rest);
    out
}

/// A relative output directory under `target/` names the target directory the test binary
/// was built into, wherever cargo runs it from: `target/icedwright` becomes
/// `<target dir>/icedwright`, which honours `CARGO_TARGET_DIR`.
pub(crate) fn resolve_out_dir(dir: &Path, exe: Option<&Path>) -> PathBuf {
    let Ok(under_target) = dir.strip_prefix("target") else {
        return dir.to_path_buf();
    };
    match exe.and_then(built_into) {
        Some(target) => target.join(under_target),
        None => dir.to_path_buf(),
    }
}

/// `file:line` for `location`, with `/` between directories on every platform.
fn file_and_line(location: &Location<'_>) -> String {
    let location = SourceLocation::from(location);
    format!("{}:{}", location.file, location.line)
}

/// The directory cargo built the test binary `exe` into, from where the binary sits:
/// `<dir>/<profile>/deps/<binary>`, or `<dir>/<profile>/build/<package>/<hash>/out/<binary>`
/// in the build directory layout newer cargo uses.
fn built_into(exe: &Path) -> Option<&Path> {
    let parent = exe.parent()?;
    if parent.ends_with("deps") {
        return parent.parent()?.parent();
    }
    if !parent.ends_with("out") {
        return None;
    }
    let build = parent.ancestors().nth(3)?;
    if !build.ends_with("build") {
        return None;
    }
    build.parent()?.parent()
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
        let mut frames = FrameStore::new(config.size_cap().get());
        let boot_frame = harness
            .trace_frame(config.frame_policy(), true)
            .map(|frame| frames.push(frame));
        if boot_frame.is_some() {
            harness.traced_generation = Some(harness.generation);
        }
        Some(Self {
            config: config.clone(),
            path: trace_path(config, trace_dir),
            real_start: harness.hang.now(),
            boot: BootInstant::from_std(&harness.clock.epoch().into_std()),
            boot_tree,
            last_frame: boot_frame,
            boot_frame,
            frames,
            attachments: BTreeMap::new(),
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
            frame: self.boot_frame.and_then(|key| self.frames.png(key)),
        };
        let mut writer = TraceWriter::new(meta, &self.config, start);
        for (ordinal, size) in self.windows {
            let window = writer.ordinal(RawWindowId(ordinal));
            writer.meta_mut().windows.push(WindowMeta { window, size });
        }
        let mut previous = self.boot_frame;
        for pending in self.steps {
            let _ = write_pending(&mut writer, pending, &self.frames, &mut previous);
        }
        for (name, bytes) in self.attachments {
            let _ = writer.attach(&name, bytes);
        }
        let files: Vec<String> = writer
            .referenced_sources()
            .into_iter()
            .map(str::to_owned)
            .collect();
        let roots: Vec<PathBuf> = std::env::var_os("CARGO_MANIFEST_DIR")
            .map(PathBuf::from)
            .into_iter()
            .chain(std::env::current_dir().ok())
            .collect();
        for file in files {
            if let Some(text) = read_source(&file, &roots) {
                let _ = writer.add_source(&file, text);
            }
        }
        Some(writer)
    }
}

/// The text of a test source file as `file!()` names it: relative to the workspace for a
/// workspace member, so it is looked for under each root and every directory above it.
pub(crate) fn read_source(file: &str, roots: &[PathBuf]) -> Option<String> {
    let relative = Path::new(file);
    if relative.is_absolute() {
        return None;
    }
    roots
        .iter()
        .flat_map(|root| root.ancestors())
        .find_map(|dir| std::fs::read_to_string(dir.join(relative)).ok())
}

/// Writes one recorded step. A frame is encoded only when it differs from `previous`, the
/// last one written, and its PNG is returned; otherwise the writer shows the step with the
/// unchanged frame.
fn write_pending(
    writer: &mut TraceWriter,
    pending: Pending,
    frames: &FrameStore,
    previous: &mut Option<FrameKey>,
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
    for note in pending.notes.tasks {
        let id = step.ordinal(RawTaskId(note.task.get()));
        step.task(TraceTask {
            id,
            name: note.name.map(str::to_owned),
            at: note.at,
            change: note.change,
        });
    }
    pending
        .notes
        .log
        .into_iter()
        .for_each(|line| step.log(line));
    pending
        .notes
        .attempts
        .into_iter()
        .for_each(|attempt| step.attempt(attempt));
    if let Some(tree) = pending.tree {
        step.tree(tree);
    }
    let changed = pending.frame.is_some() && pending.frame != *previous;
    let stored = pending
        .frame
        .filter(|_| changed)
        .and_then(|key| frames.png(key));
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
    frames: FrameStore,
    previous: Option<FrameKey>,
    /// The tree studio holds, so a step sends its tree only when it changed.
    sent_tree: String,
    last_failure: Option<String>,
    real_start: Instant,
}

impl HeadedStream {
    /// Whether studio asked to pause before nested steps as well.
    pub(crate) fn steps_into(&self) -> bool {
        self.session.steps_into()
    }
}

impl<P: TestProgram> Harness<P> {
    /// Notes what an action did for the current step's trace record. Only the outermost
    /// action's point is kept, as the step's point.
    pub(crate) fn note_action(
        &mut self,
        action: &str,
        report: &icedwright_check::report::ActionReport,
    ) {
        if self.trace.is_none() && self.headed.is_none() {
            return;
        }
        let at = self.now().since_boot();
        if self.step_depth <= 1 {
            self.step_notes.point = report.point.map(|point| point.0);
        }
        let lines = crate::notes::action_log(action, report, at);
        self.step_notes.log.extend(lines);
    }

    /// Notes the attempts of an `expect` for the current step's trace record.
    pub(crate) fn note_attempts(
        &mut self,
        attempts: impl IntoIterator<Item = icedwright_trace::Attempt>,
    ) {
        if self.trace.is_none() && self.headed.is_none() {
            return;
        }
        self.step_notes.attempts.extend(attempts);
    }

    /// In headed step mode, waits for studio before the step at `location`. A wait that ends
    /// counts as progress, so the hang detector never measures a person's pause.
    fn pause_headed(&mut self, location: &'static Location<'static>, kind: &StepKind) {
        let depth = self.step_depth;
        let Some(headed) = &mut self.headed else {
            return;
        };
        let next = file_and_line(location);
        if headed.session.pause(Some(&next), Some(kind), depth) {
            self.hang.progress();
        }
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
        // Headed frames are sent as soon as they are drawn, so they are encoded at once.
        let mut frames = FrameStore::new(0);
        let boot_key = self
            .trace_frame(FramePolicy::EveryStep, true)
            .map(|frame| frames.push(frame));
        let boot_png = boot_key.and_then(|key| frames.png(key));
        let mut widget_ids = BTreeMap::new();
        let tree = self
            .tree()
            .map(|tree| tree_yaml(&tree, &mut widget_ids))
            .unwrap_or_default();
        let hello = Hello {
            test,
            mode,
            slow_mo,
            scale,
            answer_within,
            boot_frame: boot_png.as_ref().map(Png::as_bytes),
            boot_tree: Some(tree.as_str()),
        };
        let Some(session) = HeadedSession::start(link, hello) else {
            return;
        };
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
            tree: tree.clone(),
            frame: boot_png,
        };
        let config = TraceConfig::new().frames(FramePolicy::EveryStep);
        self.headed = Some(HeadedStream {
            session,
            writer: TraceWriter::new(meta, &config, start),
            widget_ids,
            frames,
            previous: boot_key,
            sent_tree: tree,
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
        begun: &Begun,
        notes: &StepNotes,
        result: &Result<T>,
    ) -> Option<HarnessError> {
        self.headed.as_ref()?;
        let Begun {
            location,
            started,
            first_message,
            ..
        } = *begun;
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
        let tree = tree.map(|tree| tree_yaml(&tree, &mut headed.widget_ids));
        let changed_tree = tree
            .as_ref()
            .filter(|tree| **tree != headed.sent_tree)
            .cloned();
        if let Some(tree) = &changed_tree {
            headed.sent_tree.clone_from(tree);
        }
        let pending = Pending {
            kind: kind.clone(),
            location: SourceLocation::from(location),
            start: started.since_boot(),
            end: ended.since_boot(),
            messages,
            notes: notes.clone(),
            tree,
            frame: frame.map(|frame| headed.frames.push(frame)),
            outcome,
            real,
        };
        let png = write_pending(
            &mut headed.writer,
            pending,
            &headed.frames,
            &mut headed.previous,
        );
        let stalled = headed.writer.last_step().cloned().and_then(|step| {
            headed
                .session
                .step(
                    &step,
                    changed_tree.as_deref(),
                    png.as_ref().map(Png::as_bytes),
                )
                .err()
        });
        if headed.session.connected() {
            self.headed = Some(headed);
        }
        if let Some(stalled) = stalled {
            return Some(HarnessError::Hung {
                step: file_and_line(location),
                since_progress: stalled.after,
                cause: crate::error::HangCause::HeadedStudio,
            });
        }
        self.hang.progress();
        None
    }

    /// Records that the test failed after its last step, as with a plain `assert!` or an error
    /// from [`Harness::finish`], so the trace is written and studio is told. A failing step's
    /// own message is kept.
    pub(crate) fn mark_failed(&mut self, message: &str) {
        if let Some(trace) = &mut self.trace
            && trace.last_failure.is_none()
        {
            trace.last_failure = Some(stable_message(message, &trace.out_roots));
        }
        if let Some(headed) = &mut self.headed
            && headed.last_failure.is_none()
        {
            headed.last_failure = Some(message.to_owned());
        }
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
    /// Attaches a file to this test's trace, such as a log or an export the test made, which
    /// studio lists under Attachments. `name` is a plain file name; attaching the same name
    /// again replaces it. Without a trace it does nothing, so tests attach freely.
    pub fn attach(&mut self, name: &str, bytes: impl Into<Vec<u8>>) -> Result {
        icedwright_trace::check_attachment_name(name)?;
        if let Some(trace) = &mut self.trace {
            trace.attachments.insert(name.to_owned(), bytes.into());
        }
        Ok(())
    }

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
        let Some(trace) = self.trace.take() else {
            return;
        };
        let panicking = std::thread::panicking();
        if !trace.will_write(panicking) {
            return;
        }
        trace.finish(panicking);
    }

    /// A frame for the trace, when the frame policy keeps one for this step: under
    /// `ActionsOnly`, an action or a failure.
    fn trace_frame(&mut self, policy: FramePolicy, action_or_failure: bool) -> Option<Arc<Frame>> {
        let keep = match policy {
            FramePolicy::None => false,
            FramePolicy::EveryStep => true,
            FramePolicy::ActionsOnly => action_or_failure,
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
            if self.step_depth > 0 && self.headed.as_ref().is_some_and(HeadedStream::steps_into) {
                self.pause_headed(location, &kind());
            }
            self.step_depth += 1;
            let result = run(self);
            self.step_depth -= 1;
            return result;
        }
        let kind = kind();
        self.pause_headed(location, &kind);
        self.step_notes.point = None;
        self.step_notes.log.clear();
        self.step_notes.attempts.clear();
        let started = self.now();
        self.observe(|observer| observer.step_started(location, started));
        let real_started = self.hang.now();
        let first_message = self.messages.len();
        self.step_depth += 1;
        let result = run(self);
        self.step_depth -= 1;
        self.observe_tasks();
        let notes = std::mem::take(&mut self.step_notes);
        let kind = notes.complete(kind);
        let begun = Begun {
            location,
            started,
            real_started,
            first_message,
        };
        self.record_step(kind.clone(), &begun, &notes, &result);
        let stalled = self.stream_step(&kind, &begun, &notes, &result);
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
        begun: &Begun,
        notes: &StepNotes,
        result: &Result<T>,
    ) {
        if self.trace.is_none() {
            return;
        }
        let Begun {
            location,
            started,
            real_started,
            first_message,
        } = *begun;
        let ended = self.now();
        let real_ended = self.hang.now();
        let tree = self.tree().ok();
        let Some(mut trace) = self.trace.take() else {
            return;
        };
        let tree = tree.map(|tree| tree_yaml(&tree, &mut trace.widget_ids));
        // Every mode records frames the same way; they differ only in what is written.
        let frame = if self.traced_generation == Some(self.generation) {
            trace.last_frame
        } else {
            self.trace_frame(
                trace.config.frame_policy(),
                kind.is_action() || result.is_err(),
            )
            .map(|frame| trace.frames.push(frame))
        };
        if frame.is_some() {
            self.traced_generation = Some(self.generation);
            trace.last_frame = frame;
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
            notes: notes.clone(),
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

    fn solid(shade: u8) -> std::result::Result<Arc<Frame>, Box<dyn std::error::Error>> {
        let size = icedwright_types::units::Physical::new(icedwright_types::Size::new(4, 4));
        let scale = icedwright_types::ScaleFactor::ONE;
        Ok(Arc::new(Frame::new(vec![shade; 64], size, scale)?))
    }

    #[test]
    fn frames_stay_raw_until_they_pass_the_limit_then_the_oldest_are_encoded()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let mut store = FrameStore::new(128);
        let keys: Vec<FrameKey> = (0..4)
            .map(|shade| Ok(store.push(solid(shade)?)))
            .collect::<std::result::Result<_, Box<dyn std::error::Error>>>(
        )?;
        assert_eq!(store.raw_count(), 2, "two 64-byte frames fit 128 bytes");
        for (shade, key) in keys.into_iter().enumerate() {
            let expected = Png::encode(solid(u8::try_from(shade)?)?.as_ref())?;
            assert_eq!(store.png(key), Some(expected), "frame {shade}");
        }
        Ok(())
    }

    #[test]
    fn a_source_is_found_above_the_crate_it_was_compiled_in() {
        let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let roots = [manifest.join("src")];
        let text = read_source(file!(), &roots).unwrap_or_default();
        assert!(text.contains("fn a_source_is_found_above_the_crate_it_was_compiled_in"));
        assert_eq!(read_source("no/such/file.rs", &roots), None);
        assert_eq!(
            read_source("/etc/hostname", &roots),
            None,
            "absolute paths are refused"
        );
    }

    #[test]
    fn a_zero_limit_encodes_every_frame_at_once()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let mut store = FrameStore::new(0);
        let key = store.push(solid(7)?);
        assert_eq!(store.raw_count(), 0);
        assert_eq!(store.png(key), Some(Png::encode(solid(7)?.as_ref())?));
        assert_eq!(store.png(FrameKey(9)), None);
        Ok(())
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
        assert_eq!(
            stable_message(
                "/work/target/icedwright/determinism/ab/x and /work/target/icedwright/determinism/a.",
                &roots
            ),
            "/work/target/icedwright/determinism/ab/x and $ICEDWRIGHT_OUT_DIR."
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
    fn the_default_out_dir_follows_newer_cargos_build_directory_layout() {
        let exe =
            Path::new("/work/target/debug/build/examples-todo/0270882f/out/first_test-0270882f");
        assert_eq!(
            resolve_out_dir(Path::new("target/icedwright"), Some(exe)),
            PathBuf::from("/work/target/icedwright")
        );
        let cross = Path::new("/w/t/x86_64-unknown-linux-gnu/release/build/app/12ab/out/app-12ab");
        assert_eq!(
            resolve_out_dir(Path::new("target/icedwright"), Some(cross)),
            PathBuf::from("/w/t/x86_64-unknown-linux-gnu/icedwright")
        );
    }

    #[test]
    fn a_binary_outside_either_layout_leaves_the_directory_relative() {
        for exe in [
            "/work/out/tool",
            "/work/debug/notbuild/app/12ab/out/app",
            "/out/app",
            "/app",
        ] {
            assert_eq!(
                resolve_out_dir(Path::new("target/icedwright"), Some(Path::new(exe))),
                PathBuf::from("target/icedwright"),
                "{exe}"
            );
        }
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
        assert!(path.starts_with("/out/traces"), "{}", path.display());
        assert!(
            path.ends_with("trace/tests/traces_are_laid_out_by_test_path.iwtrace"),
            "{}",
            path.display()
        );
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
