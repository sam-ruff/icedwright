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
}

impl Default for Viewer {
    fn default() -> Self {
        Self {
            selected: 0,
            preview: None,
            snapshot: SnapshotTab::Action,
            tab: DetailTab::Call,
            picking: false,
            locator: String::new(),
            hovered: None,
            picked: None,
            divider: 0.5,
            filter: String::new(),
            narrow: NarrowPane::Snapshot,
            panes: split_pane::State::new(0.3).min(Extent::Pixels(280.0), Extent::Pixels(360.0)),
            details: split_pane::State::new(0.7).min(Extent::Pixels(200.0), Extent::Pixels(120.0)),
            details_open: true,
            zoom: None,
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
    /// The point the action used, on the action snapshot.
    pub point: Option<Point>,
    /// What it says the frame is.
    pub caption: String,
}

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
        let caption = match (after.is_none() && before.is_none(), previewing.is_empty()) {
            (true, true) => format!("No frame was kept for step {number}"),
            (true, false) => format!("{previewing}no frame was kept for step {number}"),
            (false, true) => format!("Step {number}, {what}"),
            (false, false) => format!("{previewing}step {number}, {what}"),
        };
        Shown {
            before,
            after,
            tree,
            point,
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
        match message {
            ViewerMessage::Select(index) => self.select(index, count),
            ViewerMessage::Previous => self.select(self.selected.saturating_sub(1), count),
            ViewerMessage::Next => self.select(self.selected.saturating_add(1), count),
            ViewerMessage::First => self.select(0, count),
            ViewerMessage::Last => self.select(count.saturating_sub(1), count),
            ViewerMessage::NextFailure => {
                let after = (self.selected + 1..count).chain(0..=self.selected.min(count));
                if let Some(index) = after
                    .into_iter()
                    .find(|i| steps.get(*i).is_some_and(StepModel::failed))
                {
                    self.select(index, count);
                }
            }
            ViewerMessage::Preview(index) => self.preview = index.filter(|i| *i < count),
            ViewerMessage::Snapshot(tab) => self.snapshot = tab,
            ViewerMessage::Tab(tab) => self.tab = tab,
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
                    .and_then(StepModel::locator)
                    .map(sel_code)
            })
    }
}

/// A canonical locator as a `sel!` call the recorder would write.
#[must_use]
pub fn sel_code(locator: &str) -> String {
    format!("ui.locate(&sel!({locator:?}))")
}
