use icedwright_check::{LayerCursors, Rgba};
use icedwright_semantics::{Layer, SemanticTree, TreeBuilder};
use icedwright_types::{CursorSeen, Role, role};

use super::{frame, logical, path, run, window};
use crate::{
    AuditInput, FocusFrames, FocusWalk, Measurement, Rule, TabPress, chain_nodes, next_focus,
    walk_length,
};

#[test]
fn a_walk_of_count_plus_one_steps_restores_any_start() {
    for count in 0..6 {
        let starts = std::iter::once(None).chain((0..count).map(Some));
        for start in starts {
            let mut focus = start;
            for _ in 0..walk_length(count) {
                focus = next_focus(count, focus);
            }
            assert_eq!(focus, start, "count {count} from {start:?}");
        }
    }
    assert_eq!(next_focus(3, None), Some(0));
    assert_eq!(next_focus(3, Some(1)), Some(2));
    assert_eq!(next_focus(3, Some(2)), None);
    assert_eq!(next_focus(0, None), None);
}

/// Three buttons in a row at x = 0, 40 and 80, each 30 by 30.
fn row() -> SemanticTree {
    TreeBuilder::window("Toolbar")
        .size(200.0, 100.0)
        .child(role::Toolbar, "Tools", |t| {
            t.bounds(0.0, 0.0, 200.0, 30.0)
                .child(role::Button, "A", |b| b.bounds(0.0, 0.0, 30.0, 30.0))
                .child(role::Button, "B", |b| b.bounds(40.0, 0.0, 30.0, 30.0))
                .child(role::Button, "C", |b| b.bounds(80.0, 0.0, 30.0, 30.0))
        })
        .build()
}

fn at(x: f32) -> Option<icedwright_types::Logical<icedwright_types::Rect>> {
    Some(logical(x, 0.0, 30.0, 30.0))
}

#[test]
fn the_chain_and_its_nodes() {
    let tree = row();
    let walk = FocusWalk {
        window: None,
        start: None,
        steps: vec![at(0.0), at(80.0), at(40.0), None],
    };
    assert!(walk.restored());
    assert_eq!(walk.chain().len(), 3);
    let names: Vec<_> = chain_nodes(&tree, &walk)
        .into_iter()
        .filter_map(|id| tree.get(id).and_then(|n| n.name.clone()))
        .collect();
    assert_eq!(names, ["A", "C", "B"]);
    let unrestored = FocusWalk {
        window: None,
        start: None,
        steps: vec![at(0.0)],
    };
    assert!(!unrestored.restored());
}

#[test]
fn a_control_missing_from_the_chain_is_unreachable() {
    let tree = row();
    let walk = FocusWalk {
        window: None,
        start: None,
        steps: vec![at(0.0), at(80.0), None],
    };
    let input = AuditInput::new(&tree).focus_walk(&walk);
    let findings = run(Rule::KeyboardReachable, &input).findings;
    assert_eq!(findings.len(), 1, "{findings:#?}");
    assert_eq!(
        findings.first().map(|f| &f.node),
        Some(&path(&tree, Role::Button, "B"))
    );
    assert!(
        findings
            .first()
            .is_some_and(|f| f.message.contains("upstream change `button-focus`")),
        "{findings:#?}"
    );

    let full = FocusWalk {
        window: None,
        start: None,
        steps: vec![at(0.0), at(40.0), at(80.0), None],
    };
    let input = AuditInput::new(&tree).focus_walk(&full);
    assert!(run(Rule::KeyboardReachable, &input).findings.is_empty());
}

#[test]
fn only_the_walked_window_is_checked_for_reachability() {
    let tree = TreeBuilder::window("Main")
        .size(200.0, 100.0)
        .child(role::Button, "A", |b| b.bounds(0.0, 0.0, 30.0, 30.0))
        .and_window("Other")
        .size(200.0, 100.0)
        .child(role::Button, "Elsewhere", |b| {
            b.bounds(0.0, 40.0, 30.0, 30.0)
        })
        .build();
    let main = tree
        .roots()
        .first()
        .and_then(|id| tree.get(*id))
        .map(|n| n.window);
    let walk = FocusWalk {
        window: main,
        start: None,
        steps: vec![at(0.0), None],
    };
    let input = AuditInput::new(&tree).focus_walk(&walk);
    let findings = run(Rule::KeyboardReachable, &input).findings;
    assert!(findings.is_empty(), "{findings:#?}");
}

#[test]
fn focus_order_against_reading_order_is_reported() {
    let tree = row();
    let backwards = FocusWalk {
        window: None,
        start: None,
        steps: vec![at(0.0), at(80.0), at(40.0), None],
    };
    let input = AuditInput::new(&tree).focus_walk(&backwards);
    let findings = run(Rule::FocusOrder, &input).findings;
    assert_eq!(findings.len(), 1, "{findings:#?}");
    assert_eq!(
        findings.first().map(|f| f.message.as_str()),
        Some(
            "focus moves from button \"C\" to button \"B\", which reads before it in the same container"
        )
    );

    let forwards = FocusWalk {
        window: None,
        start: None,
        steps: vec![at(0.0), at(40.0), at(80.0), None],
    };
    let input = AuditInput::new(&tree).focus_walk(&forwards);
    assert!(run(Rule::FocusOrder, &input).findings.is_empty());
}

#[test]
fn focus_order_between_containers_is_not_compared() {
    let tree = TreeBuilder::window("Panes")
        .size(200.0, 100.0)
        .child(role::Navigation, "Sidebar", |n| {
            n.bounds(100.0, 0.0, 100.0, 30.0)
                .child(role::Button, "Inbox", |b| b.bounds(100.0, 0.0, 30.0, 30.0))
        })
        .child(role::Region, "Content", |r| {
            r.bounds(0.0, 0.0, 100.0, 30.0)
                .child(role::Button, "Reply", |b| b.bounds(0.0, 0.0, 30.0, 30.0))
        })
        .build();
    let walk = FocusWalk {
        window: None,
        start: None,
        steps: vec![at(100.0), at(0.0), None],
    };
    let input = AuditInput::new(&tree).focus_walk(&walk);
    assert!(run(Rule::FocusOrder, &input).findings.is_empty());
}

#[test]
fn tab_that_moves_nothing_is_reported() {
    let tree = row();
    let walk = FocusWalk {
        window: None,
        start: None,
        steps: vec![at(0.0), at(40.0), at(80.0), None],
    };
    let stuck = AuditInput::new(&tree)
        .focus_walk(&walk)
        .tab_press(TabPress::default());
    let findings = run(Rule::TabMovesFocus, &stuck).findings;
    assert_eq!(findings.len(), 1);
    assert!(
        findings
            .first()
            .is_some_and(|f| f.message.contains("focus_next()")),
        "{findings:#?}"
    );

    let moving = AuditInput::new(&tree)
        .focus_walk(&walk)
        .tab_press(TabPress {
            before: None,
            after: at(0.0),
        });
    assert!(run(Rule::TabMovesFocus, &moving).findings.is_empty());

    let empty = FocusWalk::default();
    let nothing_to_focus = AuditInput::new(&tree)
        .focus_walk(&empty)
        .tab_press(TabPress::default());
    assert!(
        run(Rule::TabMovesFocus, &nothing_to_focus)
            .findings
            .is_empty()
    );

    let report = run(
        Rule::TabMovesFocus,
        &AuditInput::new(&tree).focus_walk(&walk),
    );
    assert_eq!(report.skipped.len(), 1);
}

#[test]
fn focus_must_change_pixels_near_the_node() {
    let tree = row();
    let node = path(&tree, Role::Button, "B");
    let before = frame(200, 100, |_, _| Rgba::WHITE);
    let ringed = frame(200, 100, |x, y| {
        if x == 37 && y == 10 {
            Rgba::BLACK
        } else {
            Rgba::WHITE
        }
    });
    let far = frame(200, 100, |x, y| {
        if x == 150 && y == 80 {
            Rgba::BLACK
        } else {
            Rgba::WHITE
        }
    });

    let pairs = [FocusFrames {
        node: &node,
        before: &before,
        after: &ringed,
    }];
    let input = AuditInput::new(&tree).focus_frames(&pairs);
    assert!(run(Rule::FocusVisible, &input).findings.is_empty());

    let pairs = [FocusFrames {
        node: &node,
        before: &before,
        after: &far,
    }];
    let input = AuditInput::new(&tree).focus_frames(&pairs);
    let findings = run(Rule::FocusVisible, &input).findings;
    assert_eq!(findings.len(), 1);
    assert_eq!(
        findings.first().and_then(|f| f.measured.clone()),
        Some(Measurement::ChangedPixels { count: 0 })
    );
}

fn covered_field() -> SemanticTree {
    TreeBuilder::window("Form")
        .size(200.0, 100.0)
        .child(role::TextBox, "Name", |t| {
            t.focused(true).bounds(10.0, 10.0, 100.0, 20.0)
        })
        .overlay(1, |o| {
            o.child(role::Dialog, "Popover", |d| {
                d.bounds(0.0, 0.0, 200.0, 100.0)
            })
        })
        .build()
}

#[test]
fn a_focused_node_under_another_layer_is_obscured() {
    let tree = covered_field();
    let under = LayerCursors::new().with(Layer::Base, CursorSeen::Unavailable);
    let input = AuditInput::new(&tree).cursors(&under);
    let findings = run(Rule::FocusNotObscured, &input).findings;
    assert_eq!(findings.len(), 1, "{findings:#?}");
    assert!(
        findings.first().is_some_and(|f| f
            .message
            .starts_with("textbox \"Name\" has focus but is entirely covered by")),
        "{findings:#?}"
    );

    let clear = LayerCursors::new().with(Layer::Base, CursorSeen::Available);
    let input = AuditInput::new(&tree).cursors(&clear);
    assert!(run(Rule::FocusNotObscured, &input).findings.is_empty());
    let _ = window(&tree);
}
