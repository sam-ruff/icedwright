//! Orchestration against `MockConnection`, on a paused tokio clock so every timeout is the
//! real 30 second default and still finishes at once.

use std::collections::VecDeque;
use std::sync::Mutex;

use futures::FutureExt;
use futures::stream::{self, StreamExt};
use icedwright_protocol::{
    AnnotationSource, ErrorBody, RawAnnotation, RawCall, RawWindow, RawWindowInfo, WindowId,
};
use icedwright_types::{ScaleFactor, StateName, StateValue};
use serde_json::Value;

use super::*;
use crate::connection::{MockConnection, RawReply};

mod slider;

/// What a long poll does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Poll {
    /// Never answers, as an idle app does.
    Pending,
    /// Moves to the next scripted tree and answers with it.
    Next,
}

/// A probe played by the test.
pub(crate) struct Probe {
    pub trees: VecDeque<RawTree>,
    pub current: RawTree,
    pub generation: u64,
    pub poll: Poll,
    pub snapshot_hangs: bool,
    pub inputs: VecDeque<std::result::Result<Value, ErrorBody>>,
    pub calls: Vec<(String, Value)>,
    pub protocol: (u16, u16),
    pub input_takes: Duration,
    /// Trees the app moves to as inputs arrive, one per input.
    pub after_input: VecDeque<RawTree>,
}

impl Probe {
    pub fn new(current: RawTree) -> Self {
        Self {
            trees: VecDeque::new(),
            current,
            generation: 1,
            poll: Poll::Pending,
            snapshot_hangs: false,
            inputs: VecDeque::new(),
            calls: Vec::new(),
            protocol: PROTOCOL,
            input_takes: Duration::ZERO,
            after_input: VecDeque::new(),
        }
    }

    pub fn count(&self, method: &str) -> usize {
        self.calls.iter().filter(|(m, _)| m == method).count()
    }

    /// Inputs carrying a guard: one per planned action, whatever its frame count.
    pub fn guarded(&self) -> usize {
        self.calls
            .iter()
            .filter(|(m, p)| m == "input" && !p["guard"].is_null())
            .count()
    }

    pub fn long_polls(&self) -> usize {
        self.calls
            .iter()
            .filter(|(m, p)| m == "snapshot" && !p["after"].is_null())
            .count()
    }

    fn tree_reply(&self) -> Value {
        serde_json::to_value(SnapshotReply::Tree {
            generation: Generation(self.generation),
            frame: FrameCount(self.generation),
            tree: self.current.clone(),
        })
        .unwrap_or(Value::Null)
    }
}

pub(crate) type Shared = Arc<Mutex<Probe>>;

fn pending() -> BoxFuture<'static, Result<RawReply>> {
    futures::future::pending().boxed()
}

fn ok(value: Value) -> BoxFuture<'static, Result<RawReply>> {
    async move { Ok(RawReply::new(value)) }.boxed()
}

use futures::future::BoxFuture;

pub(crate) fn connection(probe: &Shared) -> Arc<dyn Connection> {
    let probe = Arc::clone(probe);
    let mut mock = MockConnection::new();
    mock.expect_notifications()
        .returning(|| stream::empty().boxed());
    mock.expect_call_raw().returning(move |method, params| {
        let Ok(mut p) = probe.lock() else {
            return pending();
        };
        p.calls.push((method.to_owned(), params.clone()));
        match method {
            "hello" => {
                let welcome = Welcome {
                    protocol: p.protocol,
                    app: "demo".to_owned(),
                    pid: 1,
                    iced: "0.14".to_owned(),
                    semantics: true,
                    windows: Vec::new(),
                };
                ok(serde_json::to_value(welcome).unwrap_or(Value::Null))
            }
            "snapshot" if params["after"].is_null() => {
                if p.snapshot_hangs {
                    return pending();
                }
                ok(p.tree_reply())
            }
            "snapshot" => match (p.poll, p.trees.pop_front()) {
                (Poll::Next, Some(next)) => {
                    p.current = next;
                    p.generation += 1;
                    ok(p.tree_reply())
                }
                _ => pending(),
            },
            "input" => {
                let window = params["window"].clone();
                let took = p.input_takes;
                if let Some(next) = p.after_input.pop_front() {
                    p.current = next;
                }
                match p.inputs.pop_front() {
                    Some(Err(body)) => async move {
                        // The app answers after `took` of virtual time.
                        let _ = tokio::time::timeout(took, futures::future::pending::<()>()).await;
                        Err(RemoteError::Protocol(body.into()))
                    }
                    .boxed(),
                    Some(Ok(value)) => ok(value),
                    None => {
                        p.generation += 1;
                        let count = params["events"].as_array().map_or(0, Vec::len);
                        ok(json!({
                            "window": window,
                            "generation": p.generation,
                            "statuses": vec!["captured"; count],
                        }))
                    }
                }
            }
            _ => ok(Value::Null),
        }
    });
    Arc::new(mock)
}

pub(crate) fn rect(x: f32, y: f32, width: f32, height: f32) -> Rect {
    Rect {
        x,
        y,
        width,
        height,
    }
}

pub(crate) fn annotated(
    role: Role,
    name: &str,
    bounds: Rect,
    states: Vec<(StateName, StateValue)>,
) -> RawNode {
    let annotation = RawAnnotation {
        source: AnnotationSource::App,
        role: Some(role),
        name: Some(name.to_owned()),
        states,
        ..RawAnnotation::default()
    };
    RawNode::new(RawCall::Annotation(Box::new(annotation)), bounds)
}

pub(crate) fn window(children: Vec<RawNode>) -> RawTree {
    RawTree {
        windows: vec![RawWindow {
            id: Some(WindowId(0)),
            info: Some(RawWindowInfo {
                id: WindowId(0),
                title: "Demo".to_owned(),
                size: Size::new(300.0, 200.0),
                scale_factor: ScaleFactor::default(),
            }),
            root: RawNode::new(RawCall::Group, rect(0.0, 0.0, 300.0, 200.0))
                .with_children(children),
        }],
    }
}

pub(crate) fn save_button(x: f32) -> RawTree {
    window(vec![annotated(
        Role::Button,
        "Save",
        rect(x, 10.0, 80.0, 30.0),
        Vec::new(),
    )])
}

pub(crate) fn save() -> Target {
    Target::Locator(get_by_role_dyn(Role::Button).name("Save"))
}

async fn session(probe: &Shared) -> Session {
    let mut session = Session::new(connection(probe), RemoteConfig::default());
    let welcome = session.hello().await;
    assert!(welcome.is_ok(), "{welcome:?}");
    session
}

pub(crate) fn shared(tree: RawTree) -> Shared {
    Arc::new(Mutex::new(Probe::new(tree)))
}

pub(crate) fn with<T>(probe: &Shared, f: impl FnOnce(&mut Probe) -> T) -> T {
    let mut probe = probe
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    f(&mut probe)
}

#[tokio::test(start_paused = true)]
async fn the_handshake_accepts_the_same_major() {
    let probe = shared(save_button(10.0));
    let _ = session(&probe).await;
    assert_eq!(with(&probe, |p| p.count("hello")), 1);
}

#[tokio::test(start_paused = true)]
async fn a_probe_of_another_major_is_refused_with_both_versions() {
    let probe = shared(save_button(10.0));
    with(&probe, |p| p.protocol = (PROTOCOL.0 + 1, 0));
    let mut session = Session::new(connection(&probe), RemoteConfig::default());
    let error = session.hello().await.err().map(|e| e.to_string());
    let Some(error) = error else {
        panic!("a newer major was accepted");
    };
    assert!(
        error.contains("this side speaks 1.0, the peer speaks 2.0"),
        "{error}"
    );
}

#[tokio::test(start_paused = true)]
async fn a_click_whose_guard_matches_sends_one_guarded_input() -> Result {
    let probe = shared(save_button(10.0));
    let mut session = session(&probe).await;
    let report = session.act(&save(), &RemoteAction::click()).await?;
    assert_eq!(report.point, Some(Logical(Point::new(50.0, 25.0))));
    let inputs: Vec<Value> = with(&probe, |p| {
        p.calls
            .iter()
            .filter(|(m, _)| m == "input")
            .map(|(_, params)| params.clone())
            .collect()
    });
    // One input per frame of the gesture, the first guarded.
    assert_eq!(with(&probe, |p| p.guarded()), 1);
    assert_eq!(inputs[0]["guard"]["generation"], 1);
    assert_eq!(inputs[0]["guard"]["bounds"]["x"], 10.0);
    assert!(inputs[1..].iter().all(|input| input["guard"].is_null()));
    let events: Vec<String> = inputs
        .iter()
        .flat_map(|input| input["events"].as_array().cloned().unwrap_or_default())
        .filter_map(|event| event["type"].as_str().map(str::to_owned))
        .collect();
    let has = |kind: &str| events.iter().any(|e| e == kind);
    assert!(
        has("button_pressed") && has("button_released"),
        "{events:?}"
    );
    assert_eq!(with(&probe, |p| p.long_polls()), 0);
    Ok(())
}

/// A 100 pixel high scrollable holding 400 pixels of content, scrolled by `offset`, with the
/// Save button near the bottom of the content.
fn scrolled(offset: f32) -> RawTree {
    let scrollable = RawNode::new(
        RawCall::Scrollable {
            content_bounds: rect(0.0, 0.0, 300.0, 400.0),
            translation: icedwright_types::Vector::new(0.0, offset),
            ordinal: 0,
        },
        rect(0.0, 0.0, 300.0, 100.0),
    )
    .with_children([annotated(
        Role::Button,
        "Save",
        rect(10.0, 300.0, 80.0, 30.0),
        Vec::new(),
    )]);
    window(vec![scrollable])
}

fn wire_events(probe: &Shared) -> Vec<WireEvent> {
    with(probe, |p| {
        p.calls
            .iter()
            .filter(|(m, _)| m == "input")
            .flat_map(|(_, params)| params["events"].as_array().cloned().unwrap_or_default())
            .filter_map(|event| serde_json::from_value(event).ok())
            .collect()
    })
}

#[tokio::test(start_paused = true)]
async fn a_target_scrolled_out_of_view_is_wheeled_into_it_before_the_click() -> Result {
    let probe = shared(scrolled(0.0));
    with(&probe, |p| p.after_input.push_back(scrolled(230.0)));
    let mut session = session(&probe).await;
    let report = session.act(&save(), &RemoteAction::click()).await?;
    assert_eq!(report.scrolls.len(), 1, "{report:?}");
    let events = wire_events(&probe);
    assert_eq!(
        events[..2],
        [
            WireEvent::CursorMoved {
                position: Point::new(150.0, 50.0)
            },
            WireEvent::WheelScrolled {
                delta: WireScrollDelta::Pixels { x: 0.0, y: -230.0 }
            },
        ]
    );
    // The scroll is unguarded and the click that follows is guarded.
    assert_eq!(with(&probe, |p| p.guarded()), 1);
    assert_eq!(report.point, Some(Logical(Point::new(50.0, 85.0))));
    Ok(())
}

#[tokio::test(start_paused = true)]
async fn a_target_already_in_view_is_not_scrolled() -> Result {
    let probe = shared(scrolled(230.0));
    let mut session = session(&probe).await;
    let report = session.act(&save(), &RemoteAction::click()).await?;
    assert!(report.scrolls.is_empty());
    let wheeled = wire_events(&probe)
        .iter()
        .any(|event| matches!(event, WireEvent::WheelScrolled { .. }));
    assert!(!wheeled);
    Ok(())
}

#[tokio::test(start_paused = true)]
async fn wait_idle_returns_when_the_probe_answers() -> Result {
    let probe = shared(save_button(10.0));
    let mut session = session(&probe).await;
    session.wait_idle().await?;
    assert_eq!(with(&probe, |p| p.count("wait_idle")), 1);
    Ok(())
}

#[tokio::test(start_paused = true)]
async fn wait_idle_that_never_comes_fails_at_the_timeout() {
    let probe = Arc::new(Mutex::new(Probe::new(save_button(10.0))));
    let mut mock = MockConnection::new();
    mock.expect_notifications()
        .returning(|| stream::empty().boxed());
    let inner = connection(&probe);
    mock.expect_call_raw().returning(move |method, params| {
        if method == "wait_idle" {
            return pending();
        }
        inner.call_raw(method, params)
    });
    let mut session = Session::new(Arc::new(mock), RemoteConfig::default());
    assert!(session.hello().await.is_ok());
    let start = Instant::now();
    let error = session.wait_idle().await;
    assert_eq!(start.elapsed(), Duration::from_secs(30));
    assert!(
        matches!(&error, Err(RemoteError::Refused(message)) if message.contains("not idle")),
        "{error:?}"
    );
}

#[tokio::test(start_paused = true)]
async fn inspect_and_record_send_their_requests() -> Result {
    let probe = shared(save_button(10.0));
    let mut session = session(&probe).await;
    session.inspect(WindowOrdinal(0), true).await?;
    session.record(true).await?;
    let sent: Vec<(String, Value)> = with(&probe, |p| p.calls.clone());
    assert!(sent.contains(&("inspect".to_owned(), json!({ "window": 0, "on": true }))));
    assert!(sent.contains(&("record".to_owned(), json!({ "on": true }))));
    Ok(())
}

#[tokio::test(start_paused = true)]
async fn a_stale_guard_is_planned_again_on_the_next_tree() -> Result {
    let probe = shared(save_button(10.0));
    with(&probe, |p| {
        p.inputs
            .push_back(Err(ErrorBody::new(ErrorCode::Stale, "the target moved")));
    });
    let mut session = session(&probe).await;
    let report = session.act(&save(), &RemoteAction::click()).await?;
    assert!(report.point.is_some());
    assert_eq!(with(&probe, |p| p.guarded()), 2);
    Ok(())
}

#[tokio::test(start_paused = true)]
async fn a_target_that_appears_later_is_clicked_once_it_does() -> Result {
    let probe = shared(window(Vec::new()));
    with(&probe, |p| {
        p.poll = Poll::Next;
        p.trees.push_back(save_button(10.0));
    });
    let mut session = session(&probe).await;
    let report = session.act(&save(), &RemoteAction::click()).await?;
    // Once to appear, once more so its bounds are seen twice and count as still.
    assert_eq!(report.frames_waited, 2);
    assert_eq!(with(&probe, |p| p.long_polls()), 1);
    Ok(())
}

#[tokio::test(start_paused = true)]
async fn a_target_that_never_appears_fails_at_the_thirty_second_default() {
    let probe = shared(window(Vec::new()));
    let mut session = session(&probe).await;
    let start = Instant::now();
    let error = session.act(&save(), &RemoteAction::click()).await;
    assert_eq!(start.elapsed(), Duration::from_secs(30));
    assert!(
        matches!(error, Err(RemoteError::Check(CheckError::Resolve(_)))),
        "{error:?}"
    );
    assert_eq!(with(&probe, |p| p.count("input")), 0);
}

#[tokio::test(start_paused = true)]
async fn an_app_that_never_answers_made_no_progress() {
    let probe = shared(save_button(10.0));
    let mut session = session(&probe).await;
    with(&probe, |p| p.snapshot_hangs = true);
    let start = Instant::now();
    let error = session.act(&save(), &RemoteAction::click()).await;
    assert_eq!(start.elapsed(), Duration::from_secs(30));
    assert!(
        matches!(error, Err(RemoteError::NoProgress { idle, .. }) if idle == Duration::from_secs(30)),
        "{error:?}"
    );
}

#[tokio::test(start_paused = true)]
async fn busy_is_reported_and_not_retried() {
    let probe = shared(save_button(10.0));
    with(&probe, |p| {
        p.inputs
            .push_back(Err(ErrorBody::new(ErrorCode::Busy, "another client")));
    });
    let mut session = session(&probe).await;
    let error = session.act(&save(), &RemoteAction::click()).await;
    assert!(
        matches!(
            error,
            Err(RemoteError::Busy {
                window: WindowOrdinal(0)
            })
        ),
        "{error:?}"
    );
    assert_eq!(with(&probe, |p| p.count("input")), 1);
}

#[tokio::test(start_paused = true)]
async fn not_ready_carries_the_probe_reason() {
    let probe = shared(save_button(10.0));
    with(&probe, |p| {
        p.inputs.push_back(Err(ErrorBody::new(
            ErrorCode::NotReady,
            "window 0 has zero size",
        )));
    });
    let mut session = session(&probe).await;
    let error = session.act(&save(), &RemoteAction::click()).await;
    assert!(
        matches!(&error, Err(RemoteError::NotReady { reason }) if reason.contains("zero size")),
        "{error:?}"
    );
}

#[tokio::test(start_paused = true)]
async fn a_target_that_moves_every_time_fails_with_the_stale_count() {
    let probe = shared(save_button(10.0));
    with(&probe, |p| {
        p.input_takes = Duration::from_secs(1);
        for _ in 0..1000 {
            p.inputs
                .push_back(Err(ErrorBody::new(ErrorCode::Stale, "moved")));
        }
    });
    let mut session = session(&probe).await;
    let error = session.act(&save(), &RemoteAction::click()).await;
    let message = error.err().map(|e| e.to_string()).unwrap_or_default();
    assert!(message.contains("stale retries"), "{message}");
}

#[tokio::test(start_paused = true)]
async fn checking_a_checked_box_sends_nothing() -> Result {
    let checked = vec![(StateName::Checked, StateValue::Bool(true))];
    let probe = shared(window(vec![annotated(
        Role::CheckBox,
        "Remember",
        rect(10.0, 10.0, 20.0, 20.0),
        checked,
    )]));
    let mut session = session(&probe).await;
    let target = Target::Locator(get_by_role_dyn(Role::CheckBox).name("Remember"));
    let _ = session.act(&target, &RemoteAction::Check(true)).await?;
    assert_eq!(with(&probe, |p| p.count("input")), 0);
    let _ = session.act(&target, &RemoteAction::Check(false)).await?;
    assert_eq!(with(&probe, |p| p.guarded()), 1);
    Ok(())
}

#[tokio::test(start_paused = true)]
async fn focus_on_a_button_is_refused_before_anything_is_sent() {
    let probe = shared(save_button(10.0));
    let mut session = session(&probe).await;
    let error = session.act(&save(), &RemoteAction::Focus).await;
    assert!(matches!(error, Err(RemoteError::Refused(_))), "{error:?}");
    assert_eq!(with(&probe, |p| p.count("input")), 0);
}

#[tokio::test(start_paused = true)]
async fn a_ref_from_an_old_snapshot_that_went_stale_asks_for_a_new_one() {
    let probe = shared(save_button(10.0));
    with(&probe, |p| {
        p.inputs
            .push_back(Err(ErrorBody::new(ErrorCode::Stale, "moved")));
    });
    let mut session = session(&probe).await;
    let _ = session.refresh().await;
    let path = session.view.tree.as_ref().and_then(|tree| {
        tree.iter()
            .find(|n| n.role == Role::Button)
            .map(|n| n.path.clone())
    });
    let Some(path) = path else {
        panic!("no button in the tree");
    };
    let target = Target::Node {
        path,
        generation: Generation(1),
    };
    let error = session.act(&target, &RemoteAction::click()).await;
    let message = error.err().map(|e| e.to_string()).unwrap_or_default();
    assert!(message.contains("take a new snapshot"), "{message}");
}

#[tokio::test(start_paused = true)]
async fn typing_a_character_the_layout_lacks_is_refused() {
    let probe = shared(save_button(10.0));
    let mut session = session(&probe).await;
    let error = session
        .keys(WindowOrdinal(0), Gesture::Type("\u{1F600}".to_owned()))
        .await;
    assert!(matches!(error, Err(RemoteError::Refused(_))), "{error:?}");
}

#[tokio::test(start_paused = true)]
async fn a_screenshot_is_rebuilt_from_its_attachment() -> Result {
    let mut mock = MockConnection::new();
    mock.expect_call_raw()
        .withf(|method, _| method == "screenshot")
        .returning(|_, _| {
            async {
                Ok(RawReply {
                    result: json!({ "window": 0, "width": 2, "height": 1, "scale_factor": 1.0 }),
                    attachment: Some(vec![255; 8]),
                })
            }
            .boxed()
        });
    let mut session = Session::new(Arc::new(mock), RemoteConfig::default());
    let frame = session.screenshot(WindowOrdinal(0)).await?;
    assert_eq!(frame.size().get(), Size::new(2, 1));
    Ok(())
}

#[tokio::test(start_paused = true)]
async fn next_task_gives_up_at_the_timeout_with_the_name() {
    let mut mock = MockConnection::new();
    mock.expect_call_raw()
        .withf(|method, _| method == "next_task")
        .returning(|_, _| pending());
    let mut session = Session::new(Arc::new(mock), RemoteConfig::default());
    let error = session.next_task("demo::Load").await;
    let message = error.err().map(|e| e.to_string()).unwrap_or_default();
    assert!(message.contains("demo::Load"), "{message}");
}

#[cfg(unix)]
#[test]
fn an_app_that_exited_turns_a_closed_connection_into_its_status() -> std::io::Result<()> {
    let mut child = std::process::Command::new("true").spawn()?;
    child.wait()?;
    let mut launched = crate::launch::Launched {
        child,
        stderr: Arc::default(),
        socket: std::path::PathBuf::new(),
    };
    let closed = RemoteError::Io(std::io::ErrorKind::UnexpectedEof.into());
    let folded = crate::app::fold_exit(Some(&mut launched), closed);
    assert!(
        matches!(folded, RemoteError::AppExited { status, .. } if status.success()),
        "{folded:?}"
    );
    Ok(())
}
