//! Keeping presses apart so iced never counts two single clicks as a double click, and
//! refusing multi-clicks iced would time with the real clock.
//!
//! `iced_core::mouse::Click::new` calls two presses consecutive when they are less than 6.0
//! logical pixels apart and close in real time (`iced_core/src/mouse/click.rs:80`). Pressing
//! at least 6 px apart in every frame a widget can compare them in makes the time test
//! irrelevant, so the outcome depends only on the presses and the trees. The rule ignores node
//! identity: each press is recorded by its window point, its point in each enclosing
//! scrollable's content, and its offset from the origin of every node that contains it.

use std::fmt;
use std::fmt::Write as _;

use iced_core::mouse::Button;
use icedwright_probe::ClickClock;
use icedwright_semantics::{Kind, Node, NodePath, OperationKind, SemanticTree, WindowId};
use icedwright_types::role::Capabilities;
use icedwright_types::{Logical, Point, Role, ScaleFactor, Vector};

/// The distance under which iced counts two presses as one gesture.
pub const SEPARATION: f32 = 6.0;

/// How far from the wanted point a nudge may look for a free point.
const SEARCH_RADIUS: i32 = 64;

/// A press in the content coordinates of one scrollable.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ContentPoint {
    /// The scrollable's content bounds origin, which identifies it across frames.
    pub origin: Point,
    /// The press in that content's coordinates.
    pub point: Point,
}

/// One earlier press in every frame of reference a widget can use.
#[derive(Debug, Clone, PartialEq)]
pub struct RecordedPress {
    /// The mouse button.
    pub button: Button,
    /// The window it was sent to.
    pub window: WindowId,
    /// Its window point.
    pub point: Point,
    /// Its point in each enclosing scrollable's content, outermost first.
    pub content: Vec<ContentPoint>,
    /// Its offset from the bounds origin of every node that contained it.
    pub offsets: Vec<Vector>,
}

impl RecordedPress {
    /// The press at `point` as `tree` lays it out.
    #[must_use]
    pub fn at(tree: &SemanticTree, window: WindowId, button: Button, point: Point) -> Self {
        Self {
            button,
            window,
            point,
            content: content_points(tree, window, point),
            offsets: offsets(tree, window, point),
        }
    }
}

/// Every press of a test, per button. A multi-click is recorded once, at its point, since its
/// own presses are meant to be consecutive.
#[derive(Debug, Clone, PartialEq)]
pub struct PressHistory {
    presses: Vec<RecordedPress>,
    separation: f32,
}

impl Default for PressHistory {
    fn default() -> Self {
        Self::new()
    }
}

impl PressHistory {
    /// No presses yet, for widgets drawn at scale 1.
    #[must_use]
    pub fn new() -> Self {
        Self::for_widget_scale(ScaleFactor::ONE)
    }

    /// No presses yet, keeping presses [`SEPARATION`] times `max_widget_scale` apart, since a
    /// widget inside a float scaled by `s` sees window distances multiplied by `s`.
    #[must_use]
    pub fn for_widget_scale(max_widget_scale: ScaleFactor) -> Self {
        Self {
            presses: Vec::new(),
            separation: SEPARATION * max_widget_scale.get(),
        }
    }

    /// How far apart presses are kept, in logical window pixels.
    #[must_use]
    pub fn separation(&self) -> f32 {
        self.separation
    }

    /// Records a press that was sent.
    pub fn record(&mut self, press: RecordedPress) {
        self.presses.push(press);
    }

    /// Every recorded press, oldest first.
    #[must_use]
    pub fn presses(&self) -> &[RecordedPress] {
        &self.presses
    }

    /// How many presses with `button` were sent to `window`.
    #[must_use]
    pub fn count(&self, button: Button, window: WindowId) -> usize {
        self.presses
            .iter()
            .filter(|press| press.button == button && press.window == window)
            .count()
    }

    /// The first earlier press that `press` would merge with, and the frame they meet in.
    #[must_use]
    pub fn conflict(&self, press: &RecordedPress) -> Option<(&RecordedPress, Frame)> {
        self.presses
            .iter()
            .filter(|earlier| earlier.button == press.button && earlier.window == press.window)
            .find_map(|earlier| {
                meets(earlier, press, self.separation).map(|frame| (earlier, frame))
            })
    }
}

/// The frame of reference in which two presses lie closer than the separation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Frame {
    /// Window coordinates.
    Window,
    /// The content coordinates of a scrollable that enclosed both.
    Content,
    /// Offsets from the bounds origin of nodes that contained them.
    NodeOffset,
}

impl fmt::Display for Frame {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Frame::Window => "in window coordinates",
            Frame::Content => "in the content coordinates of a scrollable around both",
            Frame::NodeOffset => "measured from the corner of a widget around each",
        })
    }
}

fn meets(earlier: &RecordedPress, press: &RecordedPress, separation: f32) -> Option<Frame> {
    let near = |a: Point, b: Point| a.distance(b) < separation;
    if near(earlier.point, press.point) {
        return Some(Frame::Window);
    }
    let content = press.content.iter().any(|new| {
        earlier
            .content
            .iter()
            .any(|old| old.origin == new.origin && near(old.point, new.point))
    });
    if content {
        return Some(Frame::Content);
    }
    let offset = press.offsets.iter().any(|new| {
        earlier
            .offsets
            .iter()
            .any(|old| (*new - *old).length() < separation)
    });
    offset.then_some(Frame::NodeOffset)
}

fn content_points(tree: &SemanticTree, window: WindowId, point: Point) -> Vec<ContentPoint> {
    let Some(hit) = tree.hit_test(window, point).and_then(|id| tree.get(id)) else {
        return Vec::new();
    };
    let mut shift = Vector::ZERO;
    hit.scroll_ancestors
        .iter()
        .map(|ancestor| {
            shift = shift + ancestor.translation;
            ContentPoint {
                origin: ancestor.content_bounds.position(),
                point: point + shift,
            }
        })
        .collect()
}

fn offsets(tree: &SemanticTree, window: WindowId, point: Point) -> Vec<Vector> {
    tree.iter()
        .filter(|n| n.window == window && n.bounds.contains(point))
        .map(|n| point - n.bounds.position())
        .collect()
}

/// Where a press goes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placement {
    /// The window point to press at.
    pub point: Logical<Point>,
    /// The point aimed at, when the press was moved.
    pub nudged_from: Option<Logical<Point>>,
}

/// Why a press was moved or refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MergeReason {
    /// The point sets a caret or a value, so it cannot move.
    PositionMatters,
    /// The test fixed the position.
    FixedPosition,
    /// No point inside the visible part is clear of every earlier press.
    NoFreePoint {
        /// Earlier presses with this button in this window, every one of which still counts.
        presses: usize,
        /// The target's visible width, in whole logical pixels.
        width: u32,
        /// The target's visible height, in whole logical pixels.
        height: u32,
    },
}

/// What counts a target's clicks with the real clock.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RealCounter {
    /// An inferred iced `text_input`.
    TextInput,
    /// An inferred iced widget of another kind.
    Inferred(&'static str),
    /// An annotated node that does not declare its click clock.
    Undeclared(Role),
    /// A node declaring `click-clock = "iced"`, on the target or around it.
    DeclaredIced(NodePath),
}

impl fmt::Display for RealCounter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RealCounter::TextInput => {
                f.write_str("This target is an iced text_input, which counts clicks that way.")
            }
            RealCounter::Inferred(kind) => write!(
                f,
                "This target is an iced widget reported as `{kind}`, which may count clicks that way."
            ),
            RealCounter::Undeclared(role) => write!(
                f,
                "This target is an annotated {role} that does not declare how it counts clicks."
            ),
            RealCounter::DeclaredIced(path) => write!(
                f,
                "{path} declares click-clock = \"iced\", so it counts clicks that way."
            ),
        }
    }
}

/// A press icedwright will not send, returned at once and never retried.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
#[non_exhaustive]
pub enum ClickRefused {
    /// The press would land closer than the separation to an earlier one and cannot move.
    #[error("{}", merge_message(*role, *earlier, *frame, *separation, *reason))]
    WouldMerge {
        /// The target.
        node: NodePath,
        /// Its role.
        role: Role,
        /// The point aimed at.
        at: Logical<Point>,
        /// The earlier press's window point.
        earlier: Logical<Point>,
        /// Where the two meet.
        frame: Frame,
        /// How far apart presses are kept, in logical window pixels.
        separation: f32,
        /// Why the press could not move.
        reason: MergeReason,
    },
    /// A double or triple click on a target that counts clicks with the real clock.
    #[error(
        "iced 0.14 counts double and triple clicks with the real clock \
         (iced_core/src/mouse/click.rs:48), so the result would depend on how fast this \
         machine is. {counter}\n\nWorks today: widgets annotated with \
         .click_clock(ClickClock::Probe) whose click counter reads \
         icedwright_probe::time::now().\nWorks everywhere once iced's replaceable clock lands \
         (upstream.md, clock).\nTo select a word in a text field without a double click, use \
         select_text_range(..)."
    )]
    RealClockClickCount {
        /// The target.
        node: NodePath,
        /// What counts its clicks.
        counter: RealCounter,
    },
}

fn merge_message(
    role: Role,
    earlier: Logical<Point>,
    frame: Frame,
    separation: f32,
    reason: MergeReason,
) -> String {
    let Logical(p) = earlier;
    let mut out = format!(
        "An earlier press in this test was at {},{}, less than {separation} px away {frame}. ",
        p.x.round(),
        p.y.round()
    );
    if separation > SEPARATION {
        out.push_str(
            "That is 6 px times HarnessConfig::max_widget_scale, since a widget in a scaled \
             float sees window distances multiplied by its scale. ",
        );
    }
    out.push_str(
        "iced counts two presses on one widget under 6 px apart as a double click if they \
         are less than 300 ms apart in real time (iced_core/src/mouse/click.rs:80), so this \
         click could ",
    );
    let editable = role.capabilities().contains(Capabilities::EDITABLE);
    if editable {
        out.push_str("select a word on one run and place the caret on another. ");
    } else {
        out.push_str("count as a double click on one run and a single click on another. ");
    }
    match reason {
        MergeReason::PositionMatters if editable => out.push_str(
            "icedwright does not move presses in a text box, because the position sets the caret.",
        ),
        MergeReason::PositionMatters => out.push_str(
            "icedwright does not move this press, because the position matters to this widget.",
        ),
        MergeReason::FixedPosition => {
            out.push_str("The test fixed this position, so it was not moved.");
        }
        MergeReason::NoFreePoint { .. } => {
            let _ = write!(
                out,
                "No point inside the target is {separation} px clear of every earlier press."
            );
        }
    }
    if let MergeReason::NoFreePoint {
        presses,
        width,
        height,
    } = reason
    {
        let _ = write!(
            out,
            "\n\nThis test has already sent {presses} presses with this mouse button in this \
             window, and every one still counts: iced keeps a widget's last click until that \
             widget takes another press, and icedwright cannot see every widget that counts \
             clicks or tell which of them took a later press. So a target takes only as many \
             presses as fit {separation} px apart inside its visible {width}x{height} px, fewer when \
             targets of the same size share them.\n\nEach test starts with no presses, so \
             split these clicks across tests, or reach the same state without the pointer, \
             through the keyboard or Harness::dispatch."
        );
        return out;
    }
    if editable {
        out.push_str(
            "\n\nTo focus the field, use focus(). To place the caret, use press(chord!(End)) \
             or select_text_range(..), which use the keyboard.",
        );
    } else {
        out.push_str("\n\nPress at a different position, or use the keyboard.");
    }
    out
}

/// Whether the press point sets a caret, a value or a drawing position.
#[must_use]
pub fn position_matters(node: &Node) -> bool {
    let capabilities = node.role.capabilities();
    capabilities.contains(Capabilities::EDITABLE)
        || capabilities.contains(Capabilities::RANGE_VALUE)
        || node.text_geometry.is_some()
        || matches!(node.kind, Kind::Inferred(OperationKind::TextInput))
        || node.role == Role::Canvas
}

/// Where to press `node` with `button`, aiming at `wanted`. A press clear of every earlier one
/// goes where it was aimed. Otherwise it moves to the nearest clear point inside the node's
/// visible part, unless the position matters to the node or was fixed by the test, or no
/// clear point is left, which is a refusal.
pub fn place_press(
    history: &PressHistory,
    tree: &SemanticTree,
    node: &NodePath,
    button: Button,
    wanted: Logical<Point>,
    position_fixed: bool,
) -> Result<Placement, ClickRefused> {
    let Some(target) = tree.node_at(node) else {
        return Ok(Placement {
            point: wanted,
            nudged_from: None,
        });
    };
    let window = target.window;
    let aimed = RecordedPress::at(tree, window, button, wanted.0);
    let Some((earlier, frame)) = history.conflict(&aimed) else {
        return Ok(Placement {
            point: wanted,
            nudged_from: None,
        });
    };
    let refuse = |reason| ClickRefused::WouldMerge {
        node: node.clone(),
        role: target.role,
        at: wanted,
        earlier: Logical(earlier.point),
        frame,
        separation: history.separation(),
        reason,
    };
    if position_matters(target) {
        return Err(refuse(MergeReason::PositionMatters));
    }
    if position_fixed {
        return Err(refuse(MergeReason::FixedPosition));
    }
    let free = candidates(target, wanted.0).find(|point| {
        history
            .conflict(&RecordedPress::at(tree, window, button, *point))
            .is_none()
    });
    let Some(point) = free else {
        let visible = crate::actionability::visible_part(target);
        let whole = |side: f32| side.max(0.0).round() as u32;
        return Err(refuse(MergeReason::NoFreePoint {
            presses: history.count(button, window),
            width: visible.map_or(0, |rect| whole(rect.width)),
            height: visible.map_or(0, |rect| whole(rect.height)),
        }));
    };
    Ok(Placement {
        point: Logical(point),
        nudged_from: Some(wanted),
    })
}

/// Whole-pixel steps from `wanted` inside the node's visible part, at least a pixel in from
/// each edge, nearest first.
fn candidates(target: &Node, wanted: Point) -> impl Iterator<Item = Point> {
    let mut points = Vec::new();
    if let Some(visible) = crate::actionability::visible_part(target) {
        let inside = |p: Point| {
            p.x >= visible.x + 1.0
                && p.y >= visible.y + 1.0
                && p.x <= visible.x + visible.width - 1.0
                && p.y <= visible.y + visible.height - 1.0
        };
        for dy in -SEARCH_RADIUS..=SEARCH_RADIUS {
            for dx in -SEARCH_RADIUS..=SEARCH_RADIUS {
                let squared = dx * dx + dy * dy;
                if squared == 0 || squared > SEARCH_RADIUS * SEARCH_RADIUS {
                    continue;
                }
                let point = wanted + Vector::new(dx as f32, dy as f32);
                if inside(point) {
                    points.push((squared, dy, dx, point));
                }
            }
        }
    }
    points.sort_by_key(|(squared, dy, dx, _)| (*squared, *dy, *dx));
    points.into_iter().map(|(_, _, _, point)| point)
}

/// Whether `node` may take a double or triple click: only when it declares
/// `click-clock = "probe"` and nothing around it declares `"iced"`.
pub fn multi_click_allowed(tree: &SemanticTree, node: &NodePath) -> Result<(), ClickRefused> {
    let Some(target) = tree.node_at(node) else {
        return Ok(());
    };
    let refuse = |counter| ClickRefused::RealClockClickCount {
        node: node.clone(),
        counter,
    };
    let iced = ClickClock::Iced.as_str();
    let around =
        std::iter::once(target).chain(tree.ancestors(target.id).filter_map(|id| tree.get(id)));
    for declaring in around {
        if declaring.props.get(ClickClock::PROP).map(String::as_str) == Some(iced) {
            return Err(refuse(RealCounter::DeclaredIced(declaring.path.clone())));
        }
    }
    if target.props.get(ClickClock::PROP).map(String::as_str) == Some(ClickClock::Probe.as_str()) {
        return Ok(());
    }
    Err(refuse(match &target.kind {
        Kind::Inferred(OperationKind::TextInput) => RealCounter::TextInput,
        Kind::Inferred(kind) => RealCounter::Inferred(kind.name()),
        Kind::Annotated(_) | Kind::Component(_) => RealCounter::Undeclared(target.role),
    }))
}
