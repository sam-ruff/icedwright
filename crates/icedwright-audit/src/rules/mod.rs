//! Each built-in rule as a pure function over an [`AuditInput`].

mod contrast;
mod keyboard;
mod names;
mod pointer;
mod target;

pub use keyboard::{chain_nodes, next_focus, walk_length};
pub use pointer::hover_targets;

use icedwright_check::actionability::visible_part;
use icedwright_semantics::{Node, NodeId, SemanticTree};
use icedwright_types::{Rect, Role};

use crate::finding::Finding;
use crate::input::AuditInput;
use crate::rule::Rule;

/// The findings of one built-in rule. The caller checks the input has what the rule needs.
pub(crate) fn run(rule: Rule, input: &AuditInput<'_>) -> Vec<Finding> {
    match rule {
        Rule::UnlabelledControl => names::unlabelled(input.tree()),
        Rule::PlaceholderOnlyLabel => names::placeholder_only(input.tree()),
        Rule::DuplicateName => names::duplicates(input.tree()),
        Rule::UnannotatedControl => pointer::unannotated(input),
        Rule::TextContrast => contrast::text(input, false),
        Rule::ContrastIndeterminate => contrast::text(input, true),
        Rule::ControlContrast => contrast::controls_contrast(input),
        Rule::TargetSize => target::target_size(input.tree()),
        Rule::KeyboardReachable => keyboard::reachable(input),
        Rule::TabMovesFocus => keyboard::tab_moves_focus(input),
        Rule::FocusOrder => keyboard::focus_order(input),
        Rule::FocusVisible => keyboard::focus_visible(input),
        Rule::FocusNotObscured => keyboard::not_obscured(input),
    }
}

/// Whether a role is interactive, as [`Role::is_interactive`] defines it.
pub(crate) fn interactive(role: Role) -> bool {
    role.is_interactive()
}

/// Interactive nodes a person can perceive: not hidden and not the window.
pub(crate) fn controls(tree: &SemanticTree) -> impl Iterator<Item = &Node> {
    tree.iter()
        .filter(|node| interactive(node.role) && !node.states.hidden)
}

/// Whether the node or an ancestor is disabled.
pub(crate) fn disabled(tree: &SemanticTree, node: &Node) -> bool {
    node.states.disabled == Some(true)
        || tree
            .ancestors(node.id)
            .filter_map(|id| tree.get(id))
            .any(|n| n.states.disabled == Some(true))
}

/// Whether `id` is `other` or lies above or below it.
pub(crate) fn related(tree: &SemanticTree, id: NodeId, other: NodeId) -> bool {
    id == other || tree.ancestors(id).any(|a| a == other) || tree.ancestors(other).any(|a| a == id)
}

/// Nodes that have size but are scrolled or clipped out of view, which the frame rules skip.
pub(crate) fn offscreen(node: &Node) -> bool {
    !node.states.hidden && node.bounds.area() > 0.0 && visible_part(node).is_none()
}

/// Intersection over union of two rectangles.
pub(crate) fn overlap(a: Rect, b: Rect) -> f32 {
    let Some(shared) = a.intersection(b) else {
        return 0.0;
    };
    let union = a.area() + b.area() - shared.area();
    if union <= 0.0 {
        return 0.0;
    }
    shared.area() / union
}

/// The role's name as a selector prints it, with the node's name when it has one.
pub(crate) fn describe(node: &Node) -> String {
    match node.name.as_deref().filter(|n| !n.trim().is_empty()) {
        Some(name) => format!("{} {name:?}", node.role.selector_name()),
        None => node.role.selector_name().to_owned(),
    }
}

pub(crate) fn is_text(role: Role) -> bool {
    matches!(role, Role::Text | Role::Paragraph)
}
