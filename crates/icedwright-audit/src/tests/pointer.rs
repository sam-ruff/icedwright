use iced_core::mouse::Interaction;
use icedwright_protocol::{RawAnnotation, RawCall, RawNode, RawTree, RawWindow, RawWindowInfo};
use icedwright_semantics::{SemanticTree, WindowId, infer};
use icedwright_types::{Point, Role, ScaleFactor, Size};

use super::{rect, run};
use crate::{AuditInput, PointerReading, Rule, hover_targets};

fn text(content: &str, x: f32, y: f32) -> RawNode {
    RawNode::new(
        RawCall::Text {
            content: content.to_owned(),
        },
        rect(x, y, 40.0, 20.0),
    )
}

/// A plain iced button (a container around its label), a bare container around a text, and an
/// annotated button.
pub(super) fn tree() -> SemanticTree {
    let annotation = RawAnnotation {
        role: Some(Role::Button),
        name: Some("Save".to_owned()),
        ..RawAnnotation::default()
    };
    let children = vec![
        RawNode::new(RawCall::Container, rect(0.0, 0.0, 40.0, 20.0))
            .with_children(vec![text("Delete", 0.0, 0.0)]),
        RawNode::new(RawCall::Container, rect(0.0, 40.0, 40.0, 20.0))
            .with_children(vec![text("Hello", 0.0, 40.0)]),
        RawNode::new(
            RawCall::Annotation(Box::new(annotation)),
            rect(0.0, 80.0, 40.0, 20.0),
        )
        .with_children(vec![text("Save", 0.0, 80.0)]),
    ];
    let id = WindowId(0);
    let size = Size::new(200.0, 200.0);
    infer(&RawTree {
        windows: vec![RawWindow {
            id: Some(id),
            info: Some(RawWindowInfo {
                id,
                title: "Zoo".to_owned(),
                size,
                scale_factor: ScaleFactor::default(),
            }),
            root: RawNode::new(RawCall::Group, rect(0.0, 0.0, 200.0, 200.0))
                .with_children(children),
        }],
    })
}

#[test]
fn hover_targets_are_the_roleless_leaf_containers() {
    let tree = tree();
    let targets = hover_targets(&tree);
    assert_eq!(targets.len(), 2, "{targets:#?}");
    assert!(
        targets
            .iter()
            .all(|t| tree.get(t.node).is_some_and(|n| n.role == Role::Generic))
    );
    assert_eq!(
        targets.first().map(|t| t.at.get()),
        Some(Point::new(20.0, 10.0))
    );
}

#[test]
fn a_container_inside_an_annotated_button_is_not_a_hover_target() {
    let annotation = RawAnnotation {
        role: Some(Role::Button),
        name: Some("Close".to_owned()),
        ..RawAnnotation::default()
    };
    let icon = RawNode::new(RawCall::Container, rect(4.0, 4.0, 12.0, 12.0));
    let button =
        RawNode::new(RawCall::Container, rect(0.0, 0.0, 20.0, 20.0)).with_children(vec![icon]);
    let id = WindowId(0);
    let tree = infer(&RawTree {
        windows: vec![RawWindow {
            id: Some(id),
            info: Some(RawWindowInfo {
                id,
                title: "Icons".to_owned(),
                size: Size::new(200.0, 200.0),
                scale_factor: ScaleFactor::default(),
            }),
            root: RawNode::new(RawCall::Group, rect(0.0, 0.0, 200.0, 200.0)).with_children(vec![
                RawNode::new(
                    RawCall::Annotation(Box::new(annotation)),
                    rect(0.0, 0.0, 20.0, 20.0),
                )
                .with_children(vec![button]),
            ]),
        }],
    });
    assert!(
        hover_targets(&tree).is_empty(),
        "{:#?}",
        hover_targets(&tree)
    );
}

#[test]
fn a_pointer_over_a_roleless_container_is_an_unannotated_control() {
    let tree = tree();
    let targets = hover_targets(&tree);
    let readings: Vec<PointerReading> = targets
        .iter()
        .zip([Interaction::Pointer, Interaction::Idle])
        .map(|(target, interaction)| PointerReading {
            node: target.node,
            interaction,
        })
        .chain(
            tree.iter()
                .filter(|n| n.role == Role::Button)
                .map(|n| PointerReading {
                    node: n.id,
                    interaction: Interaction::Pointer,
                }),
        )
        .collect();
    let input = AuditInput::new(&tree).pointer_readings(&readings);
    let findings = run(Rule::UnannotatedControl, &input).findings;
    assert_eq!(findings.len(), 1, "{findings:#?}");
    assert_eq!(
        findings.first().map(|f| f.message.as_str()),
        Some(
            "a container showing \"Delete\" shows a pointer cursor on hover but has no role; annotate it with `semantic(..).role(..)` so assistive technology and locators can find it"
        )
    );
}

#[test]
fn the_pointer_rule_runs_only_when_asked() {
    let tree = tree();
    let audit = crate::Audit::wcag22_aa();
    assert!(!audit.rules().contains(&Rule::UnannotatedControl));
    assert!(!audit.needs().contains(&crate::Needs::PointerReadings));
    let audit = audit.probe_pointer(true);
    assert!(audit.rules().contains(&Rule::UnannotatedControl));
    let report = run(Rule::UnannotatedControl, &AuditInput::new(&tree));
    assert_eq!(report.skipped.len(), 1);
}
