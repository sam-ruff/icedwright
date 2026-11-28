use icedwright_semantics::TreeBuilder;
use icedwright_types::{Role, role};

use super::{path, tree_findings};
use crate::{Level, Rule, RuleRef};

#[test]
fn an_unnamed_button_is_unlabelled() {
    let tree = TreeBuilder::window("Editor")
        .child(role::Button, "", |b| b.bounds(0.0, 0.0, 30.0, 30.0))
        .child(role::Button, "Save", |b| b.bounds(40.0, 0.0, 30.0, 30.0))
        .child(role::Button, "", |b| {
            b.tooltip("Bold").bounds(80.0, 0.0, 30.0, 30.0)
        })
        .child(role::Heading, "", |h| h.level(1))
        .build();
    let findings = tree_findings(Rule::UnlabelledControl, &tree);
    assert_eq!(findings.len(), 1, "{findings:#?}");
    let Some(finding) = findings.first() else {
        return;
    };
    assert_eq!(finding.rule, RuleRef::Builtin(Rule::UnlabelledControl));
    assert_eq!(finding.level, Level::Error);
    assert_eq!(
        finding.message,
        "button has no accessible name; give it a name, a label or a tooltip"
    );
    assert_eq!(finding.bounds.get().width, 30.0);
}

#[test]
fn a_placeholder_is_not_a_label() {
    let tree = TreeBuilder::window("Search")
        .child(role::TextBox, "", |t| t.placeholder("Search notes"))
        .child(role::TextBox, "Title", |t| t.placeholder("Untitled"))
        .build();
    let findings = tree_findings(Rule::PlaceholderOnlyLabel, &tree);
    assert_eq!(findings.len(), 1, "{findings:#?}");
    assert_eq!(
        findings.first().map(|f| (f.level, f.message.as_str())),
        Some((
            Level::Warning,
            "textbox \"Search notes\" is named only by its placeholder, which disappears once something is typed; give it a label"
        ))
    );
}

#[test]
fn duplicate_names_count_within_one_scope() {
    let tree = TreeBuilder::window("Todo")
        .child(role::List, "Items", |l| {
            l.child(role::ListItem, "Water the beans", |i| {
                i.child(role::Button, "Delete", |b| b)
            })
            .child(role::ListItem, "Sow the leeks", |i| {
                i.child(role::Button, "Delete", |b| b)
            })
        })
        .child(role::Button, "Clear", |b| b)
        .child(role::Button, "Clear", |b| b)
        .child(role::Link, "Clear", |b| b)
        .build();
    let findings = tree_findings(Rule::DuplicateName, &tree);
    assert_eq!(findings.len(), 1, "{findings:#?}");
    let Some(finding) = findings.first() else {
        return;
    };
    assert!(
        finding
            .message
            .starts_with("button \"Clear\" has the same role and name as "),
        "{}",
        finding.message
    );
    let buttons: Vec<_> = tree
        .iter()
        .filter(|n| n.role == Role::Button && n.name.as_deref() == Some("Clear"))
        .map(|n| n.path.clone())
        .collect();
    assert_eq!(buttons.get(1), Some(&finding.node));
    assert!(finding.suggested.is_some());
    let _ = path(&tree, Role::Link, "Clear");
}
