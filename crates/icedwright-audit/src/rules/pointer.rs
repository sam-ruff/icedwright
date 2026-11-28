//! The opt-in pointer probe: a roleless container that shows a pointer cursor on hover is
//! almost certainly a plain iced button, checkbox, radio, toggler, slider or pick list.

use iced_core::mouse::Interaction;
use icedwright_check::actionability::visible_part;
use icedwright_semantics::{Kind, Node, OperationKind, SemanticTree};
use icedwright_types::{Logical, Role};

use super::interactive;
use crate::finding::Finding;
use crate::input::{AuditInput, HoverTarget};
use crate::rule::Rule;

fn is_container(node: &Node) -> bool {
    node.kind == Kind::Inferred(OperationKind::Container)
}

fn roleless(node: &Node) -> bool {
    matches!(node.role, Role::Generic | Role::Unknown)
}

/// Roleless leaf containers to hover, at the centre of their visible part: inferred
/// containers with no role whose descendants hold no container and no interactive node.
#[must_use]
pub fn hover_targets(tree: &SemanticTree) -> Vec<HoverTarget> {
    tree.iter()
        .filter(|node| is_container(node) && roleless(node) && !node.states.hidden)
        .filter(|node| {
            !tree
                .descendants(node.id)
                .filter_map(|id| tree.get(id))
                .any(|n| is_container(n) || interactive(n.role))
        })
        // A container inside a control, such as an icon in a button, shows its pointer.
        .filter(|node| {
            !tree
                .ancestors(node.id)
                .filter_map(|id| tree.get(id))
                .any(|n| interactive(n.role))
        })
        .filter_map(|node| {
            visible_part(node).map(|rect| HoverTarget {
                node: node.id,
                path: node.path.clone(),
                at: Logical(rect.center()),
            })
        })
        .collect()
}

pub(super) fn unannotated(input: &AuditInput<'_>) -> Vec<Finding> {
    let (tree, Some(readings)) = (input.tree(), input.readings()) else {
        return Vec::new();
    };
    readings
        .iter()
        .filter(|reading| reading.interaction == Interaction::Pointer)
        .filter_map(|reading| tree.get(reading.node))
        .filter(|node| !interactive(node.role))
        .map(|node| {
            let text = tree.text_content(node.id);
            let shown = if text.is_empty() {
                String::new()
            } else {
                format!(" showing {text:?}")
            };
            let message = format!(
                "a container{shown} shows a pointer cursor on hover but has no role; annotate it with `semantic(..).role(..)` so assistive technology and locators can find it"
            );
            Finding::new(Rule::UnannotatedControl, tree, node, message)
        })
        .collect()
}
