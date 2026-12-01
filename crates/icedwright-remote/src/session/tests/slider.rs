//! `set_value` against a slider played by the test, whose steps sit unevenly along the track
//! the way a timeline places them by time, so the click lands on another step and the arrows
//! finish the job.

use icedwright_protocol::{RawValue, WireButton, WireKey};

use super::*;

/// Where each step sits along the track, from 0 to 1.
const PLACES: [f32; 6] = [0.0, 0.04, 0.1, 0.55, 0.6, 1.0];

const BOUNDS: Rect = Rect {
    x: 10.0,
    y: 10.0,
    width: 200.0,
    height: 20.0,
};

/// How the slider answers a key while it has the keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Keys {
    /// Moves a step and captures the key.
    Taken,
    /// Leaves the key alone.
    Ignored,
    /// Captures the key, but the move shows only in the next tree, as when the app's update
    /// runs after the reply.
    Late,
    /// Moves a step in the next tree with every status `ignored`, as keys sent through the
    /// OS keyboard do.
    Os,
}

struct Slider {
    step: usize,
    role: Role,
    annotated_step: Option<f64>,
    focusable: bool,
    keys: Keys,
    has_keys: bool,
    cursor: Option<Point>,
    generation: u64,
    late: Option<usize>,
    sent: Vec<WireEvent>,
    long_polls: usize,
}

impl Slider {
    fn new(step: usize, keys: Keys) -> Self {
        Self {
            step,
            role: Role::Slider,
            annotated_step: Some(1.0),
            focusable: true,
            keys,
            has_keys: false,
            cursor: None,
            generation: 1,
            late: None,
            sent: Vec::new(),
            long_polls: 0,
        }
    }

    fn tree(&self) -> RawTree {
        let annotation = RawAnnotation {
            source: AnnotationSource::App,
            role: Some(self.role),
            name: Some("Moments".to_owned()),
            value: Some(RawValue::Number {
                now: self.step as f64,
                min: Some(0.0),
                max: Some((PLACES.len() - 1) as f64),
                step: self.annotated_step,
            }),
            ..RawAnnotation::default()
        };
        let mut nodes = vec![RawNode::new(
            RawCall::Annotation(Box::new(annotation)),
            BOUNDS,
        )];
        if self.focusable {
            nodes.push(RawNode::new(
                RawCall::Focusable {
                    focused: false,
                    ordinal: 0,
                },
                BOUNDS,
            ));
        }
        window(nodes)
    }

    fn tree_reply(&self) -> Value {
        serde_json::to_value(SnapshotReply::Tree {
            generation: Generation(self.generation),
            frame: FrameCount(self.generation),
            tree: self.tree(),
        })
        .unwrap_or(Value::Null)
    }

    fn take(&mut self, event: &WireEvent) -> WireStatus {
        self.sent.push(event.clone());
        match event {
            WireEvent::CursorMoved { position } => {
                self.cursor = Some(*position);
                WireStatus::Ignored
            }
            WireEvent::ButtonPressed {
                button: WireButton::Left,
            } => {
                let Some(at) = self.cursor.filter(|at| BOUNDS.contains(*at)) else {
                    return WireStatus::Ignored;
                };
                self.has_keys = true;
                self.step = nearest((at.x - BOUNDS.x) / BOUNDS.width);
                WireStatus::Captured
            }
            WireEvent::KeyPressed {
                key: WireKey::Named(key),
                ..
            } if self.has_keys && self.focusable => {
                let last = PLACES.len() - 1;
                let next = match key {
                    NamedKey::ArrowRight => (self.step + 1).min(last),
                    NamedKey::ArrowLeft => self.step.saturating_sub(1),
                    NamedKey::Home => 0,
                    NamedKey::End => last,
                    _ => return WireStatus::Ignored,
                };
                match self.keys {
                    Keys::Taken => {
                        self.step = next;
                        WireStatus::Captured
                    }
                    Keys::Ignored => WireStatus::Ignored,
                    Keys::Late => {
                        self.late = Some(next);
                        WireStatus::Captured
                    }
                    Keys::Os => {
                        self.late = Some(next);
                        WireStatus::Ignored
                    }
                }
            }
            _ => WireStatus::Ignored,
        }
    }

    fn keys_pressed(&self) -> Vec<NamedKey> {
        self.sent
            .iter()
            .filter_map(|event| match event {
                WireEvent::KeyPressed {
                    key: WireKey::Named(key),
                    ..
                } => Some(*key),
                _ => None,
            })
            .collect()
    }

    fn clicks(&self) -> usize {
        self.sent
            .iter()
            .filter(|event| matches!(event, WireEvent::ButtonPressed { .. }))
            .count()
    }
}

/// The step whose place is nearest `fraction` of the way along the track.
fn nearest(fraction: f32) -> usize {
    PLACES
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| (*a - fraction).abs().total_cmp(&(*b - fraction).abs()))
        .map_or(0, |(index, _)| index)
}

type Played = Arc<Mutex<Slider>>;

fn played(slider: &Played, f: impl FnOnce(&mut Slider) -> Value) -> Value {
    let mut slider = slider
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    f(&mut slider)
}

fn slider_connection(slider: &Played) -> Arc<dyn Connection> {
    let slider = Arc::clone(slider);
    let mut mock = MockConnection::new();
    mock.expect_notifications()
        .returning(|| stream::empty().boxed());
    mock.expect_call_raw().returning(move |method, params| {
        let reply = played(&slider, |s| match method {
            "hello" => serde_json::to_value(Welcome {
                protocol: PROTOCOL,
                app: "slider".to_owned(),
                pid: 1,
                iced: "0.14".to_owned(),
                semantics: true,
                windows: Vec::new(),
            })
            .unwrap_or(Value::Null),
            "snapshot" if params["after"].is_null() => s.tree_reply(),
            "snapshot" => {
                s.long_polls += 1;
                let Some(step) = s.late.take() else {
                    return Value::Null;
                };
                s.step = step;
                s.generation += 1;
                s.tree_reply()
            }
            "input" => {
                let events: Vec<WireEvent> =
                    serde_json::from_value(params["events"].clone()).unwrap_or_default();
                let statuses: Vec<WireStatus> = events.iter().map(|event| s.take(event)).collect();
                s.generation += 1;
                json!({
                    "window": params["window"],
                    "generation": s.generation,
                    "statuses": statuses,
                })
            }
            _ => json!({}),
        });
        // A long poll with nothing new never answers, as an idle app's does not.
        if method == "snapshot" && !params["after"].is_null() && reply.is_null() {
            return pending();
        }
        ok(reply)
    });
    Arc::new(mock)
}

async fn slider_session(slider: &Played, config: RemoteConfig) -> Session {
    let mut session = Session::new(slider_connection(slider), config);
    let welcome = session.hello().await;
    assert!(welcome.is_ok(), "{welcome:?}");
    session
}

fn moments() -> Target {
    Target::Locator(get_by_role_dyn(Role::Slider).name("Moments"))
}

fn slider(step: usize, keys: Keys) -> Played {
    Arc::new(Mutex::new(Slider::new(step, keys)))
}

fn read<T>(slider: &Played, f: impl FnOnce(&Slider) -> T) -> T {
    let slider = slider
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    f(&slider)
}

#[tokio::test(start_paused = true)]
async fn a_step_placed_unevenly_is_reached_with_the_arrows_after_the_click() -> Result {
    let played = slider(0, Keys::Taken);
    let mut session = slider_session(&played, RemoteConfig::default()).await;
    let report = session
        .act(&moments(), &RemoteAction::SetValue(3.0))
        .await?;
    // 3 of 5 maps evenly to 0.6 of the track, which is step 4's place.
    assert_eq!(nearest(0.6), 4);
    assert_eq!(read(&played, |s| s.step), 3);
    assert_eq!(
        read(&played, Slider::keys_pressed),
        vec![NamedKey::ArrowLeft]
    );
    assert_eq!(read(&played, Slider::clicks), 1);
    assert!(report.warnings.is_empty(), "{:?}", report.warnings);
    assert_eq!(report.point, Some(Logical(Point::new(130.0, 20.0))));
    Ok(())
}

#[tokio::test(start_paused = true)]
async fn every_step_is_reached_whichever_way_the_click_misses() -> Result {
    let played = slider(0, Keys::Taken);
    let mut session = slider_session(&played, RemoteConfig::default()).await;
    for value in [3.0, 1.0, 5.0, 2.0, 0.0, 4.0] {
        let report = session
            .act(&moments(), &RemoteAction::SetValue(value))
            .await?;
        assert_eq!(read(&played, |s| s.step as f64), value);
        assert!(report.warnings.is_empty(), "{:?}", report.warnings);
    }
    Ok(())
}

#[tokio::test(start_paused = true)]
async fn a_slider_that_takes_no_focus_is_only_clicked() -> Result {
    let played = slider(0, Keys::Taken);
    played
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .focusable = false;
    let mut session = slider_session(&played, RemoteConfig::default()).await;
    let report = session
        .act(&moments(), &RemoteAction::SetValue(3.0))
        .await?;
    assert_eq!(read(&played, |s| s.step), 4, "where the click lands");
    assert!(read(&played, Slider::keys_pressed).is_empty());
    assert!(report.warnings.is_empty());
    Ok(())
}

#[tokio::test(start_paused = true)]
async fn a_slider_without_a_step_is_bounded_by_its_first_press() -> Result {
    let played = slider(0, Keys::Taken);
    played
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .annotated_step = None;
    let mut session = slider_session(&played, RemoteConfig::default()).await;
    let report = session
        .act(&moments(), &RemoteAction::SetValue(3.0))
        .await?;
    assert_eq!(read(&played, |s| s.step), 3);
    assert_eq!(
        read(&played, Slider::keys_pressed),
        vec![NamedKey::ArrowLeft]
    );
    assert!(report.warnings.is_empty(), "{:?}", report.warnings);
    Ok(())
}

#[tokio::test(start_paused = true)]
async fn a_spin_button_is_not_walked_since_its_arrows_move_the_caret() -> Result {
    let played = slider(0, Keys::Taken);
    played
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .role = Role::SpinButton;
    let mut session = slider_session(&played, RemoteConfig::default()).await;
    let target = Target::Locator(get_by_role_dyn(Role::SpinButton).name("Moments"));
    let report = session.act(&target, &RemoteAction::SetValue(3.0)).await?;
    assert!(read(&played, Slider::keys_pressed).is_empty());
    assert_eq!(read(&played, Slider::clicks), 1);
    assert!(report.warnings.is_empty());
    Ok(())
}

#[tokio::test(start_paused = true)]
async fn keys_the_slider_ignores_end_with_the_track_clicked_again_and_a_warning() -> Result {
    let played = slider(0, Keys::Ignored);
    let mut session = slider_session(&played, RemoteConfig::default()).await;
    let start = Instant::now();
    let report = session
        .act(&moments(), &RemoteAction::SetValue(3.0))
        .await?;
    assert_eq!(
        start.elapsed(),
        Duration::ZERO,
        "an ignored key is not waited on"
    );
    assert_eq!(
        read(&played, Slider::keys_pressed),
        vec![NamedKey::ArrowLeft]
    );
    assert_eq!(read(&played, Slider::clicks), 2);
    assert_eq!(report.warnings.len(), 1, "{:?}", report.warnings);
    assert!(
        report.warnings[0].contains("stopped at 4 on the way to 3"),
        "{:?}",
        report.warnings
    );
    Ok(())
}

#[tokio::test(start_paused = true)]
async fn a_key_whose_move_shows_after_the_reply_is_waited_for() -> Result {
    let played = slider(0, Keys::Late);
    let mut session = slider_session(&played, RemoteConfig::default()).await;
    let report = session
        .act(&moments(), &RemoteAction::SetValue(3.0))
        .await?;
    assert_eq!(read(&played, |s| s.step), 3);
    assert_eq!(read(&played, |s| s.long_polls), 1);
    assert!(report.warnings.is_empty(), "{:?}", report.warnings);
    Ok(())
}

#[tokio::test(start_paused = true)]
async fn keys_through_the_os_keyboard_are_waited_for_although_none_is_captured() -> Result {
    let played = slider(0, Keys::Os);
    let mut session = slider_session(&played, RemoteConfig::default().os_keyboard(true)).await;
    let report = session
        .act(&moments(), &RemoteAction::SetValue(3.0))
        .await?;
    assert_eq!(read(&played, |s| s.step), 3);
    assert!(report.warnings.is_empty(), "{:?}", report.warnings);
    Ok(())
}

#[tokio::test(start_paused = true)]
async fn a_value_already_read_sends_nothing() -> Result {
    let played = slider(3, Keys::Taken);
    let mut session = slider_session(&played, RemoteConfig::default()).await;
    let _ = session
        .act(&moments(), &RemoteAction::SetValue(3.0))
        .await?;
    assert!(read(&played, |s| s.sent.is_empty()));
    Ok(())
}

#[tokio::test(start_paused = true)]
async fn a_value_outside_the_range_or_off_its_step_is_refused_before_anything_is_sent() {
    let played = slider(0, Keys::Taken);
    let mut session = slider_session(&played, RemoteConfig::default()).await;
    for value in [2.5, 6.0, -1.0] {
        let error = session
            .act(&moments(), &RemoteAction::SetValue(value))
            .await;
        let message = error.err().map(|e| e.to_string()).unwrap_or_default();
        assert!(
            message.contains("range 0 to 5 in steps of 1"),
            "{value}: {message}"
        );
    }
    assert!(read(&played, |s| s.sent.is_empty()));
}
