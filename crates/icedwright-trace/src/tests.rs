//! Write and read round trips over the whole crate.

use std::borrow::Cow;
use std::collections::BTreeSet;
use std::time::Duration;

use icedwright_types::{Point, ScaleFactor, Size, VirtualDuration, units::Logical};

use crate::archive::{self, Member, Packing};
use crate::budget::{Producer, StepFrames, drop_order};
use crate::*;

type TestResult = Result<(), Box<dyn std::error::Error>>;

const BOOT: &str = "Instant { tv_sec: 10, tv_nsec: 0 }";

fn ms(n: u64) -> VirtualDuration {
    VirtualDuration::from_millis(n)
}

fn real(n: u64) -> RealSpan {
    RealSpan {
        start: Duration::from_micros(n),
        end: Duration::from_micros(n + 7),
    }
}

fn location(line: u32) -> SourceLocation {
    SourceLocation {
        file: "tests/ui.rs".to_owned(),
        line,
        column: 5,
    }
}

fn action(name: &str) -> StepKind {
    StepKind::Action {
        action: name.to_owned(),
        locator: None,
        resolved: None,
        point: Some(Point::new(4.0, 8.5)),
        input: None,
    }
}

/// A PNG of `len` bytes whose content depends on `seed`; only the signature is a real PNG's,
/// which is all the writer checks.
fn png(seed: u64, len: usize) -> Png {
    let mut bytes = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut state = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
    while bytes.len() < len {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        bytes.extend_from_slice(&state.to_le_bytes());
    }
    bytes.truncate(len.max(8));
    match Png::from_bytes(bytes) {
        Ok(png) => png,
        Err(e) => panic!("{e}"),
    }
}

fn meta() -> TraceMeta {
    TraceMeta {
        test: "restoring_a_note".to_owned(),
        crate_name: "examples_notes".to_owned(),
        iced_version: "0.14.0".to_owned(),
        windows: Vec::new(),
        theme: Some("Light".to_owned()),
        scale_factor: ScaleFactor::ONE,
        failure: None,
    }
}

fn start(frame: Option<Png>) -> TraceStart {
    TraceStart {
        boot: BootInstant::from_debug(BOOT),
        tree: "- role: window\n".to_owned(),
        frame,
    }
}

fn writer(config: &TraceConfig) -> TraceWriter {
    TraceWriter::new(meta(), config, start(Some(png(0, 64))))
}

struct Save;

impl CanonicalSelector for Save {
    fn canonical(&self) -> String {
        "role=button[name=\"Save\"]".to_owned()
    }
}

/// A three-step trace; `raw_window` and `raw_task` stand for process-wide counters and
/// `real_offset` for real timings, none of which may change the compared bytes.
fn sample(raw_window: u64, raw_task: u64, real_offset: u64) -> Result<Vec<u8>, TraceError> {
    let mut w = writer(&TraceConfig::new());
    let window = w.ordinal(RawWindowId(raw_window));
    w.meta_mut().windows.push(WindowMeta {
        window,
        size: Logical(Size::new(800.0, 600.0)),
    });
    w.wall_clock_start(std::time::SystemTime::UNIX_EPOCH + Duration::from_secs(real_offset));

    let mut click = w.begin_step(action("click"), location(12), ms(0));
    let task = click.ordinal(RawTaskId(raw_task));
    click.event(TraceEvent {
        at: ms(1),
        window,
        event: r#"{"mouse":"press"}"#.to_owned(),
        status: Captured::Captured,
    });
    click.message(TraceMessage {
        at: ms(1),
        debug: "Saved(Instant { tv_sec: 11, tv_nsec: 250000000 })".to_owned(),
        full_len: None,
        variant: Some(Cow::Borrowed("Saved")),
        origin: TraceOrigin::Widget { event: 0 },
    });
    click.task(TraceTask {
        id: task,
        name: Some("notes::api::SaveNote".to_owned()),
        at: ms(1),
        change: TraceTaskChange::Spawned {
            by_message: Some(0),
        },
    });
    click.state(
        "State {\n    saved: false,\n}\n",
        "State {\n    saved: true,\n}\n",
    );
    click.tree("- role: window\n  children:\n  - role: button\n".to_owned());
    click.frame(png(1, 64));
    click.end(StepOutcome::Passed, ms(16), real(real_offset));

    let mut expect = w.begin_step(
        StepKind::Expect {
            subject: SelectorText::of(&Save),
            assertion: "to_be_visible".to_owned(),
            negated: false,
        },
        location(13),
        ms(16),
    );
    expect.attempt(Attempt {
        at: ms(16),
        matched: 0,
        detail: "nearest: button \"Save all\"".to_owned(),
    });
    expect.message(TraceMessage {
        at: ms(20),
        debug: "Finished".to_owned(),
        full_len: None,
        variant: None,
        origin: TraceOrigin::Task(task),
    });
    expect.end(
        StepOutcome::Failed {
            message: "timed out".to_owned(),
        },
        ms(5016),
        real(real_offset + 100),
    );

    let advance = w.begin_step(StepKind::Advance { by: ms(500) }, location(14), ms(5016));
    advance.end(StepOutcome::Passed, ms(5516), real(real_offset + 200));

    w.meta_mut().failure = Some("timed out".to_owned());
    w.add_source("tests/ui.rs", "fn test() {}\n".to_owned())?;
    let mut bytes = Vec::new();
    w.write(&mut bytes)?;
    Ok(bytes)
}

#[test]
fn write_then_read_round_trips() -> TestResult {
    let reader = TraceReader::from_bytes(sample(3, 40, 0)?)?;
    let mut expected_meta = meta();
    expected_meta.windows.push(WindowMeta {
        window: reader.steps()[0].events[0].window,
        size: Logical(Size::new(800.0, 600.0)),
    });
    expected_meta.failure = Some("timed out".to_owned());
    assert_eq!(reader.meta(), &expected_meta);
    assert_eq!(reader.written_by(), env!("CARGO_PKG_VERSION"));
    assert_eq!(reader.frames_dropped(), 0);

    let steps = reader.steps();
    assert_eq!(steps.len(), 3);
    let click = &steps[0];
    assert_eq!(click.index.get(), 0);
    assert_eq!(click.kind, action("click"));
    assert_eq!(click.location, location(12));
    assert_eq!((click.virtual_start, click.virtual_end), (ms(0), ms(16)));
    assert_eq!(click.events[0].window.get(), 0);
    assert_eq!(click.messages[0].debug, "Saved(@+1.250s)");
    assert_eq!(click.messages[0].variant.as_deref(), Some("Saved"));
    assert_eq!(click.tasks[0].id.get(), 0);
    assert_eq!(
        click.state_diff.as_deref(),
        Some(
            "--- before\n+++ after\n@@ -1,3 +1,3 @@\n State {\n-    saved: false,\n+    saved: true,\n }\n"
        )
    );
    assert_eq!(reader.tree(&click.tree_before)?, "- role: window\n");
    assert_eq!(
        reader.tree(&click.tree_after)?,
        "- role: window\n  children:\n  - role: button\n"
    );
    let before = click.frame_before.ok_or("no frame before")?;
    let after = click.frame_after.ok_or("no frame after")?;
    assert_eq!(reader.frame(&before)?, png(0, 64));
    assert_eq!(reader.frame(&after)?, png(1, 64));

    let expect = &steps[1];
    assert_eq!(expect.tree_before, click.tree_after);
    assert_eq!(expect.tree_after, click.tree_after);
    assert_eq!(expect.frame_before, click.frame_after);
    assert_eq!(expect.frame_after, click.frame_after, "an unchanged frame");
    assert_eq!(expect.attempts[0].matched, 0);
    assert_eq!(
        expect.messages[0].origin,
        TraceOrigin::Task(click.tasks[0].id)
    );
    assert!(expect.outcome.is_failure());
    assert_eq!(reader.step(StepIndex::from_index(2)), steps.get(2));
    assert_eq!(reader.step(StepIndex::from_index(3)), None);

    let timings = reader.real_timings()?;
    assert_eq!(timings.wall_clock_start, Some(Duration::ZERO));
    assert_eq!(timings.steps.len(), 3);
    assert_eq!(timings.steps[1].real_start, Duration::from_micros(100));
    assert_eq!(
        reader.source("tests/ui.rs")?.as_deref(),
        Some("fn test() {}\n")
    );
    assert_eq!(reader.source("tests/other.rs")?, None);
    Ok(())
}

#[test]
fn the_last_step_is_the_one_the_archive_holds() -> TestResult {
    let mut w = writer(&TraceConfig::new());
    assert!(w.last_step().is_none());
    let mut click = w.begin_step(action("click"), location(12), ms(0));
    click.message(TraceMessage {
        at: ms(1),
        debug: "Saved(Instant { tv_sec: 11, tv_nsec: 250000000 })".to_owned(),
        full_len: None,
        variant: None,
        origin: TraceOrigin::Widget { event: 0 },
    });
    click.frame(png(1, 64));
    let index = click.end(
        StepOutcome::Passed,
        ms(16),
        RealSpan {
            start: Duration::ZERO,
            end: Duration::ZERO,
        },
    );
    let streamed = w.last_step().cloned().ok_or("no last step")?;
    assert_eq!(streamed.index, index);
    assert_eq!(streamed.messages[0].debug, "Saved(@+1.250s)");
    let mut bytes = Vec::new();
    w.write(&mut bytes)?;
    let reader = TraceReader::from_bytes(bytes)?;
    assert_eq!(reader.steps(), [streamed]);
    Ok(())
}

#[test]
fn members_are_in_a_fixed_order() -> TestResult {
    let reader = TraceReader::from_bytes(sample(3, 40, 0)?)?;
    let members = reader.members();
    assert_eq!(members.first().map(String::as_str), Some("meta.json"));
    assert_eq!(members.get(1).map(String::as_str), Some("steps.jsonl"));
    assert_eq!(members.last().map(String::as_str), Some("real.json"));
    let blobs: Vec<_> = members.iter().filter(|m| m.starts_with("blobs/")).collect();
    let mut sorted = blobs.clone();
    sorted.sort();
    assert_eq!(blobs, sorted);
    assert!(members.contains(&"source/tests/ui.rs".to_owned()));
    Ok(())
}

#[test]
fn a_steps_call_log_round_trips_and_an_empty_one_is_left_out() -> TestResult {
    let mut w = writer(&TraceConfig::new());
    let mut quiet = w.begin_step(action("click"), location(1), ms(0));
    quiet.frame(png(1, 64));
    quiet.end(StepOutcome::Passed, ms(1), real(0));
    let mut logged = w.begin_step(action("click"), location(2), ms(1));
    let line = LogLine {
        at: ms(2),
        text: "waited 2 frames for the node to be stable".to_owned(),
    };
    logged.log(line.clone());
    logged.end(StepOutcome::Passed, ms(3), real(0));
    let mut bytes = Vec::new();
    w.write(&mut bytes)?;
    let reader = TraceReader::from_bytes(bytes)?;
    assert_eq!(reader.steps()[0].log, []);
    assert_eq!(reader.steps()[1].log, [line]);
    let steps = String::from_utf8(reader.member("steps.jsonl")?.unwrap_or_default())?;
    let first = steps.lines().next().unwrap_or_default();
    assert!(!first.contains("\"log\""), "{first}");
    Ok(())
}

#[test]
fn attachments_are_stored_by_name_after_the_sources() -> TestResult {
    let mut w = writer(&TraceConfig::new());
    w.attach("failure.png", png(7, 64).as_bytes().to_vec())?;
    w.attach("notes.txt", b"first".to_vec())?;
    w.attach("notes.txt", b"second".to_vec())?;
    for bad in ["", "..", "a/b.png", "c:\\d.png"] {
        assert!(
            matches!(
                w.attach(bad, Vec::new()),
                Err(TraceError::BadAttachmentName(_))
            ),
            "{bad:?}"
        );
    }
    let mut bytes = Vec::new();
    w.write(&mut bytes)?;
    let reader = TraceReader::from_bytes(bytes)?;
    assert_eq!(reader.attachments(), ["failure.png", "notes.txt"]);
    assert_eq!(reader.attachment("notes.txt")?, Some(b"second".to_vec()));
    assert_eq!(reader.attachment("missing.txt")?, None);
    let members = reader.members();
    assert_eq!(members.last().map(String::as_str), Some("real.json"));
    Ok(())
}

#[test]
fn identical_input_writes_identical_bytes() -> TestResult {
    assert_eq!(sample(3, 40, 0)?, sample(3, 40, 0)?);
    Ok(())
}

#[test]
fn renumbered_ids_make_traces_from_different_counters_identical() -> TestResult {
    assert_eq!(sample(3, 40, 0)?, sample(912, 7, 0)?);
    Ok(())
}

#[test]
fn real_timings_differ_only_in_their_own_member() -> TestResult {
    let a = TraceReader::from_bytes(sample(3, 40, 0)?)?;
    let b = TraceReader::from_bytes(sample(3, 40, 5_000)?)?;
    assert_ne!(a.member("real.json")?, b.member("real.json")?);
    assert_eq!(compare(&a, &b)?, None);
    for name in a.members().iter().filter(|name| *name != "real.json") {
        assert_eq!(a.member(name)?, b.member(name)?, "{name}");
    }
    Ok(())
}

#[test]
fn identical_trees_and_frames_are_stored_once() -> TestResult {
    let mut w = writer(&TraceConfig::new());
    for line in 0..4 {
        let mut step = w.begin_step(action("hover"), location(line), ms(0));
        step.tree("- role: button\n".to_owned());
        step.frame(png(9, 128));
        step.end(StepOutcome::Passed, ms(1), real(0));
    }
    let mut bytes = Vec::new();
    let summary = w.write(&mut bytes)?;
    assert_eq!((summary.trees, summary.frames, summary.steps), (2, 2, 4));
    let reader = TraceReader::from_bytes(bytes)?;
    let count = |ext: &str| {
        reader
            .members()
            .iter()
            .filter(|m| m.starts_with("blobs/") && m.ends_with(ext))
            .count()
    };
    assert_eq!((count(".yaml"), count(".png")), (2, 2));
    let after: BTreeSet<_> = reader.steps().iter().map(|s| s.tree_after).collect();
    assert_eq!(after.len(), 1);
    Ok(())
}

#[test]
fn frame_policy_decides_which_steps_keep_frames() -> TestResult {
    for (policy, expected) in [
        (FramePolicy::EveryStep, [true, true, true]),
        (FramePolicy::ActionsOnly, [true, false, true]),
        (FramePolicy::None, [false, false, false]),
    ] {
        let mut w = writer(&TraceConfig::new().frames(policy));
        let kinds = [
            action("click"),
            StepKind::Advance { by: ms(5) },
            action("fill"),
        ];
        for (seed, kind) in kinds.into_iter().enumerate() {
            let mut step = w.begin_step(kind, location(1), ms(0));
            step.frame(png(seed as u64 + 1, 64));
            step.end(StepOutcome::Passed, ms(1), real(0));
        }
        let mut bytes = Vec::new();
        w.write(&mut bytes)?;
        let reader = TraceReader::from_bytes(bytes)?;
        let kept: Vec<bool> = reader
            .steps()
            .iter()
            .map(|s| s.frame_after.is_some())
            .collect();
        assert_eq!(kept, expected, "{policy:?}");
        if policy == FramePolicy::ActionsOnly {
            let fill = &reader.steps()[2];
            let before = fill.frame_before.ok_or("fill has no frame before")?;
            assert_eq!(
                reader.frame(&before)?,
                png(2, 64),
                "the advance step's frame"
            );
        }
    }
    Ok(())
}

#[test]
fn every_step_keeps_a_frame_after_even_when_nothing_was_redrawn() -> TestResult {
    let mut w = writer(&TraceConfig::new());
    let frames = [Some(1), None, None, Some(2), None];
    for (line, frame) in frames.into_iter().enumerate() {
        let mut step = w.begin_step(action("click"), location(line as u32 + 1), ms(0));
        if let Some(seed) = frame {
            step.frame(png(seed, 64));
        }
        step.end(StepOutcome::Passed, ms(1), real(0));
    }
    let mut bytes = Vec::new();
    let summary = w.write(&mut bytes)?;
    let reader = TraceReader::from_bytes(bytes)?;
    let shown: Vec<Png> = reader
        .steps()
        .iter()
        .map(|step| step.frame_after.ok_or("a step lost its frame after"))
        .map(|frame| Ok(reader.frame(&frame?)?))
        .collect::<Result<_, Box<dyn std::error::Error>>>()?;
    let expected = [1, 1, 1, 2, 2].map(|seed| png(seed, 64));
    assert_eq!(shown, expected);
    for pair in reader.steps().windows(2) {
        assert_eq!(pair[1].frame_before, pair[0].frame_after);
    }
    assert_eq!(
        summary.frames, 3,
        "boot and two drawn frames, each stored once"
    );
    Ok(())
}

#[test]
fn long_messages_are_cut_with_their_length_kept() -> TestResult {
    let mut w = writer(&TraceConfig::new());
    let mut step = w.begin_step(action("type"), location(1), ms(0));
    step.message(TraceMessage {
        at: ms(0),
        debug: "é".repeat(3000),
        full_len: None,
        variant: None,
        origin: TraceOrigin::Widget { event: 0 },
    });
    step.end(StepOutcome::Passed, ms(1), real(0));
    let mut bytes = Vec::new();
    w.write(&mut bytes)?;
    let reader = TraceReader::from_bytes(bytes)?;
    let message = &reader.steps()[0].messages[0];
    assert_eq!(message.debug.len(), 4096);
    assert_eq!(message.full_len, Some(6000));
    Ok(())
}

#[test]
fn source_paths_must_stay_inside_source() {
    let mut w = writer(&TraceConfig::new());
    for path in [
        "/etc/passwd",
        "../secret.rs",
        "tests/../../x.rs",
        "C:\\x.rs",
        "",
    ] {
        let error = w.add_source(path, String::new()).err();
        assert!(
            matches!(error, Some(TraceError::BadSourcePath(_))),
            "{path}"
        );
    }
    assert!(w.add_source("tests\\ui.rs", String::new()).is_ok());
}

#[test]
fn referenced_sources_come_from_step_locations() {
    let mut w = writer(&TraceConfig::new());
    for (file, line) in [("tests/a.rs", 1), ("tests/b.rs", 2), ("tests/a.rs", 3)] {
        let at = SourceLocation {
            file: file.to_owned(),
            line,
            column: 1,
        };
        w.begin_step(action("click"), at, ms(0))
            .end(StepOutcome::Passed, ms(0), real(0));
    }
    assert_eq!(
        w.referenced_sources(),
        BTreeSet::from(["tests/a.rs", "tests/b.rs"])
    );
}

#[test]
fn opens_a_trace_from_a_file() -> TestResult {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("t.iwtrace");
    std::fs::write(&path, sample(1, 1, 0)?)?;
    assert_eq!(TraceReader::open(&path)?.steps().len(), 3);
    let missing = TraceReader::open(&dir.path().join("none.iwtrace")).err();
    assert!(matches!(missing, Some(TraceError::Io(_))));
    Ok(())
}

/// Steps 0..n, each changing the tree when `changed` says so and leaving a `frame_len` frame.
fn capped(
    n: usize,
    frame_len: usize,
    failing: usize,
    changed: impl Fn(usize) -> bool,
    cap: ByteSize,
) -> Result<(TraceReader, WriteSummary), TraceError> {
    let mut w = TraceWriter::new(meta(), &TraceConfig::new().max_size(cap), start(None));
    for index in 0..n {
        let mut step = w.begin_step(action("click"), location(1), ms(index as u64));
        if changed(index) {
            step.tree(format!("- row: {index}\n"));
        }
        step.frame(png(index as u64 + 100, frame_len));
        let outcome = if index == failing {
            StepOutcome::Failed {
                message: "no".to_owned(),
            }
        } else {
            StepOutcome::Passed
        };
        step.end(outcome, ms(index as u64), real(0));
    }
    let mut bytes = Vec::new();
    let summary = w.write(&mut bytes)?;
    assert_eq!(summary.bytes, bytes.len() as u64);
    Ok((TraceReader::from_bytes(bytes)?, summary))
}

fn frames_of(n: usize, changed: impl Fn(usize) -> bool, failing: usize) -> Vec<StepFrames> {
    (0..n)
        .map(|index| StepFrames {
            tree_changed: changed(index),
            failed: index == failing,
            before: index.checked_sub(1).map(|p| Producer::Step(p as u32)),
            after: Some(Producer::Step(index as u32)),
        })
        .collect()
}

fn kept_producers(reader: &TraceReader) -> BTreeSet<Producer> {
    reader
        .steps()
        .iter()
        .filter(|step| step.frame_after.is_some())
        .map(|step| Producer::Step(step.index.get()))
        .collect()
}

#[test]
fn the_cap_drops_the_shortest_prefix_of_the_documented_order() -> TestResult {
    let cap = ByteSize::mib(1);
    let changed = |index: usize| index % 5 != 3;
    let (reader, summary) = capped(15, 100 * 1024, 9, changed, cap)?;
    assert!(summary.bytes <= cap.get());
    let order = drop_order(&frames_of(15, changed, 9));
    let dropped = reader.frames_dropped() as usize;
    assert_eq!(summary.frames_dropped as usize, dropped);
    assert!(dropped > 0 && dropped < order.len());
    let expected_dropped: BTreeSet<Producer> = order[..dropped].iter().copied().collect();
    let all: BTreeSet<Producer> = (0..15).map(Producer::Step).collect();
    let expected_kept: BTreeSet<Producer> = all.difference(&expected_dropped).copied().collect();
    assert_eq!(kept_producers(&reader), expected_kept);
    // Steps 3, 8 and 13 left the tree unchanged, but 8 precedes the failing step and 13's frame
    // is the last step's frame before, so only 3 goes first.
    assert_eq!(&order[..2], &[Producer::Step(3), Producer::Step(2)]);
    // Dropping one fewer frame would not have fitted: the frames kept fill the cap.
    let kept_bytes = expected_kept.len() as u64 * 100 * 1024;
    assert!(kept_bytes + 100 * 1024 > cap.get() - 16 * 1024);
    for step in reader.steps() {
        if let Some(frame) = step.frame_before {
            reader.frame(&frame)?;
        }
    }
    Ok(())
}

#[test]
fn the_cap_keeps_first_last_failing_and_preceding_frames() -> TestResult {
    let cap = ByteSize::mib(1);
    let (reader, summary) = capped(50, 100 * 1024, 30, |_| true, cap)?;
    assert!(summary.bytes <= cap.get(), "{} bytes", summary.bytes);
    let kept = kept_producers(&reader);
    for index in [0, 29, 30, 49] {
        assert!(
            kept.contains(&Producer::Step(index)),
            "step {index} lost its frame"
        );
    }
    let steps = reader.steps();
    assert!(steps[30].frame_before.is_some() && steps[29].frame_before.is_some());
    assert_eq!(steps.len(), 50, "steps are never dropped");
    let trees: BTreeSet<_> = steps.iter().map(|s| s.tree_after).collect();
    assert_eq!(trees.len(), 50, "trees are never dropped");
    for tree in trees {
        reader.tree(&tree)?;
    }
    assert_eq!(kept.len() as u32 + reader.frames_dropped(), 50);
    let (again, _) = capped(50, 100 * 1024, 30, |_| true, cap)?;
    assert_eq!(compare(&reader, &again)?, None);
    Ok(())
}

#[test]
fn actions_only_keeps_the_frames_a_failing_step_saw_under_the_cap() -> TestResult {
    let cap = ByteSize::mib(1);
    let config = TraceConfig::new()
        .max_size(cap)
        .frames(FramePolicy::ActionsOnly);
    let mut w = TraceWriter::new(meta(), &config, start(None));
    let (waits, failing) = (27..30, 30);
    for index in 0..50 {
        let kind = if waits.contains(&index) || index == failing {
            StepKind::Advance { by: ms(1) }
        } else {
            action("click")
        };
        let mut step = w.begin_step(kind, location(1), ms(index as u64));
        step.tree(format!("- row: {index}\n"));
        if !waits.contains(&index) {
            step.frame(png(index as u64 + 100, 100 * 1024));
        }
        let outcome = if index == failing {
            StepOutcome::Failed {
                message: "no".to_owned(),
            }
        } else {
            StepOutcome::Passed
        };
        step.end(outcome, ms(index as u64), real(0));
    }
    let mut bytes = Vec::new();
    let summary = w.write(&mut bytes)?;
    assert!(summary.bytes <= cap.get(), "{} bytes", summary.bytes);
    assert!(summary.frames_dropped > 0);
    let reader = TraceReader::from_bytes(bytes)?;
    let step = &reader.steps()[failing];
    let saw = step
        .frame_before
        .ok_or("the failing step lost the frame it saw")?;
    assert_eq!(reader.frame(&saw)?, png(26 + 100, 100 * 1024));
    let after = step.frame_after.ok_or("the failing step lost its frame")?;
    assert_eq!(reader.frame(&after)?, png(failing as u64 + 100, 100 * 1024));
    Ok(())
}

fn three_steps(
    edit: impl Fn(usize, &mut StepBuilder<'_>),
    steps: usize,
    failure: Option<&str>,
) -> Result<TraceReader, TraceError> {
    let mut w = writer(&TraceConfig::new());
    for index in 0..steps {
        let mut step = w.begin_step(action("click"), location(index as u32), ms(0));
        edit(index, &mut step);
        step.end(StepOutcome::Passed, ms(1), real(index as u64 * 1000));
    }
    w.meta_mut().failure = failure.map(str::to_owned);
    w.add_source("tests/ui.rs", format!("{steps}"))?;
    let mut bytes = Vec::new();
    w.write(&mut bytes)?;
    TraceReader::from_bytes(bytes)
}

fn note(text: &str) -> TraceMessage {
    TraceMessage {
        at: ms(0),
        debug: text.to_owned(),
        full_len: None,
        variant: None,
        origin: TraceOrigin::Widget { event: 0 },
    }
}

#[test]
fn compare_reports_the_first_differing_step() -> TestResult {
    let plain = three_steps(|_, _| {}, 3, None)?;
    let changed = three_steps(
        |index, step| {
            if index >= 1 {
                step.message(note("Planted"));
            }
        },
        3,
        None,
    )?;
    let difference = compare(&plain, &changed)?;
    assert_eq!(
        difference,
        Some(Difference::Step(StepDifference {
            index: StepIndex::from_index(1),
            change: StepChange::Changed,
        }))
    );
    assert_eq!(
        difference.map(|d| d.to_string()).as_deref(),
        Some("step 1 differs")
    );
    Ok(())
}

#[test]
fn compare_reports_extra_steps_meta_and_members() -> TestResult {
    let three = three_steps(|_, _| {}, 3, None)?;
    let failed = three_steps(|_, _| {}, 3, Some("boom"))?;
    let four = {
        let mut w = writer(&TraceConfig::new());
        for index in 0..4 {
            w.begin_step(action("click"), location(index), ms(0)).end(
                StepOutcome::Passed,
                ms(1),
                real(0),
            );
        }
        w.add_source("tests/ui.rs", "3".to_owned())?;
        let mut bytes = Vec::new();
        w.write(&mut bytes)?;
        TraceReader::from_bytes(bytes)?
    };
    let only_first = compare(&four, &three)?;
    assert_eq!(
        only_first.as_ref().map(ToString::to_string).as_deref(),
        Some("step 3 is only in the first trace")
    );
    assert_eq!(
        compare(&three, &four)?.map(|d| d.to_string()).as_deref(),
        Some("step 3 is only in the second trace")
    );
    assert_eq!(compare(&three, &failed)?, Some(Difference::Meta));
    let two_source = three_steps(|_, _| {}, 3, None)?;
    assert_eq!(compare(&three, &two_source)?, None);
    let mut w = writer(&TraceConfig::new());
    for index in 0..3 {
        w.begin_step(action("click"), location(index), ms(0)).end(
            StepOutcome::Passed,
            ms(1),
            real(0),
        );
    }
    w.add_source("tests/ui.rs", "changed".to_owned())?;
    let mut bytes = Vec::new();
    w.write(&mut bytes)?;
    let other_source = TraceReader::from_bytes(bytes)?;
    assert_eq!(
        compare(&three, &other_source)?,
        Some(Difference::Member("source/tests/ui.rs".to_owned()))
    );
    Ok(())
}

/// An archive of `members` written with the crate's own packing.
fn archive_of(members: &[(&str, &[u8])]) -> Result<Vec<u8>, TraceError> {
    let members: Vec<Member<'_>> = members
        .iter()
        .map(|(name, bytes)| Member {
            name: (*name).to_owned(),
            bytes,
            packing: Packing::Deflate,
        })
        .collect();
    archive::pack(&members)
}

fn error_of(bytes: Vec<u8>) -> String {
    match TraceReader::from_bytes(bytes) {
        Ok(_) => "opened".to_owned(),
        Err(e) => e.to_string(),
    }
}

fn valid_meta() -> String {
    format!(
        r#"{{"format":1,"written_by":"0.0.1","frames_dropped":0,"trace":{}}}"#,
        serde_json::to_string(&meta()).unwrap_or_default()
    )
}

#[test]
fn bytes_that_are_not_a_zip_are_corrupt() {
    let error = error_of(b"definitely not a zip".to_vec());
    assert!(
        error.starts_with("corrupt archive: not a zip archive: "),
        "{error}"
    );
}

#[test]
fn a_truncated_file_is_corrupt() -> TestResult {
    let bytes = sample(1, 1, 0)?;
    for keep in [bytes.len() / 2, bytes.len() - 1, 10] {
        let error = error_of(bytes[..keep].to_vec());
        assert!(
            error.starts_with("corrupt archive: not a zip archive: "),
            "{keep}: {error}"
        );
    }
    Ok(())
}

#[test]
fn missing_members_are_named() -> TestResult {
    let error = error_of(archive_of(&[("steps.jsonl", b"")])?);
    assert_eq!(error, "corrupt archive: no meta.json member");
    let meta = valid_meta();
    let error = error_of(archive_of(&[("meta.json", meta.as_bytes())])?);
    assert_eq!(error, "corrupt archive: no steps.jsonl member");
    let reader = TraceReader::from_bytes(archive_of(&[
        ("meta.json", meta.as_bytes()),
        ("steps.jsonl", b""),
    ])?)?;
    assert_eq!(
        reader
            .real_timings()
            .err()
            .map(|e| e.to_string())
            .as_deref(),
        Some("corrupt archive: no real.json member")
    );
    Ok(())
}

#[test]
fn bad_lines_are_named_by_member_and_line() -> TestResult {
    let good = TraceReader::from_bytes(sample(1, 1, 0)?)?;
    let steps = good.member("steps.jsonl")?.ok_or("no steps")?;
    let first = steps
        .split(|b| *b == b'\n')
        .next()
        .ok_or("no line")?
        .to_vec();
    let meta = valid_meta();

    let mut broken = first.clone();
    broken.extend_from_slice(b"\n{\"index\": 1, \"kind\"\n");
    let error = error_of(archive_of(&[
        ("meta.json", meta.as_bytes()),
        ("steps.jsonl", &broken),
    ])?);
    assert!(
        error.starts_with("corrupt archive: steps.jsonl line 2: "),
        "{error}"
    );

    let mut repeated = first.clone();
    repeated.push(b'\n');
    repeated.extend_from_slice(&first);
    let error = error_of(archive_of(&[
        ("meta.json", meta.as_bytes()),
        ("steps.jsonl", &repeated),
    ])?);
    assert_eq!(
        error,
        "corrupt archive: steps.jsonl line 2: step 0 where step 1 belongs"
    );

    let error = error_of(archive_of(&[
        ("meta.json", b"{\"format\": 1"),
        ("steps.jsonl", b""),
    ])?);
    assert!(error.starts_with("corrupt archive: meta.json: "), "{error}");
    let error = error_of(archive_of(&[
        ("meta.json", &[0xff, 0xfe]),
        ("steps.jsonl", b""),
    ])?);
    assert!(error.starts_with("corrupt archive: meta.json: "), "{error}");
    Ok(())
}

#[test]
fn a_newer_format_names_its_writer() -> TestResult {
    let meta = br#"{"format": 2, "written_by": "0.9.0", "anything": "else"}"#;
    let error = error_of(archive_of(&[("meta.json", meta)])?);
    assert_eq!(
        error,
        "trace format 2 is newer than this reader (1); it was written by icedwright 0.9.0"
    );
    let zero = br#"{"format": 0, "written_by": "0.0.1"}"#;
    let error = error_of(archive_of(&[("meta.json", zero)])?);
    assert_eq!(error, "corrupt archive: meta.json: format 0 does not exist");
    Ok(())
}

#[test]
fn blobs_are_checked_against_their_hash() -> TestResult {
    let good = TraceReader::from_bytes(sample(1, 1, 0)?)?;
    let tree = good.steps()[0].tree_after;
    let frame = good.steps()[0].frame_after.ok_or("no frame")?;
    let meta = good.member("meta.json")?.ok_or("no meta")?;
    let steps = good.member("steps.jsonl")?.ok_or("no steps")?;
    let tree_member = tree.member();
    let without = archive_of(&[
        ("meta.json", &meta),
        ("steps.jsonl", &steps),
        (tree_member.as_str(), b"- role: something else\n"),
    ])?;
    let reader = TraceReader::from_bytes(without)?;
    let mismatch = reader
        .tree(&tree)
        .err()
        .map(|e| e.to_string())
        .unwrap_or_default();
    assert_eq!(
        mismatch,
        format!(
            "corrupt archive: {tree_member} hashes to {}",
            BlobHash::of(b"- role: something else\n")
        )
    );
    assert_eq!(
        reader.frame(&frame).err().map(|e| e.to_string()),
        Some(format!("missing blob {}", frame.hash))
    );
    Ok(())
}

#[test]
fn a_damaged_member_reports_its_name() -> TestResult {
    let mut bytes = sample(1, 1, 0)?;
    let reader = TraceReader::from_bytes(bytes.clone())?;
    let frame = reader.steps()[0].frame_after.ok_or("no frame")?;
    let stored = reader.frame(&frame)?;
    let at = bytes
        .windows(stored.len())
        .position(|window| window == stored.as_bytes())
        .ok_or("frame bytes not found")?;
    bytes[at + 20] ^= 0xff;
    let damaged = TraceReader::from_bytes(bytes)?;
    let error = damaged
        .frame(&frame)
        .err()
        .map(|e| e.to_string())
        .unwrap_or_default();
    assert!(
        error.starts_with(&format!("corrupt archive: {}: ", frame.member())),
        "{error}"
    );
    Ok(())
}

mod properties {
    use proptest::prelude::*;
    use proptest::test_runner::{Config as ProptestConfig, RngSeed};

    use super::*;

    /// A fixed seed from the test name, as `icedwright_explore::seeded` gives, which this
    /// crate cannot depend on.
    fn seeded(name: &str) -> ProptestConfig {
        let seed = name.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
        });
        ProptestConfig {
            rng_seed: RngSeed::Fixed(seed),
            cases: 64,
            ..ProptestConfig::default()
        }
    }

    #[derive(Debug, Clone)]
    struct Planned {
        action: bool,
        tree: Option<u8>,
        frame: Option<u8>,
        failed: bool,
        messages: Vec<u8>,
    }

    fn planned() -> impl Strategy<Value = Planned> {
        (
            any::<bool>(),
            proptest::option::of(0..4u8),
            proptest::option::of(0..6u8),
            proptest::bool::weighted(0.1),
            proptest::collection::vec(any::<u8>(), 0..3),
        )
            .prop_map(|(action, tree, frame, failed, messages)| Planned {
                action,
                tree,
                frame,
                failed,
                messages,
            })
    }

    fn record(plan: &[Planned], cap: ByteSize, real_offset: u64) -> Result<Vec<u8>, TraceError> {
        let mut w = TraceWriter::new(
            meta(),
            &TraceConfig::new().max_size(cap),
            start(Some(png(99, 2048))),
        );
        for (index, step) in plan.iter().enumerate() {
            let kind = if step.action {
                action("click")
            } else {
                StepKind::Advance { by: ms(10) }
            };
            let mut builder = w.begin_step(kind, location(index as u32), ms(index as u64 * 10));
            for value in &step.messages {
                builder.message(note(&format!(
                    "Message({value}, Instant {{ tv_sec: 10, tv_nsec: {value} }})"
                )));
            }
            if let Some(tree) = step.tree {
                builder.tree(format!("- tree: {tree}\n"));
            }
            if let Some(frame) = step.frame {
                builder.frame(png(u64::from(frame), 2048));
            }
            let outcome = if step.failed {
                StepOutcome::Failed {
                    message: "failed".to_owned(),
                }
            } else {
                StepOutcome::Passed
            };
            builder.end(
                outcome,
                ms(index as u64 * 10 + 5),
                real(real_offset + index as u64),
            );
        }
        let mut bytes = Vec::new();
        w.write(&mut bytes)?;
        Ok(bytes)
    }

    proptest! {
        #![proptest_config(seeded("tests::properties::random_steps_round_trip"))]
        #[test]
        fn random_steps_round_trip(
            plan in proptest::collection::vec(planned(), 0..24),
            cap_kib in prop_oneof![Just(64u64), 6u64..20],
        ) {
            let cap = ByteSize::kib(cap_kib);
            let first = record(&plan, cap, 0)?;
            let second = record(&plan, cap, 0)?;
            prop_assert_eq!(&first, &second);

            let reader = TraceReader::from_bytes(first)?;
            let other = TraceReader::from_bytes(record(&plan, cap, 777)?)?;
            prop_assert_eq!(compare(&reader, &other)?, None);

            prop_assert_eq!(reader.steps().len(), plan.len());
            let last = plan.len().checked_sub(1);
            for (step, planned) in reader.steps().iter().zip(&plan) {
                prop_assert_eq!(step.outcome.is_failure(), planned.failed);
                prop_assert_eq!(step.messages.len(), planned.messages.len());
                for message in &step.messages {
                    prop_assert!(message.debug.contains("@+0."), "{}", message.debug);
                }
                reader.tree(&step.tree_before)?;
                reader.tree(&step.tree_after)?;
                for frame in step.frame_before.iter().chain(&step.frame_after) {
                    reader.frame(frame)?;
                }
                let index = step.index.get() as usize;
                if Some(index) == last && planned.frame.is_some() {
                    prop_assert!(step.frame_after.is_some(), "the last step keeps its frame");
                }
            }
            let timings = reader.real_timings()?;
            prop_assert_eq!(timings.steps.len(), plan.len());
        }
    }
}
