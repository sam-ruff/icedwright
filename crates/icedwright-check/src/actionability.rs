//! Whether a node can take an action now, decided from two consecutive trees and the cursor
//! kind each layer was handed for the probing move.
//!
//! [`check`] is the first stage, which the remote client also runs. The harness then moves
//! the pointer and confirms with [`confirm_pointer`] before it presses.

use std::collections::BTreeMap;

use iced_core::mouse::Interaction;
use icedwright_semantics::{Kind, Layer, Node, NodeId, NodePath, SemanticTree, StateSource};
use icedwright_types::role::Capabilities;
use icedwright_types::{CursorSeen, Logical, Point, Rect, Role};

/// What an action is about to do, which decides the checks it runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ActionKind {
    /// `click`.
    Click,
    /// `dblclick`.
    DoubleClick,
    /// `triple_click`.
    TripleClick,
    /// `right_click`.
    RightClick,
    /// `hover`.
    Hover,
    /// `check`, `uncheck`, `set_checked`, `press_toggle`, `expand`, `collapse` and `select`.
    Toggle,
    /// `fill`, `clear` and `press_sequentially`.
    Fill,
    /// `set_value`.
    SetValue,
    /// `press` with a chord.
    Press,
    /// `focus`.
    Focus,
    /// `select_option`.
    SelectOption,
    /// The source of `drag_to`.
    DragSource,
    /// The target of `drag_to`.
    DragTarget,
    /// `scroll`.
    Scroll,
    /// `select_text` and `select_text_range`.
    SelectText,
}

/// The checks beyond "attached" that an action runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Checks {
    /// Not hidden, with a visible part.
    pub visible: bool,
    /// The same bounds in the previous tree.
    pub stable: bool,
    /// Not disabled and not inert.
    pub enabled: bool,
    /// Not read-only.
    pub editable: bool,
    /// Nothing covers the point the action uses.
    pub receives_events: bool,
}

impl Checks {
    /// Only "attached".
    pub const NONE: Self = Self {
        visible: false,
        stable: false,
        enabled: false,
        editable: false,
        receives_events: false,
    };
}

impl ActionKind {
    /// The name the trace stores.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            ActionKind::Click => "click",
            ActionKind::DoubleClick => "dblclick",
            ActionKind::TripleClick => "triple_click",
            ActionKind::RightClick => "right_click",
            ActionKind::Hover => "hover",
            ActionKind::Toggle => "toggle",
            ActionKind::Fill => "fill",
            ActionKind::SetValue => "set_value",
            ActionKind::Press => "press",
            ActionKind::Focus => "focus",
            ActionKind::SelectOption => "select_option",
            ActionKind::DragSource => "drag_source",
            ActionKind::DragTarget => "drag_target",
            ActionKind::Scroll => "scroll",
            ActionKind::SelectText => "select_text",
        }
    }

    /// The checks this action runs, from the table in actions.md.
    #[must_use]
    pub const fn checks(self) -> Checks {
        let all = Checks {
            visible: true,
            stable: true,
            enabled: true,
            editable: false,
            receives_events: true,
        };
        match self {
            ActionKind::Click
            | ActionKind::DoubleClick
            | ActionKind::TripleClick
            | ActionKind::RightClick
            | ActionKind::Toggle
            | ActionKind::SetValue
            | ActionKind::SelectOption
            | ActionKind::DragSource => all,
            ActionKind::Hover
            | ActionKind::DragTarget
            | ActionKind::Scroll
            | ActionKind::SelectText => Checks {
                enabled: false,
                ..all
            },
            ActionKind::Fill => Checks {
                visible: true,
                stable: false,
                enabled: true,
                editable: true,
                receives_events: false,
            },
            ActionKind::Press | ActionKind::Focus => Checks::NONE,
        }
    }
}

/// The cursor kind each layer was handed for the last mouse event of this frame, read by the
/// probe root afresh on every frame.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LayerCursors(BTreeMap<Layer, CursorSeen>);

impl LayerCursors {
    /// No readings.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// These readings with `layer`'s set to `seen`.
    #[must_use]
    pub fn with(mut self, layer: Layer, seen: CursorSeen) -> Self {
        self.0.insert(layer, seen);
        self
    }

    /// Sets `layer`'s reading.
    pub fn insert(&mut self, layer: Layer, seen: CursorSeen) {
        self.0.insert(layer, seen);
    }

    /// The reading for `layer`, or `None` when it saw no mouse event this frame.
    #[must_use]
    pub fn get(&self, layer: Layer) -> Option<CursorSeen> {
        self.0.get(&layer).copied()
    }

    /// The layer a probe reports as a depth: 0 for the base, then the overlay depth.
    #[must_use]
    pub const fn layer_at_depth(depth: u16) -> Layer {
        if depth == 0 {
            return Layer::Base;
        }
        Layer::Overlay(depth)
    }
}

impl FromIterator<(Layer, CursorSeen)> for LayerCursors {
    fn from_iter<I: IntoIterator<Item = (Layer, CursorSeen)>>(readings: I) -> Self {
        Self(readings.into_iter().collect())
    }
}

/// The two trees one frame apart, and this frame's layer readings.
#[derive(Debug, Clone, Copy)]
pub struct Frames<'a> {
    /// The tree the action will act on.
    pub current: &'a SemanticTree,
    /// The tree one frame earlier, for the stability check.
    pub previous: &'a SemanticTree,
    /// This frame's layer readings.
    pub cursors: &'a LayerCursors,
}

/// What is asked of [`check`].
#[derive(Debug, Clone, Copy, PartialEq)]
#[must_use]
pub struct ActionRequest {
    kind: ActionKind,
    position: Option<Logical<Point>>,
    force: bool,
}

impl ActionRequest {
    /// An action with the default point and every check its kind runs.
    pub const fn new(kind: ActionKind) -> Self {
        Self {
            kind,
            position: None,
            force: false,
        }
    }

    /// A point relative to the node's top-left corner instead of the centre of its visible
    /// part.
    pub const fn at(mut self, position: Logical<Point>) -> Self {
        self.position = Some(position);
        self
    }

    /// Skips every check except "attached".
    pub const fn force(mut self) -> Self {
        self.force = true;
        self
    }

    /// The action.
    #[must_use]
    pub const fn kind(&self) -> ActionKind {
        self.kind
    }

    /// The fixed position, if one was given.
    #[must_use]
    pub const fn position(&self) -> Option<Logical<Point>> {
        self.position
    }
}

/// Whether the enabled check was decided from the tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Enabled {
    /// The tree said so, or the action does not need it.
    Known,
    /// No source reports `disabled`; the harness's pointer probe decides.
    Probe,
}

/// The first stage passed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ready {
    /// The window point to act at.
    pub point: Logical<Point>,
    /// Whether [`confirm_pointer`] still has to decide the enabled check.
    pub enabled: Enabled,
}

/// What decided a "not enabled" or "not editable" verdict.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecidedBy {
    /// A state with this source.
    State(StateSource),
    /// The mouse interaction the window reported at the point.
    PointerProbe,
}

impl std::fmt::Display for DecidedBy {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            DecidedBy::State(StateSource::Annotation) => "an annotation",
            DecidedBy::State(StateSource::Component) => "a component annotation",
            DecidedBy::State(StateSource::Inferred) => "inference",
            DecidedBy::State(StateSource::Derived) => "the modal",
            DecidedBy::PointerProbe => "the pointer probe",
        })
    }
}

/// Why a node cannot take an action yet. Every variant except a refusal is retried until
/// the action's timeout.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
#[non_exhaustive]
pub enum NotActionable {
    /// The node is not in the tree.
    #[error("{node} is not attached")]
    Detached {
        /// The node.
        node: NodePath,
    },
    /// The node is hidden.
    #[error("{node} is hidden")]
    Hidden {
        /// The node.
        node: NodePath,
    },
    /// The node has no visible part after scrolling.
    #[error("{node} has no visible part: its bounds {bounds:?} are clipped out of view")]
    NoVisiblePart {
        /// The node.
        node: NodePath,
        /// Its bounds.
        bounds: Rect,
    },
    /// The node moved between the last two frames.
    #[error("{node} is not stable: its bounds were {previous:?} and are now {current:?}")]
    NotStable {
        /// The node.
        node: NodePath,
        /// Its bounds in the previous frame, or `None` if it was not there.
        previous: Option<Rect>,
        /// Its bounds now.
        current: Rect,
    },
    /// The node is disabled.
    #[error("{node} is not enabled, according to {decided_by}")]
    Disabled {
        /// The node.
        node: NodePath,
        /// What said so.
        decided_by: DecidedBy,
    },
    /// The node is outside the topmost modal.
    #[error("{node} is not enabled: it is inert behind a modal")]
    Inert {
        /// The node.
        node: NodePath,
    },
    /// The node does not take typing.
    #[error("{node} is not editable, according to {decided_by}")]
    NotEditable {
        /// The node.
        node: NodePath,
        /// What said so.
        decided_by: DecidedBy,
    },
    /// A fixed position lands outside the node's visible part.
    #[error("the point {point:?} is outside the visible part {visible:?} of {node}")]
    PointOutside {
        /// The node.
        node: NodePath,
        /// The window point the position gives.
        point: Logical<Point>,
        /// The visible part.
        visible: Rect,
    },
    /// Another node takes the pointer at the point. Exact.
    #[error("{node} is covered by {by} in layer {layer:?} at {at:?}")]
    Covered {
        /// The node.
        node: NodePath,
        /// The covering node.
        by: NodePath,
        /// The covering node's layer.
        layer: Layer,
        /// The point tested.
        at: Logical<Point>,
    },
    /// An inferred node lies under a later sibling that contains the point.
    #[error(
        "{node} may be covered by {subtree} at {at:?}. Annotate the covering layer with \
         semantic(..).role(role::Scrim), or annotate the target so its cursor reading makes \
         the check exact, or pass force()"
    )]
    PossiblyCovered {
        /// The node.
        node: NodePath,
        /// The later sibling subtree.
        subtree: NodePath,
        /// The point tested.
        at: Logical<Point>,
    },
    /// The pointer reports `Idle` over a target that expects a live cursor.
    #[error(
        "The pointer at {x},{y} reports Idle, but the target is a {role}, which reports \
         {expected} when it can be pressed. A layer the semantic tree cannot see is probably \
         on top of it: iced's `opaque` captures presses and reports nothing to operations \
         (iced_widget/src/helpers.rs:648). Annotate the layer with \
         semantic(..).role(role::Scrim), or pass Click::new().force() if the click is meant \
         to land on the layer.",
        x = at.0.x.round(),
        y = at.0.y.round()
    )]
    UnannotatedScrim {
        /// The node.
        node: NodePath,
        /// Its role.
        role: Role,
        /// The interaction it reports when live.
        expected: &'static str,
        /// The point tested.
        at: Logical<Point>,
    },
}

/// Whether a node covers another at a point.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Cover {
    /// Nothing covers it.
    Clear,
    /// Exact: an overlay, or an annotated scrim or layer.
    Covered(NodePath),
    /// An inferred target under an overlapping later sibling.
    PossiblyCovered {
        /// The sibling subtree.
        subtree: NodePath,
    },
}

/// Runs every check `request` needs that can be read from two consecutive trees, and picks
/// the point to act at.
pub fn check(
    frames: Frames<'_>,
    node: &NodePath,
    request: &ActionRequest,
) -> Result<Ready, NotActionable> {
    let tree = frames.current;
    let Some(target) = tree.node_at(node) else {
        return Err(NotActionable::Detached { node: node.clone() });
    };
    let checks = if request.force {
        Checks::NONE
    } else {
        request.kind.checks()
    };
    let visible = visible_part(target);

    if checks.visible && target.states.hidden {
        return Err(NotActionable::Hidden { node: node.clone() });
    }
    if checks.visible && visible.is_none() {
        return Err(NotActionable::NoVisiblePart {
            node: node.clone(),
            bounds: target.bounds,
        });
    }
    if checks.stable {
        let previous = frames.previous.node_at(node).map(|n| n.bounds);
        if previous != Some(target.bounds) {
            return Err(NotActionable::NotStable {
                node: node.clone(),
                previous,
                current: target.bounds,
            });
        }
    }

    let mut enabled = Enabled::Known;
    if checks.enabled {
        enabled = enabled_check(target)?;
    }
    if checks.editable {
        editable_check(target)?;
    }

    let point = choose_point(target, visible, request.position, checks.visible)?;
    if checks.receives_events {
        receives_events(tree, target, point, frames.cursors)?;
    }
    Ok(Ready { point, enabled })
}

fn enabled_check(target: &Node) -> Result<Enabled, NotActionable> {
    let node = || target.path.clone();
    if target.states.inert {
        return Err(NotActionable::Inert { node: node() });
    }
    match target.states.disabled {
        Some(true) => Err(NotActionable::Disabled {
            node: node(),
            decided_by: state_source(target, icedwright_types::StateName::Disabled),
        }),
        Some(false) => Ok(Enabled::Known),
        None => Ok(Enabled::Probe),
    }
}

fn editable_check(target: &Node) -> Result<(), NotActionable> {
    if target.states.readonly != Some(true) {
        return Ok(());
    }
    Err(NotActionable::NotEditable {
        node: target.path.clone(),
        decided_by: state_source(target, icedwright_types::StateName::Readonly),
    })
}

fn state_source(target: &Node, state: icedwright_types::StateName) -> DecidedBy {
    DecidedBy::State(target.states.source(state).unwrap_or(StateSource::Derived))
}

fn choose_point(
    target: &Node,
    visible: Option<Rect>,
    position: Option<Logical<Point>>,
    must_be_visible: bool,
) -> Result<Logical<Point>, NotActionable> {
    let Some(Logical(offset)) = position else {
        return Ok(Logical(visible.unwrap_or(target.bounds).center()));
    };
    let point = Point::new(target.bounds.x + offset.x, target.bounds.y + offset.y);
    let Some(visible) = visible.filter(|_| must_be_visible) else {
        return Ok(Logical(point));
    };
    if visible.contains(point) {
        return Ok(Logical(point));
    }
    Err(NotActionable::PointOutside {
        node: target.path.clone(),
        point: Logical(point),
        visible,
    })
}

fn receives_events(
    tree: &SemanticTree,
    target: &Node,
    point: Logical<Point>,
    cursors: &LayerCursors,
) -> Result<(), NotActionable> {
    match obscured_by(tree, &target.path, point, cursors) {
        Cover::Clear => Ok(()),
        Cover::Covered(by) => {
            let layer = tree.node_at(&by).map_or(target.layer, |n| n.layer);
            Err(NotActionable::Covered {
                node: target.path.clone(),
                by,
                layer,
                at: point,
            })
        }
        Cover::PossiblyCovered { subtree } => Err(NotActionable::PossiblyCovered {
            node: target.path.clone(),
            subtree,
            at: point,
        }),
    }
}

/// The node's visible part, or `None` when it has no area on screen.
#[must_use]
pub fn visible_part(node: &Node) -> Option<Rect> {
    node.visible_bounds.filter(|rect| rect.area() > 0.0)
}

fn is_annotated(node: &Node) -> bool {
    matches!(node.kind, Kind::Annotated(_) | Kind::Component(_))
}

/// Whether `id` lies below `ancestor` in the arena.
fn is_below(tree: &SemanticTree, id: NodeId, ancestor: NodeId) -> bool {
    tree.ancestors(id).any(|a| a == ancestor)
}

/// Whether a node draws something that can take the pointer at `at`.
fn draws_at(node: &Node, at: Point) -> bool {
    !node.ignored
        && !node.states.hidden
        && node.role != Role::Window
        && visible_part(node).is_some_and(|rect| rect.contains(at))
}

/// Which node, if any, covers `node` at `at`. Exact for overlays (from the layer readings),
/// annotated nodes (from their own reading) and `Role::Scrim` nodes; a possible cover for an
/// inferred target under a later sibling in paint order.
#[must_use]
pub fn obscured_by(
    tree: &SemanticTree,
    node: &NodePath,
    at: Logical<Point>,
    cursors: &LayerCursors,
) -> Cover {
    let Some(target) = tree.node_at(node) else {
        return Cover::Clear;
    };
    let at = at.0;
    let reading = cursors.get(target.layer);

    if reading == Some(CursorSeen::Unavailable) {
        return Cover::Covered(topmost_above(tree, target, at));
    }
    if let Some(scrim) = scrim_over(tree, target, at) {
        return Cover::Covered(scrim.path.clone());
    }
    if is_annotated(target) {
        match target.cursor_seen {
            Some(CursorSeen::Available) => return Cover::Clear,
            Some(CursorSeen::Levitating | CursorSeen::Unavailable) => {
                let by = later_sibling_over(tree, target, at, reading.is_some())
                    .or_else(|| {
                        target
                            .parent
                            .and_then(|p| tree.get(p))
                            .map(|p| p.path.clone())
                    })
                    .unwrap_or_else(|| target.path.clone());
                return Cover::Covered(by);
            }
            None => {}
        }
    }
    match later_sibling_over(tree, target, at, reading.is_some()) {
        Some(subtree) => Cover::PossiblyCovered { subtree },
        None => Cover::Clear,
    }
}

/// The topmost node in a layer above the target's that contains the point, else the
/// topmost node of any higher layer, else the window.
fn topmost_above(tree: &SemanticTree, target: &Node, at: Point) -> NodePath {
    let above = || {
        tree.iter()
            .filter(|n| n.window == target.window && n.layer > target.layer)
    };
    above()
        .filter(|n| draws_at(n, at))
        .max_by_key(|n| (n.layer, n.order))
        .or_else(|| above().max_by_key(|n| (n.layer, n.order)))
        .or_else(|| tree.window(target.window).and_then(|id| tree.get(id)))
        .map_or_else(|| target.path.clone(), |n| n.path.clone())
}

fn scrim_over<'t>(tree: &'t SemanticTree, target: &Node, at: Point) -> Option<&'t Node> {
    tree.iter()
        .filter(|n| n.role == Role::Scrim && n.window == target.window)
        .filter(|n| (n.layer, n.order) > (target.layer, target.order))
        .filter(|n| !is_below(tree, n.id, target.id))
        .filter(|n| draws_at(n, at))
        .max_by_key(|n| (n.layer, n.order))
}

/// The first later sibling, of the target or of any ancestor, whose subtree draws at the
/// point. With a reading for the target's layer, other layers are left to the reading.
fn later_sibling_over(
    tree: &SemanticTree,
    target: &Node,
    at: Point,
    layer_read: bool,
) -> Option<NodePath> {
    let mut child = target.id;
    for parent in tree.ancestors(target.id) {
        let siblings = tree
            .get(parent)
            .map(|p| p.children.as_slice())
            .unwrap_or_default();
        let later = siblings.iter().skip_while(|id| **id != child).skip(1);
        for sibling in later {
            let Some(node) = tree.get(*sibling) else {
                continue;
            };
            if layer_read && node.layer != target.layer {
                continue;
            }
            if subtree_draws_at(tree, node, at) {
                return Some(node.path.clone());
            }
        }
        child = parent;
    }
    None
}

fn subtree_draws_at(tree: &SemanticTree, node: &Node, at: Point) -> bool {
    draws_at(node, at)
        || tree
            .descendants(node.id)
            .filter_map(|id| tree.get(id))
            .any(|n| draws_at(n, at))
}

/// The interaction a live target of this role reports, or `None` when it has no fixed one.
#[must_use]
pub fn expected_interaction(role: Role) -> Option<Interaction> {
    if role.capabilities().contains(Capabilities::EDITABLE) {
        return Some(Interaction::Text);
    }
    match role {
        Role::Button
        | Role::ToggleButton
        | Role::CheckBox
        | Role::RadioButton
        | Role::Switch
        | Role::Link
        | Role::Tab
        | Role::MenuItem
        | Role::ListOption => Some(Interaction::Pointer),
        _ => None,
    }
}

/// The second stage: what the window's `mouse_interaction` reported at the point after the
/// probing move. An `Idle` over a target that expects `Pointer` is an unannotated scrim; `None`
/// over it, or `NotAllowed`, means it is disabled; `Idle` over a text box means it takes no
/// input.
pub fn confirm_pointer(
    tree: &SemanticTree,
    node: &NodePath,
    at: Logical<Point>,
    interaction: Interaction,
) -> Result<(), NotActionable> {
    let Some(target) = tree.node_at(node) else {
        return Err(NotActionable::Detached { node: node.clone() });
    };
    let Some(expected) = expected_interaction(target.role) else {
        return Ok(());
    };
    if interaction == expected {
        return Ok(());
    }
    let path = || target.path.clone();
    match (expected, interaction) {
        (_, Interaction::NotAllowed) | (Interaction::Pointer, Interaction::None) => {
            Err(NotActionable::Disabled {
                node: path(),
                decided_by: DecidedBy::PointerProbe,
            })
        }
        (Interaction::Text, Interaction::Idle) => Err(NotActionable::NotEditable {
            node: path(),
            decided_by: DecidedBy::PointerProbe,
        }),
        (Interaction::Pointer, Interaction::Idle) => Err(NotActionable::UnannotatedScrim {
            node: path(),
            role: target.role,
            expected: "Pointer",
            at,
        }),
        _ => Ok(()),
    }
}
