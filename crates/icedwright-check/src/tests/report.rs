use std::path::PathBuf;
use std::time::Duration;

use icedwright_locator::{AnyRole, Locator, Scope, get_by_role, role};
use icedwright_semantics::SemanticTree;
use icedwright_types::{Role, StateName};

use super::{annotated, annotated_with, rect, state, tree};
use crate::assertion::Assertion;
use crate::error::{Attempt, CheckError, Failure};
use crate::report::{FailureReport, around, describe_node, subject};

fn trash() -> SemanticTree {
    tree(vec![
        annotated(Role::Dialog, "Trash", rect(0.0, 0.0, 800.0, 400.0)).with_children(vec![
            annotated(Role::List, "", rect(10.0, 40.0, 780.0, 300.0)).with_children(vec![
                annotated(Role::ListItem, "Old plan", rect(10.0, 40.0, 780.0, 60.0)).with_children(
                    vec![
                        annotated_with(
                            Role::Button,
                            "Restore",
                            rect(640.0, 112.0, 96.0, 32.0),
                            |a| {
                                state(a, StateName::Disabled, true);
                            },
                        ),
                        annotated(
                            Role::Button,
                            "Delete for ever",
                            rect(600.0, 50.0, 150.0, 32.0),
                        ),
                    ],
                ),
            ]),
        ]),
    ])
}

fn restore() -> Locator<AnyRole> {
    get_by_role(role::Button).name("Restore").any_role()
}

fn failed(tree: &SemanticTree, locator: &Locator<AnyRole>, assertion: &Assertion) -> CheckError {
    let last = assertion.evaluate(tree, locator).unwrap();
    CheckError::Failed {
        matcher: assertion.name().into(),
        expected: last.outcome.expected.clone(),
        received: last.outcome.received.clone(),
        attempts: 312,
        failure: Box::new(Failure {
            log: vec![
                Attempt {
                    at: Duration::ZERO,
                    received: "resolved, disabled".to_owned(),
                    matches: 1,
                },
                Attempt {
                    at: Duration::from_secs(5),
                    received: "timeout".to_owned(),
                    matches: 1,
                },
            ],
            waited: Duration::from_secs(5),
            idle_since: Some(Duration::ZERO),
            external: Vec::new(),
            ceiling_reached: false,
            negated: false,
            broke_during: false,
            window_stalled: false,
            last,
        }),
    }
}

#[test]
fn a_mismatch_report_has_every_section() {
    let t = trash();
    let error = failed(&t, &restore(), &Assertion::Enabled);
    let report = FailureReport {
        subject: subject(&get_by_role(role::Button).name("Restore")),
        location: Some("examples/notes/tests/trash.rs:42:5".to_owned()),
        context: None,
        clock: "virtual time",
        error: &error,
        tree: Some(&t),
        held_tasks: vec!["notes.restore".to_owned()],
        screenshot: Some(PathBuf::from(
            "target/icedwright/traces/restoring.expect-3.png",
        )),
        trace: Some(PathBuf::from("target/icedwright/traces/restoring.iwtrace")),
    }
    .to_string();
    let expected_start = "expect(get_by_role(role::Button).name(\"Restore\")).to_be_enabled() failed\n\
                          after 5.000 s of virtual time, 312 attempts\n  at examples/notes/tests/trash.rs:42:5\n";
    assert!(report.starts_with(expected_start), "{report}");
    for section in [
        "  Expected: enabled\n",
        "  Received: disabled (annotation from app)\n",
        "  Resolved to:\n    button \"Restore\" [disabled]  at 640,112 96x32  layer base\n",
        "  Around it:\n",
        "   <- here",
        "  Call log:\n    +0.000s  resolved, disabled\n    +5.000s  timeout\n",
        "The app was idle from 0.000 s",
        "  Held tasks: notes.restore\n",
        "  Screenshot: target/icedwright/traces/restoring.expect-3.png\n",
        "              cargo icedwright trace open target/icedwright/traces/restoring.iwtrace\n",
    ] {
        assert!(report.contains(section), "missing {section:?} in\n{report}");
    }
}

#[test]
fn a_not_found_report_shows_the_diagnosis() {
    let t = trash();
    let locator = get_by_role(role::Button).name("Restor").any_role();
    let error = failed(&t, &locator, &Assertion::Visible);
    let report = FailureReport {
        subject: subject(&locator),
        location: None,
        context: Some("restoring a note".to_owned()),
        clock: "virtual time",
        error: &error,
        tree: Some(&t),
        held_tasks: Vec::new(),
        screenshot: None,
        trace: None,
    }
    .to_string();
    assert!(report.contains("  restoring a note\n"), "{report}");
    assert!(report.contains("  Received: not attached\n"), "{report}");
    assert!(
        report.contains("  Resolved to nothing:\n    Step 1 of 1"),
        "{report}"
    );
    assert!(report.contains("Restore"), "{report}");
}

#[test]
fn other_errors_print_through_the_same_report() {
    let error = CheckError::StateUnknown {
        state: StateName::Disabled,
        node: "button \"Plain\"".to_owned(),
        remedy: crate::assertion::STATE_REMEDY,
    };
    let report = FailureReport {
        subject: "expect(get_by_role(role::Button))".to_owned(),
        location: None,
        context: None,
        clock: "virtual time",
        error: &error,
        tree: None,
        held_tasks: Vec::new(),
        screenshot: None,
        trace: Some(PathBuf::from("t.iwtrace")),
    }
    .to_string();
    assert!(
        report.starts_with("expect(get_by_role(role::Button)) failed\n"),
        "{report}"
    );
    assert!(
        report.contains("disabled of button \"Plain\" is not known"),
        "{report}"
    );
    assert!(report.contains("  Trace:      t.iwtrace\n"), "{report}");
}

#[test]
fn around_marks_the_node_among_siblings_that_print_the_same_line() {
    let row =
        |name: &str, y: f32| {
            annotated(Role::ListItem, name, rect(0.0, y, 400.0, 30.0)).with_children(vec![
                annotated(Role::Button, "Delete", rect(300.0, y, 80.0, 30.0)),
            ])
        };
    let t = tree(vec![
        annotated(Role::List, "Todos", rect(0.0, 0.0, 400.0, 90.0)).with_children(vec![
            row("Buy milk", 0.0),
            row("Water the beans", 30.0),
            row("Sow the leeks", 60.0),
        ]),
    ]);
    let second = t
        .iter()
        .find(|n| n.role == Role::Button && n.bounds.y > 20.0 && n.bounds.y < 40.0)
        .unwrap();
    let text = around(&t, &second.path).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    let marked: Vec<usize> = lines
        .iter()
        .enumerate()
        .filter(|(_, l)| l.ends_with("<- here"))
        .map(|(i, _)| i)
        .collect();
    assert_eq!(marked.len(), 1, "{text}");
    assert!(
        lines[marked[0] - 1].contains("listitem \"Water the beans\""),
        "{text}"
    );
}

#[test]
fn around_marks_the_node() {
    let t = trash();
    let node = t
        .iter()
        .find(|n| n.name.as_deref() == Some("Restore"))
        .unwrap();
    let text = around(&t, &node.path).unwrap();
    let marked: Vec<&str> = text.lines().filter(|l| l.ends_with("<- here")).collect();
    assert_eq!(marked.len(), 1, "{text}");
    assert!(marked[0].contains("button \"Restore\""), "{text}");
    assert!(text.contains("Delete for ever"));
    assert_eq!(
        describe_node(node),
        "button \"Restore\" [disabled]  at 640,112 96x32  layer base"
    );
}
