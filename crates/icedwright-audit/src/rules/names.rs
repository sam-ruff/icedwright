//! Names: unlabelled controls, placeholder-only labels and duplicate names in one scope.

use std::collections::BTreeMap;

use icedwright_semantics::{NameSource, Node, NodeId, SemanticTree};
use icedwright_types::Role;
use icedwright_types::role::Capabilities;

use super::{controls, describe};
use crate::finding::Finding;
use crate::rule::Rule;

pub(super) fn unlabelled(tree: &SemanticTree) -> Vec<Finding> {
    controls(tree)
        .filter(|node| {
            node.name
                .as_deref()
                .is_none_or(|name| name.trim().is_empty())
        })
        .map(|node| {
            let message = format!(
                "{} has no accessible name; give it a name, a label or a tooltip",
                node.role.selector_name()
            );
            Finding::new(Rule::UnlabelledControl, tree, node, message)
        })
        .collect()
}

pub(super) fn placeholder_only(tree: &SemanticTree) -> Vec<Finding> {
    controls(tree)
        .filter(|node| node.role.capabilities().contains(Capabilities::EDITABLE))
        .filter(|node| node.name_source == NameSource::Placeholder)
        .map(|node| {
            let message = format!(
                "{} is named only by its placeholder, which disappears once something is typed; give it a label",
                describe(node)
            );
            Finding::new(Rule::PlaceholderOnlyLabel, tree, node, message)
        })
        .collect()
}

const SCOPES: &[Role] = &[
    Role::ListItem,
    Role::Row,
    Role::TabPanel,
    Role::Dialog,
    Role::AlertDialog,
    Role::Region,
    Role::Window,
];

/// The nearest ancestor that scopes names: a list item, row, tab panel, dialog, region or
/// window.
fn scope_of(tree: &SemanticTree, node: &Node) -> Option<NodeId> {
    tree.ancestors(node.id)
        .find(|id| tree.get(*id).is_some_and(|n| SCOPES.contains(&n.role)))
}

pub(super) fn duplicates(tree: &SemanticTree) -> Vec<Finding> {
    let mut first: BTreeMap<(NodeId, Role, String), &Node> = BTreeMap::new();
    let mut findings = Vec::new();
    for node in controls(tree) {
        let Some(name) = node
            .name
            .as_deref()
            .map(str::trim)
            .filter(|n| !n.is_empty())
        else {
            continue;
        };
        let Some(scope) = scope_of(tree, node) else {
            continue;
        };
        let key = (scope, node.role, name.to_owned());
        let Some(earlier) = first.get(&key) else {
            first.insert(key, node);
            continue;
        };
        let scope_name = tree.get(scope).map(describe).unwrap_or_default();
        let message = format!(
            "{} has the same role and name as {} in the same {scope_name}; a person using a screen reader cannot tell them apart",
            describe(node),
            earlier.path
        );
        findings.push(Finding::new(Rule::DuplicateName, tree, node, message));
    }
    findings
}
