//! The step viewer the trace viewer and headed mode share: which step is selected, which
//! snapshot and detail tab are shown, the step the filmstrip previews, and the locator picker.
//! Its [`update`](Viewer::update) is pure and works over any list of steps, so both pages
//! behave the same and are tested without a window.

use std::sync::Arc;

use iced_cube::layout::split_pane::{self, Extent};
use icedwright_semantics::{NodeId, SemanticTree};
use icedwright_types::Point;

use crate::frame::FrameImage;
use crate::inspect::{self, Picked, Query};
use crate::model::StepModel;
pub use crate::widgets::compare::{Mark, Outline};

/// Which frame the snapshot pane shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SnapshotTab {
    /// The frame before an action with its target and point marked, as it was acted on.
    Action,
    /// The frame before the step.
    Before,
    /// The frame after the step.
    After,
    /// Before left of a divider, after right of it.
    Compare,
}

impl SnapshotTab {
    /// Every tab, in order.
    pub const ALL: [SnapshotTab; 4] = [
        SnapshotTab::Action,
        SnapshotTab::Before,
        SnapshotTab::After,
        SnapshotTab::Compare,
    ];

    /// The tab's label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            SnapshotTab::Action => "Action",
            SnapshotTab::Before => "Before",
            SnapshotTab::After => "After",
            SnapshotTab::Compare => "Compare",
        }
    }

    /// What the tab shows, in a few words beside the tabs.
    #[must_use]
    pub const fn meaning(self) -> &'static str {
        match self {
            SnapshotTab::Action => "The moment the step acted, with its input marked",
            SnapshotTab::Before => "The window before the step ran",
            SnapshotTab::After => "The window the step left",
            SnapshotTab::Compare => "Before left of the divider, after right of it",
        }
    }

    /// The key that picks the tab.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            SnapshotTab::Action => "1",
            SnapshotTab::Before => "2",
            SnapshotTab::After => "3",
            SnapshotTab::Compare => "4",
        }
    }
}

/// The detail tabs under the snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DetailTab {
    /// The call: kind, locator, timing, outcome and error.
    Call,
    /// The call log: what the harness did on the way and each attempt of an `expect`.
    Log,
    /// Task and timer activity during the step.
    Tasks,
    /// The app's messages during the step.
    Messages,
    /// The state diff, when the test recorded one.
    State,
    /// The semantic tree after the step, with its diff and node picking.
    Tree,
    /// The locator picker: suggestions for the picked node and a typed locator's matches.
    Locator,
    /// The test's source around the call.
    Source,
    /// Files the test attached.
    Attachments,
}

impl DetailTab {
    /// Every tab, in order.
    pub const ALL: [DetailTab; 9] = [
        DetailTab::Call,
        DetailTab::Log,
        DetailTab::Tasks,
        DetailTab::Messages,
        DetailTab::State,
        DetailTab::Tree,
        DetailTab::Locator,
        DetailTab::Source,
        DetailTab::Attachments,
    ];

    /// The tab's label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            DetailTab::Call => "Call",
            DetailTab::Log => "Log",
            DetailTab::Tasks => "Tasks",
            DetailTab::Messages => "Messages",
            DetailTab::State => "State",
            DetailTab::Tree => "Tree",
            DetailTab::Locator => "Locator",
            DetailTab::Source => "Source",
            DetailTab::Attachments => "Attachments",
        }
    }
}

/// Which part a narrow window shows, since the panes do not fit side by side.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NarrowPane {
    /// The actions list.
    Actions,
    /// The snapshot.
    Snapshot,
    /// The detail tabs.
    Details,
}

impl NarrowPane {
    /// Every pane, in order.
    pub const ALL: [NarrowPane; 3] = [
        NarrowPane::Actions,
        NarrowPane::Snapshot,
        NarrowPane::Details,
    ];

    /// The pane's label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            NarrowPane::Actions => "Actions",
            NarrowPane::Snapshot => "Snapshot",
            NarrowPane::Details => "Details",
        }
    }
}

/// What the viewer reacts to.
#[derive(Debug, Clone)]
pub enum ViewerMessage {
    /// A step was chosen from the list or the filmstrip.
    Select(usize),
    /// The step before the selected one.
    Previous,
    /// The step after the selected one.
    Next,
    /// The first step.
    First,
    /// The last step.
    Last,
    /// The next failing step after the selected one, wrapping round.
    NextFailure,
    /// The filmstrip's pointer is over a step, or left it.
    Preview(Option<usize>),
    /// A snapshot tab was chosen.
    Snapshot(SnapshotTab),
    /// A detail tab was chosen.
    Tab(DetailTab),
    /// Turns the locator picker on or off.
    TogglePicking,
    /// The typed locator changed.
    LocatorChanged(String),
    /// The pointer is over a tree row.
    TreeHovered(Option<NodeId>),
    /// A tree row was pressed.
    TreePicked(NodeId),
    /// The pointer moved over the snapshot.
    FrameHovered(Option<Point>),
    /// The snapshot was pressed.
    FramePressed(Point),
    /// The compare divider moved.
    Divider(f32),
    /// The actions filter changed.
    Filter(String),
    /// A narrow window's pane switcher.
    Narrow(NarrowPane),
    /// The split between the actions list and the rest.
    Panes(split_pane::Event),
    /// The split between the snapshot and the details.
    Details(split_pane::Event),
    /// Stops picking, or clears what was picked.
    Escape,
    /// Shows or hides the details dock.
    ToggleDetails,
    /// Draws the snapshot at this many screen pixels per frame pixel, or fitted when `None`.
    Zoom(Option<f32>),
    /// Opens or closes the menu of detail tabs that do not fit.
    MoreTabs(bool),
}

/// The closest and furthest the snapshot zooms.
pub const ZOOM_RANGE: (f32, f32) = (0.25, 8.0);

/// One step viewer.
#[derive(Debug, Clone)]
pub struct Viewer {
    /// The selected step.
    pub selected: usize,
    /// The step the filmstrip's pointer is over, shown in the snapshot while it stays.
    pub preview: Option<usize>,
    /// The snapshot tab.
    pub snapshot: SnapshotTab,
    /// The detail tab.
    pub tab: DetailTab,
    /// Whether hovering the snapshot picks nodes.
    pub picking: bool,
    /// The typed locator.
    pub locator: String,
    /// The node under the pointer, in the tree or the snapshot.
    pub hovered: Option<NodeId>,
    /// The node picked from the tree or the snapshot.
    pub picked: Option<Picked>,
    /// The compare divider, 0 to 1.
    pub divider: f32,
    /// Only steps whose label contains this, ignoring case, are listed.
    pub filter: String,
    /// What a narrow window shows.
    pub narrow: NarrowPane,
    /// The split between the actions list and the rest.
    pub panes: split_pane::State,
    /// The split between the snapshot and the details.
    pub details: split_pane::State,
    /// Whether the details dock under the snapshot is shown.
    pub details_open: bool,
    /// The snapshot's zoom: screen pixels per frame pixel, or fitted when `None`.
    pub zoom: Option<f32>,
    /// Whether the menu of detail tabs that do not fit is open.
    pub more_tabs: bool,
}

impl Default for Viewer {
    fn default() -> Self {
        Self {
            selected: 0,
            preview: None,
            snapshot: SnapshotTab::After,
            tab: DetailTab::Call,
            picking: false,
            locator: String::new(),
            hovered: None,
            picked: None,
            divider: 0.5,
            filter: String::new(),
            narrow: NarrowPane::Snapshot,
            panes: split_pane::State::new(0.3).min(Extent::Pixels(280.0), Extent::Pixels(360.0)),
            // The details keep room for four property rows; the snapshot takes the rest.
            details: split_pane::State::new(0.8).min(Extent::Pixels(200.0), Extent::Pixels(150.0)),
            details_open: true,
            zoom: None,
            more_tabs: false,
        }
    }
}

/// What a step's snapshot pane draws.
#[derive(Debug, Clone, Default)]
pub struct Shown<'a> {
    /// The frame left of the divider, for a compare.
    pub before: Option<&'a FrameImage>,
    /// The frame drawn, or right of the divider.
    pub after: Option<&'a FrameImage>,
    /// The tree the frame shows, for hovering and picking.
    pub tree: Option<&'a Arc<SemanticTree>>,
    /// The point the action used, on the action snapshot: a mouse press, never a key.
    pub point: Option<Point>,
    /// Where the mouse is in the frame shown, for a mouse step only: where the last pointer
    /// action left it before the step, or where the step pressed after it.
    pub cursor: Option<Point>,
    /// The key chord or text a keyboard step entered, and the node it went to.
    pub badge: Option<(Option<icedwright_types::Rect>, String)>,
    /// Whether the step left the frame as it found it.
    pub unchanged: bool,
    /// What it says the frame is.
    pub caption: String,
}

/// What the caption adds when a step drew nothing new.
pub const NO_CHANGE: &str = "No visual change in this step";

impl Viewer {
    /// The step the snapshot shows: the previewed one while the filmstrip is hovered.
    #[must_use]
    pub fn shown_index(&self) -> usize {
        self.preview.unwrap_or(self.selected)
    }

    /// The frames, tree and marker the snapshot pane draws for `steps`.
    #[must_use]
    pub fn shown<'a>(&self, steps: &'a [StepModel]) -> Shown<'a> {
        let index = self.shown_index();
        let Some(step) = steps.get(index) else {
            return Shown::default();
        };
        let number = index + 1;
        let previewing = if self.preview.is_some_and(|p| p != self.selected) {
            "Preview: "
        } else {
            ""
        };
        let (before, after, tree, point, what) = match self.snapshot {
            SnapshotTab::Action => (
                None,
                step.frame_before.as_ref().or(step.frame_after.as_ref()),
                Some(&step.tree_before),
                step.action_point(),
                "as it was acted on",
            ),
            SnapshotTab::Before => (
                None,
                step.frame_before.as_ref(),
                Some(&step.tree_before),
                None,
                "before",
            ),
            SnapshotTab::After => (
                None,
                step.frame_after.as_ref(),
                Some(&step.tree_after),
                None,
                "after",
            ),
            SnapshotTab::Compare => (
                step.frame_before.as_ref(),
                step.frame_after.as_ref(),
                Some(&step.tree_after),
                None,
                "before and after",
            ),
        };
        let unchanged = self.snapshot != SnapshotTab::Before && step.visual_change() == Some(false);
        let caption = match (after.is_none() && before.is_none(), previewing.is_empty()) {
            (true, true) => format!("No frame was kept for step {number}"),
            (true, false) => format!("{previewing}no frame was kept for step {number}"),
            (false, true) => format!("Step {number}, {what}"),
            (false, false) => format!("{previewing}step {number}, {what}"),
        };
        let caption = if unchanged {
            format!("{caption}  ·  {NO_CHANGE}")
        } else {
            caption
        };
        let cursor = match self.snapshot {
            _ if !step.uses_pointer() => None,
            SnapshotTab::Before => crate::model::pointer_before(steps, index),
            SnapshotTab::Action => None,
            SnapshotTab::After | SnapshotTab::Compare => step.action_point(),
        };
        let badge = (self.snapshot != SnapshotTab::Before)
            .then(|| step.marker())
            .flatten()
            .and_then(|marker| {
                let on = match &marker {
                    crate::model::Marker::Keys { on, .. }
                    | crate::model::Marker::Typed { on, .. } => *on,
                    crate::model::Marker::Pointer(_) => None,
                };
                marker.label().map(|label| (on, label))
            });
        Shown {
            before,
            after,
            tree,
            point,
            cursor,
            badge,
            unchanged,
            caption,
        }
    }

    /// The outlines over the snapshot: the step's target, the hovered and picked nodes, and
    /// every match of the typed locator.
    #[must_use]
    pub fn outlines(&self, steps: &[StepModel]) -> Vec<Outline> {
        let Some(step) = steps.get(self.shown_index()) else {
            return Vec::new();
        };
        let tree = self.shown(steps).tree.cloned();
        let mut outlines: Vec<Outline> = step
            .acted_on()
            .map(|rect| Outline::new(rect, Mark::Target))
            .into_iter()
            .collect();
        if step.acted_on().is_none() {
            outlines.extend(step.closest().map(|rect| Outline::new(rect, Mark::Closest)));
        }
        if let Some(tree) = &tree {
            outlines.extend(
                self.query(tree)
                    .matches
                    .into_iter()
                    .map(|rect| Outline::new(rect, Mark::Match)),
            );
            let hovered = self.hovered.and_then(|id| tree.get(id)).map(|n| n.bounds);
            outlines.extend(hovered.map(|rect| Outline::new(rect, Mark::Hovered)));
        }
        outlines.extend(
            self.picked
                .as_ref()
                .map(|picked| Outline::new(picked.bounds, Mark::Picked)),
        );
        outlines.retain(|o| o.rect.width > 0.0 && o.rect.height > 0.0);
        outlines
    }

    /// What the typed locator matches in `tree`.
    #[must_use]
    pub fn query(&self, tree: &SemanticTree) -> Query {
        inspect::query(tree, &self.locator)
    }

    /// The indices of the steps the filter lets through, in order.
    #[must_use]
    pub fn visible(&self, steps: &[StepModel]) -> Vec<usize> {
        let filter = self.filter.trim().to_lowercase();
        steps
            .iter()
            .enumerate()
            .filter(|(_, step)| filter.is_empty() || step.label.to_lowercase().contains(&filter))
            .map(|(index, _)| index)
            .collect()
    }

    /// Selects `index`, clamped to `count` steps, and forgets what was hovered and picked on
    /// the step before.
    pub fn select(&mut self, index: usize, count: usize) {
        self.selected = index.min(count.saturating_sub(1));
        self.preview = None;
        self.hovered = None;
        self.picked = None;
    }

    /// Applies one message over `steps`.
    pub fn update(&mut self, message: ViewerMessage, steps: &[StepModel]) {
        let count = steps.len();
        // Stepping moves between the steps the filter lists, staying put at either end.
        let listed = || self.visible(steps);
        match message {
            ViewerMessage::Select(index) => self.select(index, count),
            ViewerMessage::Previous => {
                let index = listed().into_iter().rfind(|i| *i < self.selected);
                self.select(index.unwrap_or(self.selected), count);
            }
            ViewerMessage::Next => {
                let index = listed().into_iter().find(|i| *i > self.selected);
                self.select(index.unwrap_or(self.selected), count);
            }
            ViewerMessage::First => {
                let index = listed().first().copied();
                self.select(index.unwrap_or(self.selected), count);
            }
            ViewerMessage::Last => {
                let index = listed().last().copied();
                self.select(index.unwrap_or(self.selected), count);
            }
            ViewerMessage::NextFailure => {
                let failing: Vec<usize> = listed()
                    .into_iter()
                    .filter(|i| steps.get(*i).is_some_and(|step| step.failed()))
                    .collect();
                let after = failing.iter().find(|i| **i > self.selected);
                if let Some(&index) = after.or(failing.first()) {
                    self.select(index, count);
                }
            }
            ViewerMessage::Preview(index) => self.preview = index.filter(|i| *i < count),
            ViewerMessage::Snapshot(tab) => self.snapshot = tab,
            ViewerMessage::Tab(tab) => {
                self.tab = tab;
                self.more_tabs = false;
            }
            ViewerMessage::MoreTabs(open) => self.more_tabs = open,
            ViewerMessage::TogglePicking => {
                self.picking = !self.picking;
                if self.picking {
                    self.tab = DetailTab::Locator;
                }
            }
            ViewerMessage::LocatorChanged(locator) => self.locator = locator,
            ViewerMessage::TreeHovered(node) => self.hovered = node,
            ViewerMessage::TreePicked(node) => {
                let tree = self.shown(steps).tree.cloned();
                self.picked = tree.and_then(|tree| inspect::picked(&tree, node));
            }
            ViewerMessage::FrameHovered(point) => {
                let tree = self.shown(steps).tree.cloned();
                self.hovered = point
                    .zip(tree)
                    .and_then(|(point, tree)| inspect::pick(&tree, point))
                    .map(|picked| picked.node);
            }
            ViewerMessage::FramePressed(point) => {
                let tree = self.shown(steps).tree.cloned();
                self.picked = tree.and_then(|tree| inspect::pick(&tree, point));
                if self.picked.is_some() {
                    self.tab = DetailTab::Locator;
                    self.picking = false;
                }
            }
            ViewerMessage::Divider(ratio) => self.divider = ratio.clamp(0.0, 1.0),
            ViewerMessage::Filter(filter) => self.filter = filter,
            ViewerMessage::Narrow(pane) => self.narrow = pane,
            ViewerMessage::Panes(event) => {
                let _ = self.panes.update(event);
            }
            ViewerMessage::Details(event) => {
                let _ = self.details.update(event);
            }
            ViewerMessage::ToggleDetails => self.details_open = !self.details_open,
            ViewerMessage::Zoom(zoom) => {
                self.zoom = zoom.map(|z| z.clamp(ZOOM_RANGE.0, ZOOM_RANGE.1));
            }
            ViewerMessage::Escape => {
                if self.picking {
                    self.picking = false;
                } else {
                    self.picked = None;
                    self.hovered = None;
                }
            }
        }
    }

    /// The text Copy puts on the clipboard: the picked node's best locator, or the selected
    /// step's locator, as Rust code.
    #[must_use]
    pub fn copy_text(&self, steps: &[StepModel]) -> Option<String> {
        self.picked
            .as_ref()
            .and_then(Picked::recommended)
            .or_else(|| {
                steps
                    .get(self.selected)
                    .and_then(|step| step.locator())
                    .map(sel_code)
            })
    }
}

/// The ruler's anchors: each step's start in virtual time (from the first) and its place,
/// then the end of the last step, with the step a paused test waits before after it when
/// `next`. Places follow time, but every step is kept at least half an even share from the
/// one before, so steps at the same instant stay apart and each can be picked.
fn anchors(steps: &[StepModel], next: bool) -> (Vec<(u128, f32)>, Option<f32>) {
    let (points, next_place, _) = anchors_and_breaks(steps, next);
    (points, next_place)
}

/// The stretches of the ruler where a step was pushed along to keep it apart from the one
/// before, each a start and an end 0 to 1: there time does not run evenly, so the ruler marks
/// them as breaks.
#[must_use]
pub fn ruler_breaks(steps: &[StepModel], next: bool) -> Vec<(f32, f32)> {
    anchors_and_breaks(steps, next).2
}

type Anchors = (Vec<(u128, f32)>, Option<f32>, Vec<(f32, f32)>);

fn anchors_and_breaks(steps: &[StepModel], next: bool) -> Anchors {
    let count = steps.len() + usize::from(next);
    let first = steps
        .first()
        .map_or(0, |s| s.step.virtual_start.as_millis());
    let end = steps
        .last()
        .map_or(0, |s| s.step.virtual_end.as_millis())
        .saturating_sub(first);
    let gap = if count < 2 {
        0.0
    } else {
        0.5 / (count - 1) as f32
    };
    let raw = |t: u128| {
        if end == 0 { 0.0 } else { t as f32 / end as f32 }
    };
    let mut points: Vec<(u128, f32)> = Vec::with_capacity(steps.len() + 1);
    let mut breaks: Vec<(f32, f32)> = Vec::new();
    let mut previous: Option<f32> = None;
    for step in steps {
        let t = step.step.virtual_start.as_millis().saturating_sub(first);
        let place = previous.map_or(raw(t), |p| raw(t).max(p + gap));
        if end > 0
            && let Some(p) = previous
            && raw(t) < p + gap - f32::EPSILON
        {
            breaks.push((p, place));
        }
        points.push((t, place));
        previous = Some(place);
    }
    let last = previous.unwrap_or(0.0);
    let end_place = if end == 0 { last } else { raw(end).max(last) };
    let next_place = next.then_some(if steps.is_empty() {
        0.0
    } else {
        end_place + gap
    });
    let scale = next_place.unwrap_or(end_place);
    let scale = if scale <= f32::EPSILON { 1.0 } else { scale };
    points.push((end, end_place));
    let points = points.into_iter().map(|(t, p)| (t, p / scale)).collect();
    let breaks = breaks
        .into_iter()
        .map(|(a, b)| (a / scale, b / scale))
        .collect();
    (points, next_place.map(|p| p / scale), breaks)
}

/// Where each step sits along the filmstrip, 0 to 1: by when it started in virtual time,
/// with steps at the same instant kept apart, or evenly when time never moved. `next` adds
/// the step a paused test waits before, after the last.
#[must_use]
pub fn positions(steps: &[StepModel], next: bool) -> Vec<f32> {
    let (points, next_place) = anchors(steps, next);
    let mut at: Vec<f32> = points.iter().take(steps.len()).map(|(_, p)| *p).collect();
    at.extend(next_place);
    at
}

/// Where virtual time `t` (from the first step) falls along the ruler, between the anchors
/// either side of it.
fn place_of_time(points: &[(u128, f32)], t: u128) -> f32 {
    let after = points.iter().position(|(at, _)| *at >= t);
    match after {
        Some(0) | None => points
            .get(after.unwrap_or(points.len().saturating_sub(1)))
            .map_or(0.0, |p| p.1),
        Some(i) => {
            let (Some(a), Some(b)) = (points.get(i - 1), points.get(i)) else {
                return 0.0;
            };
            if b.0 == a.0 {
                return a.1;
            }
            a.1 + (b.1 - a.1) * (t - a.0) as f32 / (b.0 - a.0) as f32
        }
    }
}

/// The ruler's labelled marks, each a place 0 to 1 and its label: regular steps of virtual
/// time, 1, 2 or 5 of a power of ten, at most eight; or step numbers when time never moved.
#[must_use]
pub fn ruler_marks(steps: &[StepModel], next: bool) -> Vec<(f32, String)> {
    let first = steps.first().map(|s| s.step.virtual_start.as_millis());
    let last = steps.last().map(|s| s.step.virtual_end.as_millis());
    if let (Some(first), Some(last)) = (first, last)
        && last > first
    {
        let (points, _) = anchors(steps, next);
        let span = last - first;
        let mut unit: u128 = 1;
        let step = loop {
            let found = [1, 2, 5]
                .into_iter()
                .map(|m| m * unit)
                .find(|s| span / s <= 8);
            if let Some(step) = found {
                break step;
            }
            unit *= 10;
        };
        return (0..=span / step)
            .map(|k| {
                let at = k * step;
                (
                    place_of_time(&points, at),
                    crate::export::duration(icedwright_types::VirtualDuration::from_millis(
                        u64::try_from(at).unwrap_or(u64::MAX),
                    )),
                )
            })
            .collect();
    }
    let count = steps.len() + usize::from(next);
    if count == 0 {
        return vec![(0.0, "0 ms".to_owned())];
    }
    let stride = count.div_ceil(10).max(1);
    let places = positions(steps, next);
    (0..count)
        .step_by(stride)
        .filter_map(|i| places.get(i).map(|p| (*p, format!("{}", i + 1))))
        .collect()
}

/// A canonical locator as a `sel!` call the recorder would write.
#[must_use]
pub fn sel_code(locator: &str) -> String {
    format!("ui.locate(&sel!({locator:?}))")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::StudioError;
    use crate::model::TraceModel;

    #[test]
    fn steps_sit_by_time_and_the_ruler_counts_in_round_steps() -> Result<(), StudioError> {
        let mut steps = TraceModel::load(crate::fixture::trace_bytes()?)?.steps;
        let at = positions(&steps, false);
        assert_eq!(at.len(), steps.len());
        assert_eq!(at.first(), Some(&0.0));
        assert!(at.windows(2).all(|w| w[0] <= w[1]), "{at:?}");
        let marks = ruler_marks(&steps, false);
        assert_eq!(marks.first().map(|m| m.1.as_str()), Some("0 ms"));
        assert!(marks.len() <= 9 && marks.len() >= 2, "{marks:?}");
        for step in &mut steps {
            step.step.virtual_start = icedwright_types::VirtualDuration::from_millis(0);
            step.step.virtual_end = icedwright_types::VirtualDuration::from_millis(0);
        }
        let even = positions(&steps, true);
        assert_eq!(even.len(), steps.len() + 1);
        assert_eq!(even.last(), Some(&1.0));
        let numbered = ruler_marks(&steps, true);
        assert_eq!(numbered.first().map(|m| m.1.as_str()), Some("1"));
        assert_eq!(ruler_marks(&[], false), [(0.0, "0 ms".to_owned())]);
        assert_eq!(ruler_breaks(&steps, true), []);
        Ok(())
    }

    #[test]
    fn stepping_moves_only_between_the_steps_the_filter_lists() -> Result<(), StudioError> {
        let steps = TraceModel::load(crate::fixture::trace_bytes()?)?.steps;
        let mut viewer = Viewer::default();
        viewer.update(ViewerMessage::Filter("c".to_owned()), &steps);
        let visible = viewer.visible(&steps);
        assert!(
            visible.len() >= 2 && visible.len() < steps.len(),
            "{visible:?}"
        );
        let (Some(&first), Some(&last)) = (visible.first(), visible.last()) else {
            return Err(StudioError::Trace("nothing listed".to_owned()));
        };
        viewer.update(ViewerMessage::Last, &steps);
        assert_eq!(viewer.selected, last);
        viewer.update(ViewerMessage::Next, &steps);
        assert_eq!(viewer.selected, last);
        viewer.update(ViewerMessage::First, &steps);
        assert_eq!(viewer.selected, first);
        viewer.update(ViewerMessage::Previous, &steps);
        assert_eq!(viewer.selected, first);
        for _ in 0..steps.len() {
            viewer.update(ViewerMessage::Next, &steps);
            assert!(visible.contains(&viewer.selected), "{}", viewer.selected);
        }
        Ok(())
    }

    #[test]
    fn the_mouse_is_drawn_only_on_mouse_steps() -> Result<(), StudioError> {
        let steps = TraceModel::load(crate::fixture::trace_bytes()?)?.steps;
        let fill = steps.iter().position(|s| s.label.starts_with("fill"));
        let click = steps.iter().position(|s| s.label.starts_with("click"));
        let (Some(fill), Some(click)) = (fill, click) else {
            return Err(StudioError::Trace(
                "the fixture has no fill or click".to_owned(),
            ));
        };
        let mut viewer = Viewer::default();
        for tab in SnapshotTab::ALL {
            viewer.snapshot = tab;
            viewer.selected = fill;
            assert_eq!(viewer.shown(&steps).cursor, None, "{tab:?}");
        }
        viewer.snapshot = SnapshotTab::After;
        viewer.selected = click;
        assert!(viewer.shown(&steps).cursor.is_some());
        Ok(())
    }

    #[test]
    fn steps_at_one_instant_are_spread_and_marked_as_a_break() -> Result<(), StudioError> {
        let mut steps = TraceModel::load(crate::fixture::trace_bytes()?)?.steps;
        steps.truncate(3);
        let times = [(0, 0), (0, 0), (0, 1000)];
        for (step, (start, end)) in steps.iter_mut().zip(times) {
            step.step.virtual_start = icedwright_types::VirtualDuration::from_millis(start);
            step.step.virtual_end = icedwright_types::VirtualDuration::from_millis(end);
        }
        let at = positions(&steps, false);
        let breaks = ruler_breaks(&steps, false);
        assert_eq!(breaks.len(), 2, "{breaks:?}");
        assert_eq!(breaks.first().map(|b| b.0), at.first().copied());
        assert_eq!(breaks.last().map(|b| b.1), at.get(2).copied());
        Ok(())
    }
}
