//! Studio's update against mocked services: each call it makes and each answer it handles.

use std::sync::Arc;
use std::time::Duration;

use futures::StreamExt as _;
use mockall::predicate::eq;

use super::*;
use crate::coverage::MockCoverageSource;
use crate::fixture;
use crate::headed::MockHeadedListener;
use crate::review::MockPendingSnapshots;
use crate::services::{MockLiveApp, MockRemoteConnector, MockTraceSource};

struct Mocks {
    traces: MockTraceSource,
    remote: MockRemoteConnector,
    headed: MockHeadedListener,
    snapshots: MockPendingSnapshots,
    coverage: MockCoverageSource,
}

impl Mocks {
    fn new() -> Self {
        let mut snapshots = MockPendingSnapshots::new();
        snapshots
            .expect_default_out_dir()
            .returning(|| PathBuf::from("target/icedwright"));
        Self {
            traces: MockTraceSource::new(),
            remote: MockRemoteConnector::new(),
            headed: MockHeadedListener::new(),
            snapshots,
            coverage: MockCoverageSource::new(),
        }
    }

    fn studio(self, start: StartMode) -> Studio {
        let services = Services {
            traces: Arc::new(self.traces),
            remote: Arc::new(self.remote),
            headed: Arc::new(self.headed),
            snapshots: Arc::new(self.snapshots),
            coverage: Arc::new(self.coverage),
        };
        Studio::new(services, start).0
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
        CoverageReport::load(b"{}").map(Arc::new),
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
    assert_eq!(studio.trace().selected, 2);
    assert_eq!(studio.title(), "fixture::adds_an_item - icedwright studio");
    Ok(())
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
    let mut studio = Mocks::new().studio(StartMode::Empty);
    let _ = studio.update(Message::TraceLoaded(loaded()));
    let _ = studio.update(Message::FramePressed(icedwright_types::Point::new(
        20.0, 50.0,
    )));
    assert!(studio.trace().picked.is_some());
    assert_eq!(studio.trace().tab, DetailTab::Locators);
    let _ = studio.update(Message::SelectStep(99));
    assert_eq!(studio.trace().selected, 2);
    assert!(studio.trace().picked.is_none());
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
    }
}

/// The first pixel's red value of each frame, which tells the shades below apart.
fn shades<'a>(frames: impl Iterator<Item = Option<&'a FrameImage>>) -> Vec<Option<u8>> {
    frames
        .map(|frame| {
            frame
                .and_then(FrameImage::rgba)
                .and_then(|p| p.first().copied())
        })
        .collect()
}

fn shade(value: u8) -> FrameImage {
    FrameImage::from_rgba(2, 2, vec![value; 16], 1.0)
}

#[test]
fn headed_steps_keep_their_own_frames_after_the_test_moves_on() -> Result<(), StudioError> {
    let mut studio = Mocks::new().studio(StartMode::Empty);
    let connection = ConnectionId(0);
    let mut hello = connected(connection, false, Some(Duration::from_millis(1)));
    if let HeadedEvent::Connected { frame, .. } = &mut hello {
        *frame = Some(shade(10));
    }
    let _ = studio.update(Message::Headed(hello));
    for frame in [Some(shade(1)), None, Some(shade(2))] {
        let Ok(HeadedEvent::Step { step, .. }) = step_event(connection) else {
            return Err(StudioError::Trace("no step".to_owned()));
        };
        let _ = studio.update(Message::Headed(HeadedEvent::Step {
            connection,
            step,
            frame,
        }));
    }
    let test = studio
        .headed()
        .tests
        .get(&connection)
        .ok_or_else(|| StudioError::Trace("no test".to_owned()))?;
    assert_eq!(test.steps.len(), 3);
    let after = shades((0..3).map(|i| test.frame_after(i)));
    assert_eq!(after, [Some(1), Some(1), Some(2)]);
    let before = shades((0..3).map(|i| test.frame_before(i)));
    assert_eq!(before, [Some(10), Some(1), Some(1)]);
    assert_eq!(shades([test.live_frame()].into_iter()), [Some(2)]);
    Ok(())
}

fn step_event(connection: ConnectionId) -> Result<HeadedEvent, StudioError> {
    let model = loaded()?;
    let step = model
        .steps
        .first()
        .map(|s| Box::new(s.step.clone()))
        .ok_or_else(|| StudioError::Trace("no step".to_owned()))?;
    Ok(HeadedEvent::Step {
        connection,
        step,
        frame: None,
    })
}

#[test]
fn headed_mode_listens_and_acknowledges_each_frame() -> Result<(), StudioError> {
    let mut mocks = Mocks::new();
    mocks
        .headed
        .expect_listen()
        .times(1)
        .returning(|| futures::stream::empty().boxed());
    mocks
        .headed
        .expect_reply()
        .with(eq(ConnectionId(0)), eq(HeadedReply::Ack))
        .times(1)
        .returning(|_, _| async { Ok(()) }.boxed());
    let mut studio = mocks.studio(StartMode::Headed);
    assert_eq!(studio.mode(), Mode::Headed);
    let _ = studio.update(Message::Headed(connected(ConnectionId(0), false, None)));
    let _ = studio.update(Message::Headed(step_event(ConnectionId(0))?));
    assert_eq!(
        studio
            .headed()
            .tests
            .get(&ConnectionId(0))
            .map(|t| t.steps.len()),
        Some(1)
    );
    Ok(())
}

#[test]
fn slow_motion_waits_for_the_tick_before_acknowledging() -> Result<(), StudioError> {
    let mut mocks = Mocks::new();
    mocks
        .headed
        .expect_reply()
        .with(eq(ConnectionId(1)), eq(HeadedReply::Ack))
        .times(1)
        .returning(|_, _| async { Ok(()) }.boxed());
    let mut studio = mocks.studio(StartMode::Empty);
    let _ = studio.update(Message::Headed(connected(
        ConnectionId(1),
        false,
        Some(Duration::from_millis(250)),
    )));
    let _ = studio.update(Message::Headed(step_event(ConnectionId(1))?));
    assert!(
        studio
            .headed()
            .tests
            .get(&ConnectionId(1))
            .is_some_and(|t| t.unacked)
    );
    let _ = studio.update(Message::SlowMoTick);
    assert!(
        studio
            .headed()
            .tests
            .get(&ConnectionId(1))
            .is_some_and(|t| !t.unacked)
    );
    let _ = studio.update(Message::SlowMoTick);
    Ok(())
}

#[test]
fn step_mode_continues_only_while_paused() {
    let mut mocks = Mocks::new();
    mocks
        .headed
        .expect_reply()
        .with(eq(ConnectionId(0)), eq(HeadedReply::Continue))
        .times(1)
        .returning(|_, _| async { Ok(()) }.boxed());
    mocks
        .headed
        .expect_reply()
        .with(eq(ConnectionId(0)), eq(HeadedReply::Run))
        .times(1)
        .returning(|_, _| async { Ok(()) }.boxed());
    let mut studio = mocks.studio(StartMode::Empty);
    let _ = studio.update(Message::Headed(connected(ConnectionId(0), true, None)));
    let _ = studio.update(Message::Continue);
    let _ = studio.update(Message::Headed(HeadedEvent::Paused {
        connection: ConnectionId(0),
        next: Some("click Add".to_owned()),
    }));
    let _ = studio.update(Message::Continue);
    let _ = studio.update(Message::Continue);
    let _ = studio.update(Message::Headed(HeadedEvent::Paused {
        connection: ConnectionId(0),
        next: None,
    }));
    let _ = studio.update(Message::Run);
    assert!(
        studio
            .headed()
            .tests
            .get(&ConnectionId(0))
            .is_some_and(|t| !t.step_mode)
    );
}

#[test]
fn a_closed_connection_ends_its_test() {
    let mut studio = Mocks::new().studio(StartMode::Empty);
    let _ = studio.update(Message::Headed(connected(ConnectionId(4), true, None)));
    let _ = studio.update(Message::Headed(HeadedEvent::Closed {
        connection: ConnectionId(4),
    }));
    let test = studio.headed().tests.get(&ConnectionId(4));
    assert!(test.is_some_and(|t| t.finished.as_ref().is_some_and(Option::is_some)));
}

#[test]
fn a_listener_failure_is_reported() {
    let mut studio = Mocks::new().studio(StartMode::Empty);
    let _ = studio.update(Message::Headed(HeadedEvent::Failed(StudioError::Headed(
        "address in use".to_owned(),
    ))));
    assert_eq!(studio.headed().error.as_deref(), Some("address in use"));
}
