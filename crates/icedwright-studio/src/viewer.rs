//! The step viewer the trace viewer and headed mode share: which step is selected, which
//! snapshot and detail tab are shown, the step the filmstrip previews, and the locator picker.
//! Its [`update`](Viewer::update) is pure and works over any list of steps, so both pages
//! behave the same and are tested without a window.

use std::sync::Arc;
use std::time::Duration;

use iced_cube::data::timeline::{self, Timing};
use iced_cube::layout::split_pane::{self, Extent};
use icedwright_semantics::{NodeId, SemanticTree};
use icedwright_types::{Point, VirtualDuration};

use crate::frame::FrameImage;
use crate::inspect::{self, Picked, Query};
use crate::model::StepModel;
pub use crate::widgets::frame_view::{Mark, Outline};
pub use iced_cube::data::image_compare::Mode as CompareMode;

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
            SnapshotTab::Compare => "The window before the step and after it",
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
    /// The pointer is over a step's thumbnail or row, or left it.
    Preview(Option<usize>),
    /// The pointer is over a step on the timeline, or left it.
    TimelineHover(Option<usize>),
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
    /// The compare shows its frames another way.
    CompareMode(CompareMode),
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
    /// The step whose thumbnail or row the pointer is over, shown in the snapshot while it
    /// stays.
    pub preview: Option<usize>,
    /// The step the pointer is over on the timeline. It is kept apart from `preview` because
    /// moving from the timeline to a thumbnail reports the thumbnail before the timeline says
    /// the pointer left.
    pub timeline_hover: Option<usize>,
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
    /// How the compare shows the frames before and after.
    pub compare: CompareMode,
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
            timeline_hover: None,
            snapshot: SnapshotTab::After,
            tab: DetailTab::Call,
            picking: false,
            locator: String::new(),
            hovered: None,
            picked: None,
            divider: 0.5,
            compare: CompareMode::Slider,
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
    /// The step the pointer previews, over a thumbnail, a row or the timeline.
    #[must_use]
    pub fn previewed(&self) -> Option<usize> {
        self.preview.or(self.timeline_hover)
    }

    /// The step the snapshot shows: the previewed one while the filmstrip is hovered.
    #[must_use]
    pub fn shown_index(&self) -> usize {
        self.previewed().unwrap_or(self.selected)
    }

    /// The frames, tree and marker the snapshot pane draws for `steps`.
    #[must_use]
    pub fn shown<'a>(&self, steps: &'a [StepModel]) -> Shown<'a> {
        let index = self.shown_index();
        let Some(step) = steps.get(index) else {
            return Shown::default();
        };
        let number = index + 1;
        let previewing = if self.previewed().is_some_and(|p| p != self.selected) {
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
        self.timeline_hover = None;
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
            ViewerMessage::TimelineHover(index) => {
                self.timeline_hover = index.filter(|i| *i < count);
            }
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
            ViewerMessage::CompareMode(mode) => self.compare = mode,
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

/// Gaps between steps longer than this many times the median gap count as idle.
const IDLE_FACTOR: u32 = 10;
/// No gap shorter than this counts as idle.
const IDLE_FLOOR: Duration = Duration::from_millis(250);

/// When a trace's steps happened in virtual time, as the timeline places them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StepTimes {
    /// When each step began, then, while a test is paused, the end of the last step for the
    /// step it waits before.
    pub times: Vec<Duration>,
    /// When the last step ended.
    pub end: Duration,
    /// Gaps longer than this are drawn this long, with a break in the track.
    pub idle: Duration,
}

impl StepTimes {
    /// The times of `steps`, with the step a paused test waits before after them when `next`.
    #[must_use]
    pub fn of(steps: &[StepModel], next: bool) -> Self {
        let mut times: Vec<Duration> = steps
            .iter()
            .map(|step| step.step.virtual_start.as_std())
            .collect();
        let end = steps
            .last()
            .map_or(Duration::ZERO, |step| step.step.virtual_end.as_std());
        if next {
            times.push(end);
        }
        let idle = idle_gap(&times, end);
        Self { times, end, idle }
    }

    /// Whether any virtual time passes over the steps. When none does, the timeline spaces
    /// them evenly and numbers them on its ruler.
    #[must_use]
    pub fn moves(&self) -> bool {
        self.times.first().is_some_and(|first| self.end > *first)
    }

    /// Where the timeline places the steps by time, worked out as it does, when time moves.
    #[must_use]
    pub fn timing(&self) -> Option<Timing> {
        self.moves()
            .then(|| Timing::new(&self.times, Some(self.end), Some(self.idle)))
    }

    /// Where each step's tick sits along the timeline, 0 to 1.
    #[must_use]
    pub fn places(&self) -> Vec<f32> {
        match self.timing() {
            Some(timing) => timing.positions().to_vec(),
            None => even_places(self.times.len()),
        }
    }
}

/// Where `count` evenly spaced ticks sit along the timeline, 0 to 1.
#[must_use]
pub fn even_places(count: usize) -> Vec<f32> {
    (0..count)
        .map(|index| timeline::position_of(index, 1.0, count))
        .collect()
}

/// How long a gap between steps at `times`, running on to `end`, must be to count as idle:
/// ten times the median of the gaps in which time passed, and at least a quarter of a second.
/// A run that waits once for minutes then keeps its busy stretches readable.
#[must_use]
pub fn idle_gap(times: &[Duration], end: Duration) -> Duration {
    let after = times.iter().skip(1).chain(std::iter::once(&end));
    let mut gaps: Vec<Duration> = times
        .iter()
        .zip(after)
        .map(|(from, to)| to.saturating_sub(*from))
        .filter(|gap| !gap.is_zero())
        .collect();
    gaps.sort_unstable();
    let median = gaps.get(gaps.len() / 2).copied().unwrap_or_default();
    (median * IDLE_FACTOR).max(IDLE_FLOOR)
}

/// A time on the timeline's ruler, read as the step list reads it.
#[must_use]
pub fn ruler_label(time: Duration) -> String {
    crate::export::duration(VirtualDuration::from(time))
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

    fn ms(millis: u64) -> Duration {
        Duration::from_millis(millis)
    }

    #[test]
    fn steps_take_their_start_times_and_the_next_step_the_last_ones_end() -> Result<(), StudioError>
    {
        let steps = TraceModel::load(crate::fixture::trace_bytes()?)?.steps;
        let starts: Vec<Duration> = steps
            .iter()
            .map(|s| s.step.virtual_start.as_std())
            .collect();
        let end = steps
            .last()
            .map(|s| s.step.virtual_end.as_std())
            .unwrap_or_default();
        let times = StepTimes::of(&steps, false);
        assert_eq!(times.times, starts);
        assert_eq!(times.end, end);
        let paused = StepTimes::of(&steps, true);
        assert_eq!(paused.times.len(), steps.len() + 1);
        assert_eq!(paused.times.last(), Some(&end));
        assert!(paused.moves());
        let places = paused.places();
        assert_eq!(places.len(), steps.len() + 1);
        assert!(places.windows(2).all(|w| w[0] < w[1]), "{places:?}");
        assert_eq!(StepTimes::of(&[], true).times, [Duration::ZERO]);
        Ok(())
    }

    #[test]
    fn steps_where_no_time_passes_sit_evenly() -> Result<(), StudioError> {
        let mut steps = TraceModel::load(crate::fixture::trace_bytes()?)?.steps;
        for step in &mut steps {
            step.step.virtual_start = VirtualDuration::ZERO;
            step.step.virtual_end = VirtualDuration::ZERO;
        }
        let times = StepTimes::of(&steps, true);
        assert!(!times.moves());
        assert_eq!(times.timing(), None);
        let places = times.places();
        assert_eq!(places.len(), steps.len() + 1);
        assert_eq!(places.first(), Some(&0.0));
        assert_eq!(places.last(), Some(&1.0));
        Ok(())
    }

    #[test]
    fn a_long_wait_among_quick_steps_is_drawn_short_with_a_break() {
        let times = [ms(0), ms(16), ms(32), ms(5_032)];
        let idle = idle_gap(&times, ms(5_048));
        assert_eq!(idle, IDLE_FLOOR, "ten times 16 ms is under the floor");
        let timing = Timing::new(&times, Some(ms(5_048)), Some(idle));
        assert_eq!(timing.breaks().len(), 1);
        assert_eq!(
            timing.breaks().first().map(|b| b.hidden),
            Some(ms(5_000) - idle)
        );
    }

    #[test]
    fn steady_gaps_are_never_idle_and_slow_runs_raise_the_bar() {
        let steady = [ms(0), ms(1_000), ms(2_000), ms(3_000)];
        let idle = idle_gap(&steady, ms(4_000));
        assert_eq!(idle, ms(10_000));
        assert!(
            Timing::new(&steady, Some(ms(4_000)), Some(idle))
                .breaks()
                .is_empty()
        );
        assert_eq!(idle_gap(&[ms(0), ms(0)], ms(0)), IDLE_FLOOR);
        assert_eq!(idle_gap(&[], Duration::ZERO), IDLE_FLOOR);
    }

    #[test]
    fn the_ruler_reads_times_as_the_step_list_does() {
        assert_eq!(ruler_label(ms(250)), "250 ms");
        assert_eq!(ruler_label(ms(12_500)), "12.5 s");
    }

    #[test]
    fn the_timeline_previews_until_a_thumbnail_or_row_takes_over() -> Result<(), StudioError> {
        let steps = TraceModel::load(crate::fixture::trace_bytes()?)?.steps;
        let mut viewer = Viewer::default();
        viewer.update(ViewerMessage::TimelineHover(Some(1)), &steps);
        assert_eq!(viewer.shown_index(), 1);
        // Moving from the timeline to a thumbnail reports the thumbnail first.
        viewer.update(ViewerMessage::Preview(Some(2)), &steps);
        viewer.update(ViewerMessage::TimelineHover(None), &steps);
        assert_eq!(viewer.shown_index(), 2);
        viewer.update(ViewerMessage::Preview(None), &steps);
        assert_eq!(viewer.previewed(), None);
        viewer.update(ViewerMessage::TimelineHover(Some(9)), &steps);
        assert_eq!(viewer.previewed(), None, "past the last step");
        viewer.update(ViewerMessage::TimelineHover(Some(1)), &steps);
        viewer.update(ViewerMessage::Select(2), &steps);
        assert_eq!(viewer.previewed(), None, "selecting ends the preview");
        Ok(())
    }

    #[test]
    fn the_compare_keeps_its_mode_and_divider_across_steps() -> Result<(), StudioError> {
        let steps = TraceModel::load(crate::fixture::trace_bytes()?)?.steps;
        let mut viewer = Viewer::default();
        assert_eq!(viewer.compare, CompareMode::Slider);
        viewer.update(ViewerMessage::CompareMode(CompareMode::Overlay), &steps);
        viewer.update(ViewerMessage::Divider(1.5), &steps);
        viewer.update(ViewerMessage::Next, &steps);
        assert_eq!(viewer.compare, CompareMode::Overlay);
        assert_eq!(viewer.divider, 1.0);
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
}
