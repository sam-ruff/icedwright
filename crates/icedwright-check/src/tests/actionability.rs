use iced_core::mouse::Interaction;
use icedwright_semantics::{Layer, SemanticTree, StateSource};
use icedwright_types::{CursorSeen, Logical, Point, Role, Size, StateName, Vector};

use super::{
    annotated, annotated_with, container, overlay, path, rect, scrollable, state, text, tree,
};
use crate::actionability::{
    ActionKind, ActionRequest, Checks, Cover, DecidedBy, Enabled, Frames, LayerCursors,
    NotActionable, check, confirm_pointer, obscured_by,
};

fn frames<'a>(
    current: &'a SemanticTree,
    previous: &'a SemanticTree,
    cursors: &'a LayerCursors,
) -> Frames<'a> {
    Frames {
        current,
        previous,
        cursors,
    }
}

fn button_tree(x: f32) -> SemanticTree {
    tree(vec![annotated(
        Role::Button,
        "Save",
        rect(x, 100.0, 80.0, 40.0),
    )])
}

#[test]
fn a_still_visible_button_is_ready_at_its_centre() {
    let t = button_tree(100.0);
    let cursors = LayerCursors::new();
    let save = path(&t, Role::Button, "Save");
    let ready = check(
        frames(&t, &t, &cursors),
        &save,
        &ActionRequest::new(ActionKind::Click),
    )
    .unwrap();
    assert_eq!(ready.point, Logical(Point::new(140.0, 120.0)));
    assert_eq!(ready.enabled, Enabled::Probe);
}

#[test]
fn a_detached_node_is_reported() {
    let t = button_tree(100.0);
    let other = tree(vec![]);
    let cursors = LayerCursors::new();
    let save = path(&t, Role::Button, "Save");
    let error = check(
        frames(&other, &t, &cursors),
        &save,
        &ActionRequest::new(ActionKind::Click),
    )
    .unwrap_err();
    assert!(matches!(error, NotActionable::Detached { .. }));
}

#[test]
fn moving_bounds_are_not_stable() {
    let previous = button_tree(100.0);
    let current = button_tree(110.0);
    let cursors = LayerCursors::new();
    let save = path(&current, Role::Button, "Save");
    let error = check(
        frames(&current, &previous, &cursors),
        &save,
        &ActionRequest::new(ActionKind::Click),
    )
    .unwrap_err();
    let NotActionable::NotStable {
        previous, current, ..
    } = error
    else {
        panic!("expected NotStable, got {error:?}");
    };
    assert_eq!(previous.map(|r| r.x), Some(100.0));
    assert_eq!(current.x, 110.0);
}

#[test]
fn a_node_new_in_this_frame_is_not_stable() {
    let current = button_tree(100.0);
    let previous = tree(vec![]);
    let cursors = LayerCursors::new();
    let save = path(&current, Role::Button, "Save");
    let error = check(
        frames(&current, &previous, &cursors),
        &save,
        &ActionRequest::new(ActionKind::Click),
    )
    .unwrap_err();
    assert!(matches!(
        error,
        NotActionable::NotStable { previous: None, .. }
    ));
}

#[test]
fn fill_does_not_wait_for_stability() {
    let previous = tree(vec![annotated(
        Role::TextBox,
        "Title",
        rect(10.0, 10.0, 200.0, 30.0),
    )]);
    let current = tree(vec![annotated(
        Role::TextBox,
        "Title",
        rect(20.0, 10.0, 200.0, 30.0),
    )]);
    let cursors = LayerCursors::new();
    let title = path(&current, Role::TextBox, "Title");
    assert!(
        check(
            frames(&current, &previous, &cursors),
            &title,
            &ActionRequest::new(ActionKind::Fill)
        )
        .is_ok()
    );
}

#[test]
fn a_disabled_annotation_is_not_enabled() {
    let t = tree(vec![annotated_with(
        Role::Button,
        "Save",
        rect(10.0, 10.0, 80.0, 40.0),
        |a| {
            state(a, StateName::Disabled, true);
        },
    )]);
    let cursors = LayerCursors::new();
    let save = path(&t, Role::Button, "Save");
    let error = check(
        frames(&t, &t, &cursors),
        &save,
        &ActionRequest::new(ActionKind::Click),
    )
    .unwrap_err();
    assert_eq!(
        error,
        NotActionable::Disabled {
            node: save.clone(),
            decided_by: DecidedBy::State(StateSource::Annotation),
        }
    );
    // Hover does not need the node enabled.
    assert!(
        check(
            frames(&t, &t, &cursors),
            &save,
            &ActionRequest::new(ActionKind::Hover)
        )
        .is_ok()
    );
    // Force skips everything but attached.
    assert!(
        check(
            frames(&t, &t, &cursors),
            &save,
            &ActionRequest::new(ActionKind::Click).force()
        )
        .is_ok()
    );
}

#[test]
fn a_known_enabled_node_needs_no_probe() {
    let t = tree(vec![annotated_with(
        Role::Button,
        "Save",
        rect(10.0, 10.0, 80.0, 40.0),
        |a| {
            state(a, StateName::Disabled, false);
        },
    )]);
    let cursors = LayerCursors::new();
    let save = path(&t, Role::Button, "Save");
    let ready = check(
        frames(&t, &t, &cursors),
        &save,
        &ActionRequest::new(ActionKind::Click),
    )
    .unwrap();
    assert_eq!(ready.enabled, Enabled::Known);
}

#[test]
fn inert_siblings_of_a_modal_are_not_enabled() {
    let t = tree(vec![
        annotated(Role::Button, "Behind", rect(10.0, 10.0, 80.0, 40.0)),
        annotated_with(
            Role::Dialog,
            "Confirm",
            rect(200.0, 200.0, 300.0, 200.0),
            |a| {
                state(a, StateName::Modal, true);
            },
        )
        .with_children(vec![annotated(
            Role::Button,
            "Inside",
            rect(220.0, 220.0, 80.0, 40.0),
        )]),
    ]);
    let cursors = LayerCursors::new();
    let behind = path(&t, Role::Button, "Behind");
    let inside = path(&t, Role::Button, "Inside");
    let error = check(
        frames(&t, &t, &cursors),
        &behind,
        &ActionRequest::new(ActionKind::Click),
    )
    .unwrap_err();
    assert!(matches!(error, NotActionable::Inert { .. }), "{error:?}");
    assert!(
        check(
            frames(&t, &t, &cursors),
            &inside,
            &ActionRequest::new(ActionKind::Click)
        )
        .is_ok()
    );
}

#[test]
fn readonly_is_not_editable() {
    let t = tree(vec![annotated_with(
        Role::TextBox,
        "Title",
        rect(10.0, 10.0, 200.0, 30.0),
        |a| {
            state(a, StateName::Readonly, true);
        },
    )]);
    let cursors = LayerCursors::new();
    let title = path(&t, Role::TextBox, "Title");
    let error = check(
        frames(&t, &t, &cursors),
        &title,
        &ActionRequest::new(ActionKind::Fill),
    )
    .unwrap_err();
    assert!(
        matches!(error, NotActionable::NotEditable { .. }),
        "{error:?}"
    );
}

#[test]
fn hidden_and_zero_sized_nodes_are_not_visible() {
    let t = tree(vec![
        annotated_with(Role::Button, "Hidden", rect(10.0, 10.0, 80.0, 40.0), |a| {
            state(a, StateName::Hidden, true);
        }),
        annotated(Role::Button, "Empty", rect(10.0, 100.0, 0.0, 0.0)),
    ]);
    let cursors = LayerCursors::new();
    for name in ["Hidden", "Empty"] {
        let node = path(&t, Role::Button, name);
        let error = check(
            frames(&t, &t, &cursors),
            &node,
            &ActionRequest::new(ActionKind::Click),
        )
        .unwrap_err();
        assert!(
            matches!(
                error,
                NotActionable::Hidden { .. } | NotActionable::NoVisiblePart { .. }
            ),
            "{name}: {error:?}"
        );
    }
}

#[test]
fn visible_bounds_follow_nested_translations() {
    // An outer list scrolled by 100 holds an inner list scrolled by 50.
    let inner = scrollable(
        rect(0.0, 100.0, 400.0, 200.0),
        Size::new(400.0, 800.0),
        Vector::new(0.0, 50.0),
        1,
        vec![
            annotated(Role::Button, "Shown", rect(0.0, 300.0, 100.0, 40.0)),
            annotated(Role::Button, "Clipped", rect(0.0, 700.0, 100.0, 40.0)),
        ],
    );
    let outer = scrollable(
        rect(0.0, 0.0, 400.0, 400.0),
        Size::new(400.0, 1200.0),
        Vector::new(0.0, 100.0),
        0,
        vec![container(rect(0.0, 100.0, 400.0, 200.0), vec![inner])],
    );
    let t = tree(vec![outer]);
    let shown = t.node_at(&path(&t, Role::Button, "Shown")).unwrap();
    assert_eq!(shown.bounds.y, 150.0);
    assert!(shown.visible_bounds.is_some_and(|v| v.area() > 0.0));
    let cursors = LayerCursors::new();
    let clipped = path(&t, Role::Button, "Clipped");
    let error = check(
        frames(&t, &t, &cursors),
        &clipped,
        &ActionRequest::new(ActionKind::Click),
    )
    .unwrap_err();
    assert!(
        matches!(error, NotActionable::NoVisiblePart { .. }),
        "{error:?}"
    );
}

#[test]
fn a_fixed_position_outside_the_visible_part_is_refused() {
    let t = button_tree(100.0);
    let cursors = LayerCursors::new();
    let save = path(&t, Role::Button, "Save");
    let request = ActionRequest::new(ActionKind::Click).at(Logical(Point::new(90.0, 10.0)));
    let error = check(frames(&t, &t, &cursors), &save, &request).unwrap_err();
    assert!(
        matches!(error, NotActionable::PointOutside { .. }),
        "{error:?}"
    );
    let inside = ActionRequest::new(ActionKind::Click).at(Logical(Point::new(5.0, 5.0)));
    let ready = check(frames(&t, &t, &cursors), &save, &inside).unwrap();
    assert_eq!(ready.point, Logical(Point::new(105.0, 105.0)));
}

fn menu_over_button() -> SemanticTree {
    tree(vec![
        annotated(Role::Button, "Save", rect(100.0, 100.0, 80.0, 40.0)),
        overlay(
            1,
            vec![
                annotated(Role::Menu, "File", rect(90.0, 90.0, 200.0, 200.0)).with_children(vec![
                    annotated(Role::MenuItem, "Open", rect(90.0, 110.0, 200.0, 30.0)),
                ]),
            ],
        ),
    ])
}

#[test]
fn an_overlay_reading_covers_the_base_layer() {
    let t = menu_over_button();
    let save = path(&t, Role::Button, "Save");
    let open = path(&t, Role::MenuItem, "Open");
    let at = Logical(Point::new(140.0, 120.0));
    let cursors = LayerCursors::new().with(Layer::Base, CursorSeen::Unavailable);
    assert_eq!(
        obscured_by(&t, &save, at, &cursors),
        Cover::Covered(open.clone())
    );
    let error = check(
        frames(&t, &t, &cursors),
        &save,
        &ActionRequest::new(ActionKind::Click),
    )
    .unwrap_err();
    assert!(
        matches!(&error, NotActionable::Covered { by, layer: Layer::Overlay(1), .. } if *by == open),
        "{error:?}"
    );
}

#[test]
fn an_available_base_reading_ignores_an_overlay_that_did_not_take_the_pointer() {
    let t = menu_over_button();
    let save = path(&t, Role::Button, "Save");
    let at = Logical(Point::new(140.0, 120.0));
    let cursors = LayerCursors::new().with(Layer::Base, CursorSeen::Available);
    assert_eq!(obscured_by(&t, &save, at, &cursors), Cover::Clear);
    // With no reading at all, the overlay may cover it.
    assert!(matches!(
        obscured_by(&t, &save, at, &LayerCursors::new()),
        Cover::PossiblyCovered { .. }
    ));
}

#[test]
fn a_scrim_covers_everything_below_it_in_paint_order() {
    let t = tree(vec![container(
        rect(0.0, 0.0, 800.0, 600.0),
        vec![
            annotated(Role::Button, "Behind", rect(100.0, 100.0, 80.0, 40.0)),
            annotated(Role::Scrim, "", rect(0.0, 0.0, 800.0, 600.0)),
            annotated(Role::Dialog, "Confirm", rect(200.0, 200.0, 300.0, 200.0)).with_children(
                vec![annotated(
                    Role::Button,
                    "Inside",
                    rect(220.0, 220.0, 80.0, 40.0),
                )],
            ),
        ],
    )]);
    let cursors = LayerCursors::new();
    let behind = path(&t, Role::Button, "Behind");
    let inside = path(&t, Role::Button, "Inside");
    let scrim = t
        .iter()
        .find(|n| n.role == Role::Scrim)
        .unwrap()
        .path
        .clone();
    assert_eq!(
        obscured_by(&t, &behind, Logical(Point::new(140.0, 120.0)), &cursors),
        Cover::Covered(scrim)
    );
    assert_eq!(
        obscured_by(&t, &inside, Logical(Point::new(260.0, 240.0)), &cursors),
        Cover::Clear
    );
}

#[test]
fn an_inferred_target_under_a_later_stack_sibling_is_possibly_covered() {
    let t = tree(vec![container(
        rect(0.0, 0.0, 400.0, 100.0),
        vec![
            text("Behind", rect(0.0, 0.0, 400.0, 100.0)),
            text("Toast", rect(100.0, 20.0, 200.0, 60.0)),
        ],
    )]);
    let cursors = LayerCursors::new();
    let behind = path(&t, Role::Text, "Behind");
    let toast = path(&t, Role::Text, "Toast");
    assert_eq!(
        obscured_by(&t, &behind, Logical(Point::new(200.0, 50.0)), &cursors),
        Cover::PossiblyCovered { subtree: toast }
    );
    assert_eq!(
        obscured_by(&t, &behind, Logical(Point::new(20.0, 50.0)), &cursors),
        Cover::Clear
    );
}

#[test]
fn siblings_in_a_row_never_cover_each_other() {
    let t = tree(vec![container(
        rect(0.0, 0.0, 400.0, 40.0),
        vec![
            text("Left", rect(0.0, 0.0, 200.0, 40.0)),
            text("Right", rect(200.0, 0.0, 200.0, 40.0)),
        ],
    )]);
    let cursors = LayerCursors::new();
    for (name, x) in [("Left", 100.0), ("Right", 300.0)] {
        let node = path(&t, Role::Text, name);
        assert_eq!(
            obscured_by(&t, &node, Logical(Point::new(x, 20.0)), &cursors),
            Cover::Clear
        );
    }
}

#[test]
fn an_annotated_target_trusts_its_own_reading() {
    let build = |seen: CursorSeen| {
        tree(vec![container(
            rect(0.0, 0.0, 400.0, 100.0),
            vec![
                annotated_with(Role::Button, "Under", rect(0.0, 0.0, 400.0, 100.0), |a| {
                    a.cursor_seen = Some(seen);
                }),
                text("Layer", rect(100.0, 20.0, 200.0, 60.0)),
            ],
        )])
    };
    let at = Logical(Point::new(200.0, 50.0));
    let cursors = LayerCursors::new();
    let clear = build(CursorSeen::Available);
    assert_eq!(
        obscured_by(&clear, &path(&clear, Role::Button, "Under"), at, &cursors),
        Cover::Clear
    );
    let covered = build(CursorSeen::Levitating);
    let layer = path(&covered, Role::Text, "Layer");
    assert_eq!(
        obscured_by(
            &covered,
            &path(&covered, Role::Button, "Under"),
            at,
            &cursors
        ),
        Cover::Covered(layer)
    );
}

#[test]
fn the_per_action_table() {
    let all = Checks {
        visible: true,
        stable: true,
        enabled: true,
        editable: false,
        receives_events: true,
    };
    let no_enabled = Checks {
        enabled: false,
        ..all
    };
    for kind in [
        ActionKind::Click,
        ActionKind::DoubleClick,
        ActionKind::TripleClick,
        ActionKind::RightClick,
        ActionKind::Toggle,
        ActionKind::SetValue,
        ActionKind::SelectOption,
        ActionKind::DragSource,
    ] {
        assert_eq!(kind.checks(), all, "{kind:?}");
    }
    for kind in [
        ActionKind::Hover,
        ActionKind::DragTarget,
        ActionKind::Scroll,
        ActionKind::SelectText,
    ] {
        assert_eq!(kind.checks(), no_enabled, "{kind:?}");
    }
    assert_eq!(ActionKind::Press.checks(), Checks::NONE);
    assert_eq!(ActionKind::Focus.checks(), Checks::NONE);
    let fill = ActionKind::Fill.checks();
    assert!(fill.visible && fill.enabled && fill.editable && !fill.stable && !fill.receives_events);
}

#[test]
fn the_pointer_probe_confirms_or_refuses() {
    let t = tree(vec![
        annotated(Role::Button, "Save", rect(10.0, 10.0, 80.0, 40.0)),
        annotated(Role::TextBox, "Title", rect(10.0, 100.0, 200.0, 30.0)),
        annotated(Role::Heading, "Notes", rect(10.0, 200.0, 200.0, 30.0)),
    ]);
    let save = path(&t, Role::Button, "Save");
    let title = path(&t, Role::TextBox, "Title");
    let heading = path(&t, Role::Heading, "Notes");
    let at = Logical(Point::new(50.0, 30.0));
    assert!(confirm_pointer(&t, &save, at, Interaction::Pointer).is_ok());
    assert!(matches!(
        confirm_pointer(&t, &save, at, Interaction::Idle),
        Err(NotActionable::UnannotatedScrim {
            role: Role::Button,
            ..
        })
    ));
    assert!(matches!(
        confirm_pointer(&t, &save, at, Interaction::None),
        Err(NotActionable::Disabled {
            decided_by: DecidedBy::PointerProbe,
            ..
        })
    ));
    assert!(confirm_pointer(&t, &title, at, Interaction::Text).is_ok());
    assert!(matches!(
        confirm_pointer(&t, &title, at, Interaction::Idle),
        Err(NotActionable::NotEditable {
            decided_by: DecidedBy::PointerProbe,
            ..
        })
    ));
    assert!(matches!(
        confirm_pointer(&t, &title, at, Interaction::NotAllowed),
        Err(NotActionable::Disabled { .. })
    ));
    assert!(confirm_pointer(&t, &heading, at, Interaction::Idle).is_ok());
}

#[test]
fn the_unannotated_scrim_message_names_the_gap() {
    let t = button_tree(100.0);
    let save = path(&t, Role::Button, "Save");
    let error = confirm_pointer(
        &t,
        &save,
        Logical(Point::new(412.0, 230.0)),
        Interaction::Idle,
    )
    .unwrap_err();
    let message = error.to_string();
    assert!(
        message.starts_with("The pointer at 412,230 reports Idle, but the target is a button"),
        "{message}"
    );
    assert!(message.contains("semantic(..).role(role::Scrim)"));
    assert!(message.contains("Click::new().force()"));
}
