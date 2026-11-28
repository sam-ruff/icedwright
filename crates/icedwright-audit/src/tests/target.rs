use icedwright_semantics::TreeBuilder;
use icedwright_types::role;

use super::tree_findings;
use crate::{Measurement, Rule};

#[test]
fn small_targets_too_close_together_fail() {
    let tree = TreeBuilder::window("Toolbar")
        .child(role::Button, "Bold", |b| b.bounds(0.0, 0.0, 20.0, 20.0))
        .child(role::Button, "Italic", |b| b.bounds(21.0, 0.0, 20.0, 20.0))
        .build();
    let findings = tree_findings(Rule::TargetSize, &tree);
    assert_eq!(findings.len(), 2, "{findings:#?}");
    assert_eq!(
        findings.first().and_then(|f| f.measured.clone()),
        Some(Measurement::Size {
            width: 20.0,
            height: 20.0
        })
    );
    assert_eq!(
        findings.first().map(|f| f.message.as_str()),
        Some(
            "button \"Bold\" is 20x20, under 24x24, and too close to button \"Italic\" for the spacing exception"
        )
    );
}

#[test]
fn small_targets_with_room_pass_the_spacing_exception() {
    // Circles of 24 centred at x = 10 and x = 34 just touch and do not intersect.
    let tree = TreeBuilder::window("Toolbar")
        .child(role::Button, "Bold", |b| b.bounds(0.0, 0.0, 20.0, 20.0))
        .child(role::Button, "Italic", |b| b.bounds(24.0, 0.0, 20.0, 20.0))
        .build();
    assert!(tree_findings(Rule::TargetSize, &tree).is_empty());
}

#[test]
fn a_small_target_beside_a_large_one_needs_its_circle_clear() {
    let close = TreeBuilder::window("Form")
        .child(role::CheckBox, "Remember me", |c| {
            c.bounds(0.0, 0.0, 16.0, 16.0)
        })
        .child(role::Button, "Sign in", |b| b.bounds(19.0, 0.0, 80.0, 30.0))
        .build();
    let findings = tree_findings(Rule::TargetSize, &close);
    assert_eq!(findings.len(), 1, "{findings:#?}");

    let apart = TreeBuilder::window("Form")
        .child(role::CheckBox, "Remember me", |c| {
            c.bounds(0.0, 0.0, 16.0, 16.0)
        })
        .child(role::Button, "Sign in", |b| b.bounds(21.0, 0.0, 80.0, 30.0))
        .build();
    assert!(tree_findings(Rule::TargetSize, &apart).is_empty());
}

#[test]
fn large_disabled_and_inline_targets_pass() {
    let tree = TreeBuilder::window("Page")
        .child(role::Button, "Save", |b| b.bounds(0.0, 0.0, 24.0, 24.0))
        .child(role::Button, "Undo", |b| {
            b.disabled(true).bounds(25.0, 0.0, 10.0, 10.0)
        })
        .child(role::Paragraph, "", |p| {
            p.bounds(0.0, 40.0, 200.0, 12.0)
                .child(role::Link, "terms", |l| l.bounds(0.0, 40.0, 30.0, 12.0))
                .child(role::Link, "privacy", |l| l.bounds(32.0, 40.0, 30.0, 12.0))
        })
        .build();
    assert!(tree_findings(Rule::TargetSize, &tree).is_empty());
}
