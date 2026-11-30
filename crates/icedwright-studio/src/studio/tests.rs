//! Studio's update against mocked services: each call it makes and each answer it handles.

use std::sync::Arc;
use std::time::Duration;

use futures::StreamExt as _;
use iced::keyboard::key::Named;
use icedwright_insight::out_dir::OutDirs;
use mockall::predicate::eq;

use super::*;
use crate::coverage::MockCoverageSource;
use crate::fixture;
use crate::headed::MockHeadedListener;
use crate::review::MockPendingSnapshots;
use crate::runner::{MockTestRunner, RunEvent, TestCase};
use crate::services::{
    FoundTrace, MockDesktop, MockExports, MockLiveApp, MockRemoteConnector, MockSourceWatcher,
    MockTraceSource, SaveAnswer,
};
use crate::viewer::{DetailTab, SnapshotTab};

struct Mocks {
    traces: MockTraceSource,
    remote: MockRemoteConnector,
    headed: MockHeadedListener,
    snapshots: MockPendingSnapshots,
    coverage: MockCoverageSource,
    exports: MockExports,
    desktop: MockDesktop,
    runner: MockTestRunner,
    watcher: MockSourceWatcher,
}

impl Mocks {
    fn new() -> Self {
        let mut snapshots = MockPendingSnapshots::new();
        snapshots
            .expect_default_out_dir()
            .returning(|| PathBuf::from("target/icedwright"));
        let mut exports = MockExports::new();
        exports.expect_root().returning(|| PathBuf::from("out"));
        let mut traces = MockTraceSource::new();
        traces
            .expect_discover()
            .returning(|_| async { Ok(Vec::new()) }.boxed());
        Self {
            traces,
            remote: MockRemoteConnector::new(),
            headed: MockHeadedListener::new(),
            snapshots,
            coverage: MockCoverageSource::new(),
            exports,
            desktop: MockDesktop::new(),
            runner: MockTestRunner::new(),
            watcher: MockSourceWatcher::new(),
        }
    }

    fn studio(self, start: StartMode) -> Studio {
        let services = Services {
            traces: Arc::new(self.traces),
            remote: Arc::new(self.remote),
            headed: Arc::new(self.headed),
            snapshots: Arc::new(self.snapshots),
            coverage: Arc::new(self.coverage),
            exports: Arc::new(self.exports),
            desktop: Arc::new(self.desktop),
            runner: Arc::new(self.runner),
            watcher: Arc::new(self.watcher),
            dirs: OutDirs {
                out: PathBuf::from("out"),
                traces: PathBuf::from("out/traces"),
            },
        };
        Studio::new(services, start, Appearance::Light).0
    }
}

fn pending_entry(snapshot: &str) -> Arc<ReviewEntry> {
    Arc::new(ReviewEntry {
        snapshot: icedwright::snapshot::review::PendingSnapshot {
            dir: PathBuf::from("out/snapshots-failed/t").join(snapshot),
            record: icedwright::snapshot::review::PendingRecord {
                baseline: PathBuf::from("tests/screenshots").join(format!("{snapshot}.png")),
                test: "ui::t".to_owned(),
                snapshot: snapshot.to_owned(),
                variant: String::new(),
                kind: "new".to_owned(),
                changed: None,
                total: None,
                max_diff_pixels: 0,
                max_diff_ratio: 0.0,
                baseline_hash: None,
            },
        },
        baseline: None,
        actual: None,
        diff: None,
    })
}

fn pending(names: &[&str]) -> Pending {
    Pending {
        out_dir: PathBuf::from("out"),
        visual: names.iter().map(|n| pending_entry(n)).collect(),
        semantic: 2,
    }
}

#[test]
fn review_lists_the_given_directory_and_accepts_the_chosen_snapshot() {
    let mut mocks = Mocks::new();
    mocks
        .snapshots
        .expect_list()
        .with(eq(PathBuf::from("out")))
        .times(2)
        .returning(|_| async { Ok(pending(&["a", "b"])) }.boxed());
    mocks
        .snapshots
        .expect_accept()
        .withf(|entry| entry.record.snapshot == "b")
        .times(1)
        .returning(|_| async { Ok(()) }.boxed());
    let mut studio = mocks.studio(StartMode::Review(Some(PathBuf::from("out"))));
    assert_eq!(studio.mode(), Mode::Review);
    assert!(studio.review().loading);
    let _ = studio.update(Message::PendingLoaded(Ok(Arc::new(pending(&["a", "b"])))));
    assert!(!studio.review().loading);
    let _ = studio.update(Message::SelectPending(1));
    let _ = studio.update(Message::Accept);
    assert!(studio.review().deciding);
    let _ = studio.update(Message::Accept);
    let _ = studio.update(Message::Decided {
        snapshot: "ui::t b".to_owned(),
        accepted: true,
        result: Ok(()),
    });
    assert!(!studio.review().deciding);
    assert_eq!(studio.review().status.as_deref(), Some("Accepted ui::t b"));
}

#[test]
fn rejecting_calls_reject_and_a_refusal_is_reported() {
    let mut mocks = Mocks::new();
    mocks
        .snapshots
        .expect_reject()
        .times(1)
        .returning(|_| async { Ok(()) }.boxed());
    mocks.snapshots.expect_accept().never();
    let mut studio = mocks.studio(StartMode::Empty);
    let _ = studio.update(Message::PendingLoaded(Ok(Arc::new(pending(&["a"])))));
    let _ = studio.update(Message::Reject);
    let _ = studio.update(Message::Decided {
        snapshot: "ui::t a".to_owned(),
        accepted: true,
        result: Err(StudioError::Review(
            "baselines are not accepted with CI set".to_owned(),
        )),
    });
    assert!(
        studio
            .review()
            .error
            .as_deref()
            .is_some_and(|e| e.contains("CI set"))
    );
    assert_eq!(studio.review().status, None);
}

#[test]
fn a_decision_waits_for_the_list_to_reload_after_the_last_one() {
    let mut mocks = Mocks::new();
    mocks
        .snapshots
        .expect_list()
        .times(1)
        .returning(|_| async { Ok(pending(&["b"])) }.boxed());
    mocks
        .snapshots
        .expect_accept()
        .withf(|entry| entry.record.snapshot == "a")
        .times(1)
        .returning(|_| async { Ok(()) }.boxed());
    let mut studio = mocks.studio(StartMode::Empty);
    let _ = studio.update(Message::PendingLoaded(Ok(Arc::new(pending(&["a", "b"])))));
    let _ = studio.update(Message::Accept);
    let _ = studio.update(Message::Decided {
        snapshot: "ui::t a".to_owned(),
        accepted: true,
        result: Ok(()),
    });
    let _ = studio.update(Message::Accept);
    assert!(!studio.review().deciding);
}

#[test]
fn deciding_with_nothing_pending_does_nothing() {
    let mut mocks = Mocks::new();
    mocks.snapshots.expect_accept().never();
    mocks.snapshots.expect_reject().never();
    let mut studio = mocks.studio(StartMode::Empty);
    let _ = studio.update(Message::Accept);
    let _ = studio.update(Message::Reject);
    assert!(!studio.review().deciding);
}

#[test]
fn a_shorter_list_keeps_the_selection_in_range() {
    let mut studio = Mocks::new().studio(StartMode::Empty);
    let _ = studio.update(Message::PendingLoaded(Ok(Arc::new(pending(&["a", "b"])))));
    let _ = studio.update(Message::SelectPending(1));
    let _ = studio.update(Message::PendingLoaded(Ok(Arc::new(pending(&["a"])))));
    assert_eq!(studio.review().selected, 0);
}

#[test]
fn coverage_reads_the_file_and_reports_a_bad_one() {
    let mut mocks = Mocks::new();
    mocks
        .coverage
        .expect_read()
        .with(eq(std::path::Path::new("merged.json")))
        .times(1)
        .returning(|_| async { Ok(b"{}".to_vec()) }.boxed());
    let mut studio = mocks.studio(StartMode::Coverage(PathBuf::from("merged.json")));
    assert_eq!(studio.mode(), Mode::Coverage);
    assert!(studio.coverage().loading);
    assert_eq!(studio.coverage().path, "merged.json");
    let _ = studio.update(Message::CoverageLoaded(
        CoverageReport::load(b"{}")
            .map(Arc::new)
            .map_err(StudioError::from),
    ));
    assert!(!studio.coverage().loading);
    assert!(studio.coverage().error.is_some());
    assert!(studio.coverage().report.is_none());
}

#[test]
fn opening_coverage_needs_a_path() {
    let mut mocks = Mocks::new();
    mocks.coverage.expect_read().never();
    let mut studio = mocks.studio(StartMode::Empty);
    let _ = studio.update(Message::CoveragePathChanged("  ".to_owned()));
    let _ = studio.update(Message::OpenCoverage);
    assert!(studio.coverage().error.is_some());
}

fn loaded() -> Result<Arc<TraceModel>, StudioError> {
    Ok(Arc::new(TraceModel::load(fixture::trace_bytes()?)?))
}

/// Studio with the fixture trace open, as if read from `t.iwtrace`.
fn with_trace(mocks: Mocks) -> Result<Studio, StudioError> {
    let mut studio = mocks.studio(StartMode::Empty);
    studio.trace.path = Some(PathBuf::from("traces/t.iwtrace"));
    let _ = studio.update(Message::TraceLoaded(loaded()));
    Ok(studio)
}

#[test]
fn starting_on_a_trace_reads_it_and_opens_at_the_first_failure() -> Result<(), StudioError> {
    let mut mocks = Mocks::new();
    mocks
        .traces
        .expect_read()
        .with(eq(std::path::Path::new("t.iwtrace")))
        .times(1)
        .returning(|_| async { Ok(Vec::new()) }.boxed());
    let mut studio = mocks.studio(StartMode::Trace(PathBuf::from("t.iwtrace")));
    assert!(studio.trace().loading);
    let _ = studio.update(Message::TraceLoaded(loaded()));
    assert!(!studio.trace().loading);
    assert_eq!(studio.trace().viewer.selected, 2);
    assert_eq!(studio.title(), "fixture::adds_an_item - icedwright studio");
    Ok(())
}

#[test]
fn the_open_field_reads_the_trace_it_names_and_needs_a_path() {
    let mut mocks = Mocks::new();
    mocks
        .traces
        .expect_read()
        .with(eq(std::path::Path::new("a.iwtrace")))
        .times(1)
        .returning(|_| async { Ok(Vec::new()) }.boxed());
    let mut studio = mocks.studio(StartMode::Empty);
    let _ = studio.update(Message::OpenTrace);
    assert!(
        studio.trace().error.is_some(),
        "an empty field is explained"
    );
    let _ = studio.update(Message::TracePathChanged(" a.iwtrace ".to_owned()));
    let _ = studio.update(Message::OpenTrace);
    assert!(studio.trace().loading);
    assert_eq!(studio.trace().error, None);
}

#[test]
fn a_trace_that_does_not_load_shows_why() {
    let mut studio = Mocks::new().studio(StartMode::Empty);
    let _ = studio.update(Message::TraceLoaded(Err(StudioError::Trace(
        "trace format 2 is newer than this reader (1); it was written by icedwright 9.0.0"
            .to_owned(),
    ))));
    assert!(
        studio
            .trace()
            .error
            .as_deref()
            .is_some_and(|e| e.contains("icedwright 9.0.0"))
    );
}

#[test]
fn selecting_a_step_clamps_and_clears_the_pick() -> Result<(), StudioError> {
    let mut studio = with_trace(Mocks::new())?;
    let _ = studio.update(Message::Trace(ViewerMessage::Snapshot(SnapshotTab::After)));
    let _ = studio.update(Message::Trace(ViewerMessage::FramePressed(
        icedwright_types::Point::new(20.0, 50.0),
    )));
    assert!(studio.trace().viewer.picked.is_some());
    assert_eq!(studio.trace().viewer.tab, DetailTab::Locator);
    let _ = studio.update(Message::Trace(ViewerMessage::Select(99)));
    assert_eq!(studio.trace().viewer.selected, 2);
    assert!(studio.trace().viewer.picked.is_none());
    Ok(())
}

fn key(named: Named) -> Message {
    Message::Key(Key::Named(named), Modifiers::empty())
}

#[test]
fn keys_move_between_steps_and_snapshots_on_the_trace_viewer() -> Result<(), StudioError> {
    let mut studio = with_trace(Mocks::new())?;
    let _ = studio.update(key(Named::Home));
    assert_eq!(studio.trace().viewer.selected, 0);
    let _ = studio.update(key(Named::ArrowDown));
    assert_eq!(studio.trace().viewer.selected, 1);
    let _ = studio.update(key(Named::End));
    assert_eq!(studio.trace().viewer.selected, 2);
    let _ = studio.update(key(Named::ArrowUp));
    assert_eq!(studio.trace().viewer.selected, 1);
    let _ = studio.update(Message::Key(Key::Character("f".into()), Modifiers::empty()));
    assert_eq!(studio.trace().viewer.selected, 2, "the failing step");
    let _ = studio.update(Message::Key(Key::Character("3".into()), Modifiers::empty()));
    assert_eq!(studio.trace().viewer.snapshot, SnapshotTab::After);
    let _ = studio.update(Message::Key(Key::Character("p".into()), Modifiers::empty()));
    assert!(studio.trace().viewer.picking);
    let _ = studio.update(key(Named::Escape));
    assert!(!studio.trace().viewer.picking);
    Ok(())
}

#[test]
fn the_shortcuts_panel_and_theme_follow_their_keys() {
    let mut studio = Mocks::new().studio(StartMode::Empty);
    let _ = studio.update(Message::Key(Key::Character("?".into()), Modifiers::SHIFT));
    assert!(studio.shows_shortcuts());
    let _ = studio.update(key(Named::Escape));
    assert!(!studio.shows_shortcuts(), "Escape closes the panel");
    let _ = studio.update(Message::Key(
        Key::Character("d".into()),
        Modifiers::CTRL | Modifiers::SHIFT,
    ));
    assert_eq!(studio.appearance(), Appearance::Dark);
    let _ = studio.update(Message::ToggleTheme);
    assert_eq!(studio.appearance(), Appearance::Light);
    let _ = studio.update(Message::Key(Key::Character("6".into()), Modifiers::CTRL));
    assert_eq!(studio.mode(), Mode::Coverage);
}

#[test]
fn copy_names_what_it_copied_and_explains_when_there_is_nothing() -> Result<(), StudioError> {
    let mut empty = Mocks::new().studio(StartMode::Empty);
    let _ = empty.update(Message::Copy);
    assert_eq!(empty.notice().map(|n| n.tone), Some(Tone::Warning));

    let mut studio = with_trace(Mocks::new())?;
    let _ = studio.update(Message::Trace(ViewerMessage::Select(1)));
    let _ = studio.update(Message::Copy);
    let notice = studio.notice().map(|n| n.text.clone()).unwrap_or_default();
    assert_eq!(
        notice,
        "Copied ui.locate(&sel!(\"role=button[name=\\\"Add\\\"]\"))"
    );
    let _ = studio.update(Message::Dismiss);
    assert_eq!(studio.notice(), None);
    Ok(())
}

#[test]
fn saving_asks_where_suggesting_beside_the_trace_then_writes_there() -> Result<(), StudioError> {
    let mut mocks = Mocks::new();
    for suggested in [
        "traces/t.exports/step-002-after.png",
        "traces/t.exports/steps.md",
    ] {
        mocks
            .desktop
            .expect_save_as()
            .with(eq(PathBuf::from(suggested)))
            .times(1)
            .returning(|path| async move { Ok(SaveAnswer::Chosen(path)) }.boxed());
    }
    for written in ["chosen/after.png", "default/after.png"] {
        mocks
            .exports
            .expect_write()
            .withf(move |path, contents| {
                path == std::path::Path::new(written) && matches!(contents, Contents::Frame(_))
            })
            .times(1)
            .returning(|path, _| async move { Ok(path) }.boxed());
    }
    mocks
        .desktop
        .expect_open_folder()
        .with(eq(PathBuf::from("chosen")))
        .times(1)
        .returning(|_| async { Ok(()) }.boxed());
    let mut studio = with_trace(mocks)?;
    let _ = studio.update(Message::Trace(ViewerMessage::Select(1)));
    let _ = studio.update(Message::Trace(ViewerMessage::Snapshot(SnapshotTab::After)));
    let save = studio.update(Message::SaveFrame);
    assert_eq!(
        studio.notice().map(|n| n.text.as_str()),
        Some("Choosing where to save...")
    );
    let export = studio.update(Message::ExportSteps);
    let _ = (save, export);
    let frame = studio.trace().steps()[1]
        .frame_after
        .clone()
        .ok_or(StudioError::NotBuilt("the fixture has a frame"))?;
    let answer = |answer: SaveAnswer| Message::SaveTo {
        answer: Ok(answer),
        contents: Contents::Frame(frame.clone()),
        suggested: PathBuf::from("default/after.png"),
    };
    let _ = studio.update(answer(SaveAnswer::Cancelled));
    assert_eq!(studio.notice().map(|n| n.text.as_str()), Some("Not saved"));
    let _ = studio.update(answer(SaveAnswer::NoDialog));
    let _ = studio.update(answer(SaveAnswer::Chosen(PathBuf::from(
        "chosen/after.png",
    ))));
    let _ = studio.update(Message::Saved(Ok(PathBuf::from("chosen/after.png"))));
    assert_eq!(
        studio.notice().map(|n| n.text.as_str()),
        Some("Saved chosen/after.png")
    );
    let folder = studio.notice().and_then(|n| n.path.clone());
    assert_eq!(folder, Some(PathBuf::from("chosen/after.png")));
    let _ = studio.update(Message::OpenFolder(PathBuf::from("chosen")));
    let _ = studio.update(Message::Saved(Err(StudioError::Io {
        path: "x".to_owned(),
        reason: "read-only".to_owned(),
    })));
    assert_eq!(studio.notice().map(|n| n.tone), Some(Tone::Danger));
    Ok(())
}

#[test]
fn attaching_connects_then_snapshots() {
    let mut mocks = Mocks::new();
    mocks
        .remote
        .expect_connect()
        .with(eq(Some(PathBuf::from("/run/a.sock"))))
        .times(1)
        .returning(|_| async { Err(StudioError::Remote("refused".to_owned())) }.boxed());
    let mut studio = mocks.studio(StartMode::Attach {
        socket: Some(PathBuf::from("/run/a.sock")),
    });
    assert!(studio.inspector().busy);
    assert_eq!(studio.inspector().socket, "/run/a.sock");

    let mut live = MockLiveApp::new();
    live.expect_snapshot()
        .times(1)
        .returning(|| async { Err(StudioError::Remote("gone".to_owned())) }.boxed());
    let _ = studio.update(Message::Connected(Ok(LiveHandle(Arc::new(live)))));
    assert!(studio.inspector().busy);
    let _ = studio.update(Message::Snapshot(Err(StudioError::Remote(
        "gone".to_owned(),
    ))));
    assert_eq!(studio.inspector().error.as_deref(), Some("gone"));
}

#[test]
fn a_failed_attach_is_reported() {
    let mut studio = Mocks::new().studio(StartMode::Empty);
    let _ = studio.update(Message::Connected(Err(StudioError::Remote(
        "no running app".to_owned(),
    ))));
    assert_eq!(studio.inspector().error.as_deref(), Some("no running app"));
    assert!(studio.inspector().live.is_none());
}

#[test]
fn recording_needs_an_attached_app() {
    let mut studio = Mocks::new().studio(StartMode::Empty);
    let _ = studio.update(Message::StartRecording);
    assert!(!studio.recorder().recording);
    assert!(studio.recorder().error.is_some());
}

#[test]
fn recording_asks_the_app_and_reports_a_refusal() {
    let mut studio = Mocks::new().studio(StartMode::Empty);
    let mut live = MockLiveApp::new();
    live.expect_record()
        .times(1)
        .returning(|| async { Err(StudioError::NotBuilt("refused")) }.boxed());
    studio.inspector.live = Some(LiveHandle(Arc::new(live)));
    let _ = studio.update(Message::StartRecording);
    assert!(studio.recorder().recording);
    let _ = studio.update(Message::RecordingFailed(StudioError::NotBuilt("refused")));
    assert!(!studio.recorder().recording);
    assert_eq!(studio.recorder().error.as_deref(), Some("refused"));
}

fn connected(connection: ConnectionId, step_mode: bool, slow_mo: Option<Duration>) -> HeadedEvent {
    HeadedEvent::Connected {
        connection,
        test: "ui::adds".to_owned(),
        step_mode,
        slow_mo,
        frame: None,
        tree: Arc::new(SemanticTree::default()),
    }
}

fn step_event(connection: ConnectionId) -> Result<HeadedEvent, StudioError> {
    let model = loaded()?;
    let step = model
        .steps
        .first()
        .cloned()
        .ok_or_else(|| StudioError::Trace("no step".to_owned()))?;
    Ok(HeadedEvent::Step {
        connection,
        step: Box::new(step),
    })
}

fn paused(connection: ConnectionId) -> HeadedEvent {
    HeadedEvent::Paused {
        connection,
        at: PausedAt {
            next: Some("tests/ui.rs:9".to_owned()),
            label: Some("click role=button[name=\"Add\"]".to_owned()),
            locator: Some("role=button[name=\"Add\"]".to_owned()),
            target: None,
            depth: 0,
        },
    }
}

fn expect_listen(mocks: &mut Mocks, times: usize) {
    mocks
        .headed
        .expect_listen()
        .times(times)
        .returning(|| futures::stream::empty().boxed());
}

#[test]
fn showing_headed_from_any_start_listens_once() {
    let mut mocks = Mocks::new();
    expect_listen(&mut mocks, 1);
    let mut studio = mocks.studio(StartMode::Empty);
    assert_eq!(studio.headed().listener, Listener::Off);
    let _ = studio.update(Message::Key(Key::Character("2".into()), Modifiers::CTRL));
    assert_eq!(studio.headed().listener, Listener::Starting);
    let _ = studio.update(Message::Key(Key::Character("1".into()), Modifiers::CTRL));
    let _ = studio.update(Message::Key(Key::Character("2".into()), Modifiers::CTRL));
    let socket = PathBuf::from("/run/user/1/icedwright/studio.sock");
    let _ = studio.update(Message::Headed(HeadedEvent::Listening(socket.clone())));
    assert_eq!(studio.headed().listener, Listener::Listening(socket));
}

#[test]
fn a_socket_that_cannot_open_is_shown_with_its_cause_and_retried() {
    let mut mocks = Mocks::new();
    expect_listen(&mut mocks, 2);
    let mut studio = mocks.studio(StartMode::Headed);
    let cause = "The headed socket path /tmp/x/studio.sock is 140 bytes";
    let _ = studio.update(Message::Headed(HeadedEvent::Failed(StudioError::Headed(
        cause.to_owned(),
    ))));
    assert_eq!(studio.headed().listener, Listener::Failed(cause.to_owned()));
    assert_eq!(studio.headed().error, None);
    let _ = studio.update(Message::Listen);
    assert_eq!(studio.headed().listener, Listener::Starting);
    let _ = studio.update(Message::Headed(HeadedEvent::Listening(PathBuf::from("s"))));
    let _ = studio.update(Message::Headed(HeadedEvent::Failed(StudioError::Headed(
        "a test sent a bad frame".to_owned(),
    ))));
    assert_eq!(
        studio.headed().listener,
        Listener::Listening(PathBuf::from("s"))
    );
    assert_eq!(
        studio.headed().error.as_deref(),
        Some("a test sent a bad frame")
    );
}

#[test]
fn the_workspace_tests_are_listed_and_run_headed_with_each_outcome() {
    let mut mocks = Mocks::new();
    let adds = TestCase::new("examples-todo::first_test", "adds_an_item");
    let removes = TestCase::new("examples-todo::first_test", "removes_an_item");
    mocks
        .runner
        .expect_list()
        .times(1)
        .returning(|| async { Ok(Vec::new()) }.boxed());
    let only = adds.clone();
    mocks
        .runner
        .expect_run()
        .withf(move |request| request.tests == [only.clone()] && request.step)
        .times(1)
        .returning(|_| futures::stream::empty().boxed());
    expect_listen(&mut mocks, 1);
    let mut studio = mocks.studio(StartMode::Empty);
    let _ = studio.update(Message::ListTests);
    assert!(studio.headed().workspace.listing);
    let _ = studio.update(Message::ListTests);
    let _ = studio.update(Message::TestsListed(Ok(vec![
        adds.clone(),
        removes.clone(),
    ])));
    let _ = studio.update(Message::TestFilter("adds".to_owned()));
    assert_eq!(studio.headed().workspace.visible(), [&adds]);
    let _ = studio.update(Message::StepThrough(true));
    let _ = studio.update(Message::RunTests(Some(adds.clone())));
    let workspace = &studio.headed().workspace;
    assert_eq!(
        workspace.running.as_deref(),
        Some(
            "ICEDWRIGHT_HEADED=step cargo nextest run --workspace --no-fail-fast -E \
             '(binary_id(=examples-todo::first_test) & test(=adds_an_item))'"
        )
    );
    assert_eq!(workspace.results.get(&adds), Some(&TestResult::Running));
    let _ = studio.update(Message::RunTests(None));
    let _ = studio.update(Message::Ran(RunEvent::Ended {
        test: adds.clone(),
        passed: false,
    }));
    let _ = studio.update(Message::Ran(RunEvent::Finished { success: false }));
    let workspace = &studio.headed().workspace;
    assert_eq!(workspace.results.get(&adds), Some(&TestResult::Failed));
    assert_eq!(workspace.results.get(&removes), None);
    assert_eq!(workspace.running, None);
    assert!(workspace.last_command.is_some());
    assert_eq!(studio.notice().map(|n| n.tone), Some(Tone::Danger));
}

#[test]
fn runs_stop_rerun_their_failures_follow_the_sources_and_keep_their_output() {
    let mut mocks = Mocks::new();
    let adds = TestCase::new("examples-todo::first_test", "adds_an_item");
    let removes = TestCase::new("examples-todo::first_test", "removes_an_item");
    let only_failed = removes.clone();
    mocks
        .runner
        .expect_run()
        .withf(|request| request.tests.is_empty())
        .times(3)
        .returning(|_| futures::stream::pending().boxed());
    mocks
        .runner
        .expect_run()
        .withf(move |request| request.tests == [only_failed.clone()])
        .times(1)
        .returning(|_| futures::stream::pending().boxed());
    mocks
        .watcher
        .expect_watch()
        .times(1)
        .returning(|| futures::stream::pending().boxed());
    expect_listen(&mut mocks, 1);
    let mut studio = mocks.studio(StartMode::Empty);
    let _ = studio.update(Message::TestsListed(Ok(vec![
        adds.clone(),
        removes.clone(),
    ])));
    let _ = studio.update(Message::RunTests(None));
    assert!(studio.headed().workspace.run_handle.is_some());
    let _ = studio.update(Message::Ran(RunEvent::Output {
        test: None,
        line: "error[E0425]: cannot find value".to_owned(),
    }));
    let _ = studio.update(Message::Ran(RunEvent::Output {
        test: Some(removes.clone()),
        line: "thread panicked".to_owned(),
    }));
    let _ = studio.update(Message::StopRun);
    let workspace = &studio.headed().workspace;
    assert_eq!(workspace.running, None);
    assert!(workspace.run_handle.is_none());
    assert!(
        workspace.results.is_empty(),
        "a stopped run leaves no outcome"
    );
    assert_eq!(workspace.output, ["error[E0425]: cannot find value"]);
    assert_eq!(workspace.test_output.get(&removes).map(Vec::len), Some(1));
    let _ = studio.update(Message::SelectTest(removes.clone()));
    assert!(studio.headed().show_output);

    let _ = studio.update(Message::RunTests(None));
    let _ = studio.update(Message::Ran(RunEvent::Ended {
        test: adds.clone(),
        passed: true,
    }));
    let _ = studio.update(Message::Ran(RunEvent::Ended {
        test: removes.clone(),
        passed: false,
    }));
    let _ = studio.update(Message::Watch(true));
    let _ = studio.update(Message::SourcesChanged);
    assert!(
        studio.headed().workspace.rerun_pending,
        "a change during a run waits for it"
    );
    let _ = studio.update(Message::Ran(RunEvent::Finished { success: false }));
    assert!(
        studio.headed().workspace.running.is_some(),
        "the change reran it"
    );
    let _ = studio.update(Message::Ran(RunEvent::Ended {
        test: removes.clone(),
        passed: false,
    }));
    let _ = studio.update(Message::Ran(RunEvent::Finished { success: false }));
    let _ = studio.update(Message::RerunFailed);
    assert_eq!(
        studio.headed().workspace.results.get(&removes),
        Some(&TestResult::Running)
    );
    assert_eq!(
        studio.headed().workspace.results.get(&adds),
        None,
        "a test the last run never reported on did not run"
    );
    let _ = studio.update(Message::Watch(false));
    assert!(studio.headed().workspace.watch_handle.is_none());
}

#[test]
fn a_retried_test_keeps_running_until_its_last_attempt_decides() {
    let output = include_str!("../../../icedwright-insight/fixtures/nextest/leak-fail-retries.txt");
    let test = |name: &str| TestCase::new("nxretry", format!("tests::{name}"));
    let mut mocks = Mocks::new();
    mocks
        .runner
        .expect_run()
        .times(1)
        .returning(|_| futures::stream::pending().boxed());
    expect_listen(&mut mocks, 1);
    let mut studio = mocks.studio(StartMode::Empty);
    let _ = studio.update(Message::TestsListed(Ok([
        "steady", "flaky", "broken", "leaky",
    ]
    .map(test)
    .to_vec())));
    let _ = studio.update(Message::RunTests(None));
    let mut reader = crate::runner::OutputReader::default();
    let mut flaky_after_first_attempt = None;
    for line in output.lines() {
        for event in reader.read(line) {
            let _ = studio.update(Message::Ran(event));
        }
        if line.starts_with("   DELAY 2/3") && line.ends_with("tests::flaky") {
            flaky_after_first_attempt = studio
                .headed()
                .workspace
                .results
                .get(&test("flaky"))
                .copied();
        }
    }
    let _ = studio.update(Message::Ran(RunEvent::Finished { success: false }));
    assert_eq!(flaky_after_first_attempt, Some(TestResult::Running));
    let results = &studio.headed().workspace.results;
    assert_eq!(results.get(&test("steady")), Some(&TestResult::Passed));
    assert_eq!(results.get(&test("flaky")), Some(&TestResult::Passed));
    assert_eq!(results.get(&test("broken")), Some(&TestResult::Failed));
    assert_eq!(results.get(&test("leaky")), Some(&TestResult::Failed));
}

#[test]
fn a_finished_headed_run_saves_as_a_trace_beside_the_headed_exports() -> Result<(), StudioError> {
    let mut mocks = Mocks::new();
    expect_reply(&mut mocks, ConnectionId(0), HeadedReply::Ack, 1);
    mocks
        .desktop
        .expect_save_as()
        .withf(|path| path.starts_with("out") && path.extension().is_some_and(|e| e == "iwtrace"))
        .times(1)
        .returning(|_| async { Ok(SaveAnswer::Cancelled) }.boxed());
    let mut studio = mocks.studio(StartMode::Empty);
    let _ = studio.update(Message::Headed(connected(ConnectionId(0), false, None)));
    let _ = studio.update(Message::Headed(step_event(ConnectionId(0))?));
    let _ = studio.update(Message::SaveTrace);
    Ok(())
}

#[test]
fn a_finished_headed_test_opens_as_a_trace_with_its_steps() -> Result<(), StudioError> {
    let mut mocks = Mocks::new();
    expect_reply(&mut mocks, ConnectionId(0), HeadedReply::Ack, 1);
    let mut studio = mocks.studio(StartMode::Empty);
    let _ = studio.update(Message::Headed(connected(ConnectionId(0), false, None)));
    let _ = studio.update(Message::Headed(step_event(ConnectionId(0))?));
    let _ = studio.update(Message::Headed(HeadedEvent::Finished {
        connection: ConnectionId(0),
        failure: Some("boom".to_owned()),
    }));
    let _ = studio.update(Message::OpenAsTrace);
    assert_eq!(studio.mode(), Mode::Trace);
    let model = studio.trace().model.clone();
    assert_eq!(model.as_ref().map(|m| m.steps.len()), Some(1));
    assert_eq!(
        model.and_then(|m| m.meta.failure.clone()).as_deref(),
        Some("boom")
    );
    Ok(())
}

#[test]
fn traces_open_from_the_dialog_a_drop_or_the_recent_list() {
    let mut mocks = Mocks::new();
    mocks
        .desktop
        .expect_pick_trace()
        .with(eq(PathBuf::from("out/traces")))
        .times(1)
        .returning(|_| async { Ok(None) }.boxed());
    for path in ["picked.iwtrace", "dropped.iwtrace", "recent.iwtrace"] {
        mocks
            .traces
            .expect_read()
            .withf(move |p| p == std::path::Path::new(path))
            .times(1)
            .returning(|_| async { Ok(Vec::new()) }.boxed());
    }
    let mut studio = mocks.studio(StartMode::Empty);
    let _ = studio.update(Message::Key(Key::Character("o".into()), Modifiers::CTRL));
    let _ = studio.update(Message::TracePicked(Ok(None)));
    assert_eq!(studio.trace().path, None);
    let _ = studio.update(Message::TracePicked(Ok(Some(PathBuf::from(
        "picked.iwtrace",
    )))));
    assert_eq!(studio.trace().path, Some(PathBuf::from("picked.iwtrace")));
    let _ = studio.update(Message::FileDropped(PathBuf::from("notes.txt")));
    assert_eq!(studio.notice().map(|n| n.tone), Some(Tone::Warning));
    let _ = studio.update(Message::FileDropped(PathBuf::from("dropped.iwtrace")));
    assert_eq!(studio.trace().path, Some(PathBuf::from("dropped.iwtrace")));
    let found = FoundTrace {
        path: PathBuf::from("recent.iwtrace"),
        written: Some(std::time::UNIX_EPOCH + Duration::from_secs(120)),
        failed: Some(true),
    };
    let _ = studio.update(Message::TracesFound(Ok(vec![found.clone()])));
    assert_eq!(studio.trace().recent, [found]);
    let _ = studio.update(Message::OpenPath(PathBuf::from("recent.iwtrace")));
    assert!(studio.trace().loading);
}

fn expect_reply(mocks: &mut Mocks, connection: ConnectionId, reply: HeadedReply, times: usize) {
    mocks
        .headed
        .expect_reply()
        .with(eq(connection), eq(reply))
        .times(times)
        .returning(|_, _| async { Ok(()) }.boxed());
}

#[test]
fn headed_mode_listens_and_acknowledges_each_frame() -> Result<(), StudioError> {
    let mut mocks = Mocks::new();
    mocks
        .headed
        .expect_listen()
        .times(1)
        .returning(|| futures::stream::empty().boxed());
    expect_reply(&mut mocks, ConnectionId(0), HeadedReply::Ack, 1);
    let mut studio = mocks.studio(StartMode::Headed);
    assert_eq!(studio.mode(), Mode::Headed);
    let _ = studio.update(Message::Headed(connected(ConnectionId(0), false, None)));
    let _ = studio.update(Message::Headed(step_event(ConnectionId(0))?));
    assert_eq!(studio.headed().steps().len(), 1);
    assert_eq!(studio.headed().viewer.selected, 0, "following the new step");
    Ok(())
}

#[test]
fn every_headed_step_stays_reviewable_and_reviewing_stops_following() -> Result<(), StudioError> {
    let mut mocks = Mocks::new();
    expect_reply(&mut mocks, ConnectionId(0), HeadedReply::Ack, 3);
    let mut studio = mocks.studio(StartMode::Empty);
    let _ = studio.update(Message::Headed(connected(ConnectionId(0), false, None)));
    for _ in 0..2 {
        let _ = studio.update(Message::Headed(step_event(ConnectionId(0))?));
    }
    assert_eq!(studio.headed().viewer.selected, 1);
    let _ = studio.update(Message::HeadedViewer(ViewerMessage::Select(0)));
    assert!(!studio.headed().follow);
    let _ = studio.update(Message::Headed(step_event(ConnectionId(0))?));
    assert_eq!(
        studio.headed().viewer.selected,
        0,
        "a new step does not move a person's review"
    );
    assert_eq!(studio.headed().steps().len(), 3);
    let _ = studio.update(Message::Follow);
    assert!(studio.headed().follow);
    assert_eq!(studio.headed().viewer.selected, 2);
    Ok(())
}

#[test]
fn slow_motion_waits_for_the_tick_before_acknowledging() -> Result<(), StudioError> {
    let mut mocks = Mocks::new();
    expect_reply(&mut mocks, ConnectionId(1), HeadedReply::Ack, 1);
    let mut studio = mocks.studio(StartMode::Empty);
    let _ = studio.update(Message::Headed(connected(
        ConnectionId(1),
        false,
        Some(Duration::from_millis(250)),
    )));
    let _ = studio.update(Message::Headed(step_event(ConnectionId(1))?));
    assert!(studio.headed().shown().is_some_and(|t| t.unacked));
    let tick = |connection, frame| Message::SlowMoTick { connection, frame };
    let _ = studio.update(tick(ConnectionId(1), 0));
    let _ = studio.update(tick(ConnectionId(2), 1));
    assert!(
        studio.headed().shown().is_some_and(|t| t.unacked),
        "a tick for an earlier frame or another test leaves this frame held"
    );
    let _ = studio.update(tick(ConnectionId(1), 1));
    assert!(studio.headed().shown().is_some_and(|t| !t.unacked));
    let _ = studio.update(tick(ConnectionId(1), 1));
    Ok(())
}

#[test]
fn step_over_and_step_into_answer_only_a_paused_test() {
    let mut mocks = Mocks::new();
    expect_listen(&mut mocks, 1);
    expect_reply(&mut mocks, ConnectionId(0), HeadedReply::Continue, 1);
    expect_reply(&mut mocks, ConnectionId(0), HeadedReply::StepInto, 1);
    expect_reply(&mut mocks, ConnectionId(0), HeadedReply::Run, 1);
    let mut studio = mocks.studio(StartMode::Empty);
    let _ = studio.update(Message::Key(Key::Character("2".into()), Modifiers::CTRL));
    assert_eq!(studio.mode(), Mode::Headed);
    let _ = studio.update(Message::Headed(connected(ConnectionId(0), true, None)));
    let _ = studio.update(Message::Headed(paused(ConnectionId(0))));
    assert_eq!(
        studio.headed().shown().map(HeadedTest::status),
        Some(HeadedStatus::Paused)
    );
    let _ = studio.update(Message::Control(Control::StepOver));
    assert_eq!(
        studio.headed().shown().map(HeadedTest::status),
        Some(HeadedStatus::Running)
    );
    let _ = studio.update(Message::Headed(paused(ConnectionId(0))));
    let _ = studio.update(Message::Key(Key::Named(Named::F11), Modifiers::empty()));
    let _ = studio.update(Message::Headed(paused(ConnectionId(0))));
    let _ = studio.update(Message::Control(Control::ResumeOrPause));
    assert!(studio.headed().shown().is_some_and(|t| !t.step_mode));
}

#[test]
fn pause_asks_a_running_test_to_stop_at_its_next_acknowledgement() -> Result<(), StudioError> {
    let mut mocks = Mocks::new();
    expect_reply(&mut mocks, ConnectionId(0), HeadedReply::Pause, 1);
    expect_reply(&mut mocks, ConnectionId(0), HeadedReply::Ack, 1);
    let mut studio = mocks.studio(StartMode::Empty);
    let _ = studio.update(Message::Headed(connected(ConnectionId(0), false, None)));
    let _ = studio.update(Message::Control(Control::ResumeOrPause));
    assert!(studio.headed().shown().is_some_and(|t| t.pause_requested));
    let _ = studio.update(Message::Headed(step_event(ConnectionId(0))?));
    assert!(
        studio
            .headed()
            .shown()
            .is_some_and(|t| t.step_mode && !t.pause_requested)
    );
    let _ = studio.update(Message::Headed(step_event(ConnectionId(0))?));
    Ok(())
}

#[test]
fn a_step_pressed_before_the_first_pause_does_not_pause_a_resumed_test() -> Result<(), StudioError>
{
    let mut mocks = Mocks::new();
    expect_reply(&mut mocks, ConnectionId(0), HeadedReply::Run, 1);
    expect_reply(&mut mocks, ConnectionId(0), HeadedReply::Ack, 1);
    mocks
        .headed
        .expect_reply()
        .with(eq(ConnectionId(0)), eq(HeadedReply::Pause))
        .never();
    let mut studio = mocks.studio(StartMode::Empty);
    let _ = studio.update(Message::Headed(connected(ConnectionId(0), true, None)));
    let _ = studio.update(Message::Control(Control::StepOver));
    let _ = studio.update(Message::Headed(paused(ConnectionId(0))));
    assert!(studio.headed().shown().is_some_and(|t| !t.pause_requested));
    let _ = studio.update(Message::Control(Control::ResumeOrPause));
    let _ = studio.update(Message::Headed(step_event(ConnectionId(0))?));
    Ok(())
}

#[test]
fn run_to_end_turns_slow_motion_off_and_acknowledges_a_held_frame() -> Result<(), StudioError> {
    let mut mocks = Mocks::new();
    expect_reply(&mut mocks, ConnectionId(2), HeadedReply::Ack, 2);
    let mut studio = mocks.studio(StartMode::Empty);
    let _ = studio.update(Message::Headed(connected(
        ConnectionId(2),
        false,
        Some(Duration::from_millis(400)),
    )));
    let _ = studio.update(Message::Headed(step_event(ConnectionId(2))?));
    assert!(studio.headed().shown().is_some_and(|t| t.unacked));
    let _ = studio.update(Message::Control(Control::RunToEnd));
    let test = studio.headed().shown();
    assert!(test.is_some_and(|t| t.fast && !t.unacked && t.hold().is_none()));
    let _ = studio.update(Message::Headed(step_event(ConnectionId(2))?));
    Ok(())
}

#[test]
fn controls_do_nothing_once_a_test_has_ended() {
    let mut mocks = Mocks::new();
    mocks.headed.expect_reply().never();
    let mut studio = mocks.studio(StartMode::Empty);
    let _ = studio.update(Message::Headed(connected(ConnectionId(0), true, None)));
    let _ = studio.update(Message::Headed(HeadedEvent::Finished {
        connection: ConnectionId(0),
        failure: None,
    }));
    for control in [
        Control::ResumeOrPause,
        Control::StepOver,
        Control::StepInto,
        Control::RunToEnd,
    ] {
        let _ = studio.update(Message::Control(control));
    }
    assert_eq!(
        studio.headed().shown().map(HeadedTest::status),
        Some(HeadedStatus::Passed)
    );
}

#[test]
fn a_test_that_connects_after_the_shown_one_ended_is_shown_and_controlled() {
    let mut mocks = Mocks::new();
    expect_reply(&mut mocks, ConnectionId(1), HeadedReply::Continue, 1);
    let mut studio = mocks.studio(StartMode::Empty);
    let _ = studio.update(Message::Headed(connected(ConnectionId(0), true, None)));
    let _ = studio.update(Message::Headed(HeadedEvent::Finished {
        connection: ConnectionId(0),
        failure: None,
    }));
    let _ = studio.update(Message::Headed(connected(ConnectionId(1), true, None)));
    let _ = studio.update(Message::Headed(paused(ConnectionId(1))));
    assert_eq!(studio.headed().active, Some(ConnectionId(1)));
    let _ = studio.update(Message::Control(Control::StepOver));
}

#[test]
fn a_running_test_stays_shown_when_another_connects() {
    let mut studio = Mocks::new().studio(StartMode::Empty);
    let _ = studio.update(Message::Headed(connected(ConnectionId(0), true, None)));
    let _ = studio.update(Message::Headed(connected(ConnectionId(1), true, None)));
    assert_eq!(studio.headed().active, Some(ConnectionId(0)));
}

#[test]
fn a_closed_connection_ends_its_test() {
    let mut studio = Mocks::new().studio(StartMode::Empty);
    let _ = studio.update(Message::Headed(connected(ConnectionId(4), true, None)));
    let _ = studio.update(Message::Headed(HeadedEvent::Closed {
        connection: ConnectionId(4),
    }));
    let test = studio.headed().tests.get(&ConnectionId(4));
    assert!(test.is_some_and(|t| t.status() == HeadedStatus::Failed));
}

#[test]
fn a_listener_failure_is_reported() {
    let mut studio = Mocks::new().studio(StartMode::Empty);
    let _ = studio.update(Message::Headed(HeadedEvent::Failed(StudioError::Headed(
        "address in use".to_owned(),
    ))));
    assert_eq!(studio.headed().error.as_deref(), Some("address in use"));
}
