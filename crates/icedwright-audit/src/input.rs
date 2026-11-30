//! What an audit reads: the tree, and whatever the harness recorded for the rules that drive
//! the app.

use iced_core::mouse::Interaction;
use icedwright_check::LayerCursors;
use icedwright_semantics::{NodeId, NodePath, SemanticTree, WindowId};
use icedwright_types::{Frame, Logical, Point, Rect};

use crate::rule::Needs;

/// The focus as `focus_next` moved it once round the chain.
///
/// iced's `focus_next` moves from the last focusable to none and from none to the first, so
/// `count + 1` steps ([`walk_length`](crate::walk_length)) bring the focus back to where it
/// started. `steps` holds the focused widget's bounds after each step, `None` where nothing
/// was focused.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct FocusWalk {
    /// The window walked, whose controls the keyboard rules check; `None` checks every window.
    pub window: Option<WindowId>,
    /// The focused widget's bounds before the walk.
    pub start: Option<Logical<Rect>>,
    /// The focused widget's bounds after each step.
    pub steps: Vec<Option<Logical<Rect>>>,
}

impl FocusWalk {
    /// The chain: each focused position once, in the order the walk reached it.
    #[must_use]
    pub fn chain(&self) -> Vec<Logical<Rect>> {
        let mut chain: Vec<Logical<Rect>> = Vec::new();
        for bounds in self.steps.iter().flatten() {
            if !chain.contains(bounds) {
                chain.push(*bounds);
            }
        }
        chain
    }

    /// Whether the walk left the focus where it found it.
    #[must_use]
    pub fn restored(&self) -> bool {
        self.steps.last().copied().unwrap_or(self.start) == self.start
    }
}

/// The focused widget's bounds before and after one Tab press.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct TabPress {
    /// Before the press.
    pub before: Option<Logical<Rect>>,
    /// After the press, once settled.
    pub after: Option<Logical<Rect>>,
}

/// Renders before and after focusing one node.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FocusFrames<'a> {
    /// The node that was focused, as it is in the audited tree.
    pub node: &'a NodePath,
    /// The window before focusing it.
    pub before: &'a Frame,
    /// The window after focusing it.
    pub after: &'a Frame,
}

/// The mouse interaction a window reported with the cursor over one node.
#[derive(Debug, Clone, PartialEq)]
pub struct PointerReading {
    /// The node hovered, by its id in the audited tree, since an unnamed container has no
    /// path of its own.
    pub node: NodeId,
    /// What `mouse_interaction` returned.
    pub interaction: Interaction,
}

/// A node to hover for the pointer probe, and where.
#[derive(Debug, Clone, PartialEq)]
pub struct HoverTarget {
    /// The node's id in the tree the targets came from.
    pub node: NodeId,
    /// Its path, which an unnamed container shares with its nearest named ancestor.
    pub path: NodePath,
    /// The centre of its visible part.
    pub at: Logical<Point>,
}

/// Everything one audit reads. Only the tree is required; a rule whose input is missing is
/// skipped and listed in the report.
#[derive(Debug, Clone)]
pub struct AuditInput<'a> {
    tree: &'a SemanticTree,
    frames: Vec<(WindowId, &'a Frame)>,
    cursors: Option<&'a LayerCursors>,
    walk: Option<&'a FocusWalk>,
    tab: Option<TabPress>,
    focus_frames: Option<&'a [FocusFrames<'a>]>,
    pointer: Option<&'a [PointerReading]>,
}

impl<'a> AuditInput<'a> {
    /// An input with the tree alone.
    #[must_use]
    pub fn new(tree: &'a SemanticTree) -> Self {
        Self {
            tree,
            frames: Vec::new(),
            cursors: None,
            walk: None,
            tab: None,
            focus_frames: None,
            pointer: None,
        }
    }

    /// Adds a window's rendered frame.
    #[must_use]
    pub fn frame(mut self, window: WindowId, frame: &'a Frame) -> Self {
        self.frames.retain(|(id, _)| *id != window);
        self.frames.push((window, frame));
        self
    }

    /// Adds the cursor kind each overlay layer was handed, for the covered check.
    #[must_use]
    pub fn cursors(mut self, cursors: &'a LayerCursors) -> Self {
        self.cursors = Some(cursors);
        self
    }

    /// Adds the focus walk.
    #[must_use]
    pub fn focus_walk(mut self, walk: &'a FocusWalk) -> Self {
        self.walk = Some(walk);
        self
    }

    /// Adds the Tab press.
    #[must_use]
    pub fn tab_press(mut self, press: TabPress) -> Self {
        self.tab = Some(press);
        self
    }

    /// Adds frames before and after focusing each chain entry.
    #[must_use]
    pub fn focus_frames(mut self, frames: &'a [FocusFrames<'a>]) -> Self {
        self.focus_frames = Some(frames);
        self
    }

    /// Adds the pointer probe's readings.
    #[must_use]
    pub fn pointer_readings(mut self, readings: &'a [PointerReading]) -> Self {
        self.pointer = Some(readings);
        self
    }

    /// The tree.
    #[must_use]
    pub fn tree(&self) -> &'a SemanticTree {
        self.tree
    }

    /// A window's frame.
    #[must_use]
    pub fn window_frame(&self, window: WindowId) -> Option<&'a Frame> {
        self.frames
            .iter()
            .find(|(id, _)| *id == window)
            .map(|(_, frame)| *frame)
    }

    /// The layer cursor readings, if given.
    #[must_use]
    pub fn layer_cursors(&self) -> Option<&'a LayerCursors> {
        self.cursors
    }

    /// The focus walk, if given.
    #[must_use]
    pub fn walk(&self) -> Option<&'a FocusWalk> {
        self.walk
    }

    /// The Tab press, if given.
    #[must_use]
    pub fn tab(&self) -> Option<TabPress> {
        self.tab
    }

    /// The focus frames, if given.
    #[must_use]
    pub fn frames_around_focus(&self) -> Option<&'a [FocusFrames<'a>]> {
        self.focus_frames
    }

    /// The pointer readings, if given.
    #[must_use]
    pub fn readings(&self) -> Option<&'a [PointerReading]> {
        self.pointer
    }

    /// Whether the input holds what a rule needs.
    #[must_use]
    pub fn has(&self, needs: Needs) -> bool {
        match needs {
            Needs::Tree => true,
            Needs::Frame => !self.frames.is_empty(),
            Needs::FocusWalk => self.walk.is_some(),
            Needs::TabPress => self.walk.is_some() && self.tab.is_some(),
            Needs::FocusFrames => self.focus_frames.is_some(),
            Needs::PointerReadings => self.pointer.is_some(),
            Needs::LayerReadings => self.cursors.is_some(),
        }
    }
}
