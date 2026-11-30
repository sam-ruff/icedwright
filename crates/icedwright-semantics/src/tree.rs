//! The semantic tree: an arena of nodes with roles, names, states, relations and geometry.

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::fmt;

use icedwright_protocol::{WidgetId, WindowId};
use icedwright_types::{Checked, CursorSeen, Point, Rect, Role, StateName, StateValue, Vector};
use serde::{Deserialize, Serialize};

use crate::path::NodePath;

/// A node's index in one tree. Never compare ids from different snapshots; use [`NodePath`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct NodeId(pub(crate) u32);

impl NodeId {
    /// The index into [`SemanticTree::iter`]'s order.
    #[must_use]
    pub const fn index(self) -> usize {
        self.0 as usize
    }
}

impl fmt::Display for NodeId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "e{}", self.0)
    }
}

/// The name other parts of icedwright use for a node.
pub type SemanticNode = Node;

/// A value a node reports.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Value {
    /// A text value.
    Text(String),
    /// A number within an optional range.
    Number {
        /// The current value.
        now: f64,
        /// The lowest value.
        min: Option<f64>,
        /// The highest value.
        max: Option<f64>,
        /// The step between values.
        step: Option<f64>,
    },
}

/// Which source set a state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StateSource {
    /// An application annotation.
    Annotation,
    /// A component library's annotation.
    Component,
    /// Inference from built-in widget operations.
    Inferred,
    /// Derived from the rest of the tree.
    Derived,
}

/// A node's states. `None` means no source could say; derived states are always known.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct States {
    /// Takes no input.
    pub disabled: Option<bool>,
    /// Shows a value that cannot be changed.
    pub readonly: Option<bool>,
    /// Checked, unchecked or mixed.
    pub checked: Option<Checked>,
    /// A toggle button is pressed.
    pub pressed: Option<bool>,
    /// Content or a popup is shown.
    pub expanded: Option<bool>,
    /// Selected in its container.
    pub selected: Option<bool>,
    /// Has keyboard focus.
    pub focused: Option<bool>,
    /// The current item in a set.
    pub current: Option<bool>,
    /// Loading or updating.
    pub busy: Option<bool>,
    /// Must be filled in.
    pub required: Option<bool>,
    /// Its value is rejected.
    pub invalid: Option<bool>,
    /// Takes more than one line.
    pub multiline: Option<bool>,
    /// Allows more than one selected item.
    pub multiselectable: Option<bool>,
    /// Everything outside it is inert while it is shown.
    pub modal: bool,
    /// Can take keyboard focus.
    pub focusable: bool,
    /// Explicitly hidden, zero-sized, or under a hidden ancestor.
    pub hidden: bool,
    /// Has size but is clipped out by a scrollable or the window.
    pub offscreen: bool,
    /// Outside the topmost modal.
    pub inert: bool,
    sources: BTreeMap<StateName, StateSource>,
}

impl States {
    /// The value of a state, or `None` when no source reports it.
    #[must_use]
    pub fn get(&self, state: StateName) -> Option<StateValue> {
        let flag = |on: bool| Some(StateValue::Bool(on));
        match state {
            StateName::Disabled => self.disabled.map(StateValue::Bool),
            StateName::Readonly => self.readonly.map(StateValue::Bool),
            StateName::Checked => self.checked.map(StateValue::from),
            StateName::Pressed => self.pressed.map(StateValue::Bool),
            StateName::Expanded => self.expanded.map(StateValue::Bool),
            StateName::Selected => self.selected.map(StateValue::Bool),
            StateName::Focused => self.focused.map(StateValue::Bool),
            StateName::Current => self.current.map(StateValue::Bool),
            StateName::Busy => self.busy.map(StateValue::Bool),
            StateName::Required => self.required.map(StateValue::Bool),
            StateName::Invalid => self.invalid.map(StateValue::Bool),
            StateName::Multiline => self.multiline.map(StateValue::Bool),
            StateName::Multiselectable => self.multiselectable.map(StateValue::Bool),
            StateName::Modal => flag(self.modal),
            StateName::Focusable => flag(self.focusable),
            StateName::Hidden => flag(self.hidden),
            StateName::Offscreen => flag(self.offscreen),
            StateName::Inert => flag(self.inert),
            _ => None,
        }
    }

    /// Sets a state and records its source. A mixed value on a state other than
    /// [`StateName::Checked`] sets it to true.
    pub fn set(&mut self, state: StateName, value: StateValue, source: StateSource) {
        let on = value.as_bool().unwrap_or(true);
        match state {
            StateName::Disabled => self.disabled = Some(on),
            StateName::Readonly => self.readonly = Some(on),
            StateName::Checked => self.checked = Some(value.as_checked()),
            StateName::Pressed => self.pressed = Some(on),
            StateName::Expanded => self.expanded = Some(on),
            StateName::Selected => self.selected = Some(on),
            StateName::Focused => self.focused = Some(on),
            StateName::Current => self.current = Some(on),
            StateName::Busy => self.busy = Some(on),
            StateName::Required => self.required = Some(on),
            StateName::Invalid => self.invalid = Some(on),
            StateName::Multiline => self.multiline = Some(on),
            StateName::Multiselectable => self.multiselectable = Some(on),
            StateName::Modal => self.modal = on,
            StateName::Focusable => self.focusable = on,
            StateName::Hidden => self.hidden = on,
            StateName::Offscreen => self.offscreen = on,
            StateName::Inert => self.inert = on,
            _ => return,
        }
        self.sources.insert(state, source);
    }

    /// Provenance of a known state, or `None` when the state itself is `None`. A derived flag
    /// no source set reports [`StateSource::Derived`].
    #[must_use]
    pub fn source(&self, state: StateName) -> Option<StateSource> {
        self.get(state)?;
        Some(
            self.sources
                .get(&state)
                .copied()
                .unwrap_or(StateSource::Derived),
        )
    }

    /// Every state with a value, in [`StateName::ALL`] order.
    pub fn known(&self) -> impl Iterator<Item = (StateName, StateValue)> + '_ {
        StateName::ALL
            .iter()
            .filter_map(|state| self.get(*state).map(|value| (*state, value)))
    }
}

/// Resolved relations to other nodes in the same tree.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Relations {
    /// Nodes whose text names this one.
    pub labelled_by: Vec<NodeId>,
    /// Nodes whose text describes this one.
    pub described_by: Vec<NodeId>,
    /// Nodes this one controls.
    pub controls: Vec<NodeId>,
    /// Logical children that live elsewhere, such as an overlay panel.
    pub owns: Vec<NodeId>,
    /// The inverse of `owns`.
    pub owner: Option<NodeId>,
}

impl Relations {
    /// Whether there are no relations at all.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.labelled_by.is_empty()
            && self.described_by.is_empty()
            && self.controls.is_empty()
            && self.owns.is_empty()
            && self.owner.is_none()
    }
}

/// Level, position in its set and set size, from annotations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct SetInfo {
    /// The heading or tree level, from 1.
    pub level: Option<u16>,
    /// Position in the set, from 1.
    pub position: Option<u32>,
    /// The set's size.
    pub size: Option<u32>,
}

/// Which sources contributed a node's non-state fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct SourceSet {
    /// An application annotation.
    pub annotation: bool,
    /// A component annotation.
    pub component: bool,
    /// Inference from built-in operations.
    pub inferred: bool,
    /// The value is the visible text of an unannotated text input, which may be its
    /// placeholder.
    pub visible_text: bool,
}

/// The operation callback an inferred node came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum OperationKind {
    /// `container`, or a `traverse` with nothing reported first.
    Container,
    /// `scrollable`.
    Scrollable,
    /// `focusable`.
    Focusable,
    /// `text_input`.
    TextInput,
    /// `text`.
    Text,
    /// `custom` with something other than an annotation.
    Custom,
    /// The window itself.
    Window,
}

impl OperationKind {
    /// The name `of_type` matches.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            OperationKind::Container => "container",
            OperationKind::Scrollable => "scrollable",
            OperationKind::Focusable => "focusable",
            OperationKind::TextInput => "text_input",
            OperationKind::Text => "text",
            OperationKind::Custom => "custom",
            OperationKind::Window => "window",
        }
    }
}

/// What reported a node, for `of_type` and the inspector.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// Inference from an operation callback.
    Inferred(OperationKind),
    /// An application annotation, `"app"` unless it names a kind.
    Annotated(Cow<'static, str>),
    /// A component annotation, such as `"iced_cube::tree"`.
    Component(Cow<'static, str>),
}

impl fmt::Display for Kind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Kind::Inferred(kind) => f.write_str(kind.name()),
            Kind::Annotated(name) | Kind::Component(name) => f.write_str(name),
        }
    }
}

/// Where a node's accessible name came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NameSource {
    /// It has no name.
    #[default]
    None,
    /// An explicit `.name(..)`.
    Annotation,
    /// The nodes in `labelled_by`.
    LabelledBy,
    /// A node that declared `.label_for(..)` with this node's key.
    LabelFor,
    /// The text of its descendants.
    Content,
    /// Its tooltip.
    Tooltip,
    /// Its annotated placeholder.
    Placeholder,
    /// A text node's own content.
    Text,
}

/// The overlay layer a node is in.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum Layer {
    /// The window's base content.
    #[default]
    Base,
    /// An overlay, by nesting depth from 1.
    Overlay(u16),
}

/// A node's own scroll state.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Scroll {
    /// The content's bounds.
    pub content_bounds: Rect,
    /// The scroll translation.
    pub translation: Vector,
}

/// A scrollable enclosing a node.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ScrollAncestor {
    /// Its position among scrollable callbacks across the interface.
    pub ordinal: u32,
    /// Its bounds in window coordinates.
    pub bounds: Rect,
    /// Its content's bounds.
    pub content_bounds: Rect,
    /// Its scroll translation.
    pub translation: Vector,
}

/// Caret positions in a text node, from annotations.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct TextGeometry {
    /// Byte offset to caret top, sorted by offset.
    pub carets: Vec<(usize, Point)>,
}

impl TextGeometry {
    /// The caret top at a byte offset.
    #[must_use]
    pub fn caret(&self, byte: usize) -> Option<Point> {
        self.carets
            .binary_search_by_key(&byte, |(offset, _)| *offset)
            .ok()
            .and_then(|i| self.carets.get(i))
            .map(|(_, point)| *point)
    }
}

/// One node.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Node {
    /// Its index in this tree.
    pub id: NodeId,
    /// Its role.
    pub role: Role,
    /// Its accessible name, as reported.
    pub name: Option<String>,
    /// Where the name came from.
    pub name_source: NameSource,
    /// Its description.
    pub description: Option<String>,
    /// Its value.
    pub value: Option<Value>,
    /// Its placeholder.
    pub placeholder: Option<String>,
    /// Its tooltip.
    pub tooltip: Option<String>,
    /// Its states.
    pub states: States,
    /// Its relations.
    pub relations: Relations,
    /// Level and position in its set.
    pub set: SetInfo,
    /// Its test id.
    pub test_id: Option<String>,
    /// Its widget id.
    pub widget_id: Option<WidgetId>,
    /// What reported it.
    pub kind: Kind,
    /// Which sources contributed fields.
    pub sources: SourceSet,
    /// Component extras, such as a tab's `unsaved`.
    pub props: BTreeMap<String, String>,
    /// Text size in logical pixels, from annotations only.
    pub text_size: Option<f32>,
    /// Caret positions, from annotations only.
    pub text_geometry: Option<TextGeometry>,
    /// The cursor kind handed to it this frame, for annotated nodes.
    pub cursor_seen: Option<CursorSeen>,
    /// Window coordinates, scroll translation applied.
    pub bounds: Rect,
    /// The part not clipped by an enclosing scrollable or the window.
    pub visible_bounds: Option<Rect>,
    /// Its own scroll state, if it scrolls.
    pub scroll: Option<Scroll>,
    /// Enclosing scrollables, innermost last.
    pub scroll_ancestors: Vec<ScrollAncestor>,
    /// Its position among focusable callbacks across the interface.
    pub focusable_ordinal: Option<u32>,
    /// Its overlay layer.
    pub layer: Layer,
    /// Its window.
    pub window: WindowId,
    /// Operation order, which is paint order within a layer.
    pub order: u32,
    /// Its parent in the arena.
    pub parent: Option<NodeId>,
    /// Its children in the arena.
    pub children: Vec<NodeId>,
    /// Index path in the raw tree it came from.
    pub raw: Vec<u32>,
    /// An unnamed generic, transparent to queries and YAML.
    pub ignored: bool,
    /// Its stable path.
    pub path: NodePath,
}

impl Node {
    pub(crate) fn blank(role: Role, kind: Kind, window: WindowId) -> Self {
        Self {
            id: NodeId(0),
            role,
            name: None,
            name_source: NameSource::None,
            description: None,
            value: None,
            placeholder: None,
            tooltip: None,
            states: States::default(),
            relations: Relations::default(),
            set: SetInfo::default(),
            test_id: None,
            widget_id: None,
            kind,
            sources: SourceSet::default(),
            props: BTreeMap::new(),
            text_size: None,
            text_geometry: None,
            cursor_seen: None,
            bounds: Rect::ZERO,
            visible_bounds: None,
            scroll: None,
            scroll_ancestors: Vec::new(),
            focusable_ordinal: None,
            layer: Layer::Base,
            window,
            order: 0,
            parent: None,
            children: Vec::new(),
            raw: Vec::new(),
            ignored: false,
            path: NodePath::default(),
        }
    }
}

/// Something worth knowing about how a tree was built. Audits report these.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum TreeWarning {
    /// A relation named a key no node has; the relation was dropped.
    UnresolvedKey {
        /// The key.
        key: String,
        /// The node that named it.
        at: NodePath,
    },
    /// Two nodes declared the same key; the first keeps it.
    DuplicateKey {
        /// The key.
        key: String,
        /// The second node.
        at: NodePath,
    },
    /// An `owns` edge would make a cycle, or the target already had an owner; it was dropped.
    OwnsCycle {
        /// The node whose edge was dropped.
        at: NodePath,
    },
    /// An annotation's level was 0; ARIA levels start at 1.
    InvalidLevel {
        /// The node.
        at: NodePath,
    },
    /// A test id has characters outside `[a-z0-9._-]`.
    InvalidTestId {
        /// The node.
        at: NodePath,
        /// The id.
        id: String,
    },
    /// An annotation carried a role name this version does not know.
    UnknownRole {
        /// The node.
        at: NodePath,
    },
}

/// The semantic tree of every window.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct SemanticTree {
    pub(crate) nodes: Vec<Node>,
    pub(crate) roots: Vec<NodeId>,
    pub(crate) warnings: Vec<TreeWarning>,
    pub(crate) texts: Vec<String>,
}

impl SemanticTree {
    /// The node with this id, or `None` for an id from another tree that is out of range.
    #[must_use]
    pub fn get(&self, id: NodeId) -> Option<&Node> {
        self.nodes.get(id.index())
    }

    /// One `Window` node per window.
    #[must_use]
    pub fn roots(&self) -> &[NodeId] {
        &self.roots
    }

    /// Warnings from building the tree.
    #[must_use]
    pub fn warnings(&self) -> &[TreeWarning] {
        &self.warnings
    }

    /// Every node, in operation order.
    pub fn iter(&self) -> impl Iterator<Item = &Node> {
        self.nodes.iter()
    }

    /// The number of nodes, ignored ones included.
    #[must_use]
    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    /// Whether the tree has no nodes.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    /// Every node below `id` in depth-first order, following `owns` into owned subtrees.
    /// Each node appears once.
    pub fn descendants(&self, id: NodeId) -> impl Iterator<Item = NodeId> + '_ {
        let mut seen = vec![false; self.nodes.len()];
        let mut stack: Vec<NodeId> = self.next_level(id).rev().collect();
        std::iter::from_fn(move || self.next_unseen(id, &mut stack, &mut seen))
    }

    /// Like [`descendants`](Self::descendants), with `seen`, one flag per node, shared
    /// between calls: a node already marked is neither yielded nor walked into, since its own
    /// descendants were walked when it was marked. Walking from several starts this way
    /// visits each node once and allocates no flags of its own.
    pub fn descendants_unseen<'a>(
        &'a self,
        id: NodeId,
        seen: &'a mut [bool],
    ) -> impl Iterator<Item = NodeId> + 'a {
        let mut stack: Vec<NodeId> = self.next_level(id).rev().collect();
        std::iter::from_fn(move || self.next_unseen(id, &mut stack, seen))
    }

    /// The next node of a depth-first walk below `start`, marking it in `seen`.
    fn next_unseen(
        &self,
        start: NodeId,
        stack: &mut Vec<NodeId>,
        seen: &mut [bool],
    ) -> Option<NodeId> {
        while let Some(next) = stack.pop() {
            if next == start {
                continue;
            }
            let Some(flag) = seen.get_mut(next.index()) else {
                continue;
            };
            if *flag {
                continue;
            }
            *flag = true;
            stack.extend(self.next_level(next).rev());
            return Some(next);
        }
        None
    }

    fn next_level(&self, id: NodeId) -> impl DoubleEndedIterator<Item = NodeId> + '_ {
        let node = self.get(id);
        let children = node.map(|n| n.children.as_slice()).unwrap_or_default();
        let owns = node
            .map(|n| n.relations.owns.as_slice())
            .unwrap_or_default();
        children.iter().chain(owns).copied()
    }

    /// The parents of `id`, nearest first.
    pub fn ancestors(&self, id: NodeId) -> impl Iterator<Item = NodeId> + '_ {
        let mut current = self.get(id).and_then(|n| n.parent);
        std::iter::from_fn(move || {
            let next = current?;
            current = self.get(next).and_then(|n| n.parent);
            Some(next)
        })
    }

    /// The node's own text joined with its non-hidden descendants' text in tree order.
    #[must_use]
    pub fn text_content(&self, id: NodeId) -> &str {
        self.texts.get(id.index()).map_or("", String::as_str)
    }

    /// The node at a path from this or another snapshot.
    #[must_use]
    pub fn find_path(&self, path: &NodePath) -> Option<NodeId> {
        self.nodes.iter().find(|n| &n.path == path).map(|n| n.id)
    }

    /// The node at a path, as a node.
    #[must_use]
    pub fn node_at(&self, path: &NodePath) -> Option<&Node> {
        self.find_path(path).and_then(|id| self.get(id))
    }

    /// The node recorded at a raw index path, or the deepest node whose raw path is a prefix
    /// of it, which is the node that absorbed or merged that raw call.
    #[must_use]
    pub fn by_raw(&self, raw: &[u32]) -> Option<NodeId> {
        self.nodes
            .iter()
            .filter(|n| raw.starts_with(&n.raw))
            .max_by_key(|n| n.raw.len())
            .map(|n| n.id)
    }

    /// The window's root node.
    #[must_use]
    pub fn window(&self, id: WindowId) -> Option<NodeId> {
        self.roots
            .iter()
            .copied()
            .find(|root| self.get(*root).is_some_and(|n| n.window == id))
    }

    /// Rewrites the number of every `WidgetId::Unique` through `renumber`. iced numbers unique
    /// ids from one process-wide counter, so a trace renumbers them to compare across runs.
    pub fn renumber_widget_ids(&mut self, mut renumber: impl FnMut(usize) -> usize) {
        for node in &mut self.nodes {
            if let Some(WidgetId::Unique(n)) = &mut node.widget_id {
                *n = renumber(*n);
            }
        }
    }
}
