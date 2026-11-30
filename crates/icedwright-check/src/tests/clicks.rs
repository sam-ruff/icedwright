use iced_core::mouse::Button;
use iced_core::mouse::click::{Click, Kind};
use icedwright_probe::ClickClock;
use icedwright_protocol::{RawCall, RawNode, WindowId};
use icedwright_semantics::{NodePath, SemanticTree};
use icedwright_types::{Logical, Point, Role, ScaleFactor, Size, Vector};
use proptest::prelude::*;

use super::{annotated, annotated_with, container, path, rect, scrollable, seeded, tree};
use crate::clicks::{
    ClickRefused, ContentPoint, Frame, MergeReason, PressHistory, RealCounter, RecordedPress,
    multi_click_allowed, place_press,
};

const WINDOW: WindowId = WindowId(0);

fn press(history: &mut PressHistory, tree: &SemanticTree, node: &NodePath, at: Point) -> Point {
    let placed = place_press(history, tree, node, Button::Left, Logical(at), false).unwrap();
    history.record(RecordedPress::at(
        tree,
        WINDOW,
        Button::Left,
        placed.point.0,
    ));
    placed.point.0
}

#[test]
fn a_second_press_at_the_same_point_moves_6_px() {
    let t = tree(vec![annotated(
        Role::Button,
        "Save",
        rect(100.0, 100.0, 80.0, 40.0),
    )]);
    let save = path(&t, Role::Button, "Save");
    let mut history = PressHistory::new();
    let first = press(&mut history, &t, &save, Point::new(140.0, 120.0));
    assert_eq!(first, Point::new(140.0, 120.0));
    let placed = place_press(&history, &t, &save, Button::Left, Logical(first), false).unwrap();
    assert_eq!(placed.nudged_from, Some(Logical(first)));
    assert_eq!(placed.point.0.distance(first), 6.0);
}

#[test]
fn a_raised_widget_scale_multiplies_the_nudge() {
    let t = tree(vec![annotated(
        Role::Button,
        "Save",
        rect(100.0, 100.0, 80.0, 40.0),
    )]);
    let save = path(&t, Role::Button, "Save");
    let mut history = PressHistory::for_widget_scale(ScaleFactor::X1_5);
    assert_eq!(history.separation(), 9.0);
    let first = press(&mut history, &t, &save, Point::new(140.0, 120.0));
    let placed = place_press(&history, &t, &save, Button::Left, Logical(first), false).unwrap();
    assert_eq!(placed.point.0.distance(first), 9.0);
    let fixed = place_press(
        &history,
        &t,
        &save,
        Button::Left,
        Logical(first + Vector::new(8.0, 0.0)),
        true,
    )
    .unwrap_err();
    let message = fixed.to_string();
    assert!(message.contains("less than 9 px away"), "{message}");
    assert!(message.contains("max_widget_scale"), "{message}");
}

#[test]
fn another_button_is_kept_apart_from_its_own_presses() {
    let t = tree(vec![
        annotated(Role::Button, "A", rect(10.0, 10.0, 40.0, 30.0)),
        annotated(Role::Button, "B", rect(200.0, 200.0, 60.0, 20.0)),
    ]);
    let a = path(&t, Role::Button, "A");
    let b = path(&t, Role::Button, "B");
    let mut history = PressHistory::new();
    let first = press(&mut history, &t, &a, Point::new(30.0, 25.0));
    let second = press(&mut history, &t, &b, Point::new(230.0, 210.0));
    assert_eq!(second, Point::new(230.0, 210.0));
    let third = press(&mut history, &t, &a, Point::new(30.0, 25.0));
    assert!(third.distance(first) >= 6.0, "{third:?}");
    assert_ne!(third, first);
}

#[test]
fn a_different_button_does_not_conflict() {
    let t = tree(vec![annotated(
        Role::Button,
        "Save",
        rect(100.0, 100.0, 80.0, 40.0),
    )]);
    let save = path(&t, Role::Button, "Save");
    let mut history = PressHistory::new();
    press(&mut history, &t, &save, Point::new(140.0, 120.0));
    let right = place_press(
        &history,
        &t,
        &save,
        Button::Right,
        Logical(Point::new(140.0, 120.0)),
        false,
    )
    .unwrap();
    assert_eq!(right.nudged_from, None);
}

#[test]
fn a_scrolled_press_conflicts_in_content_coordinates() {
    let list = |offset: f32| {
        tree(vec![scrollable(
            rect(0.0, 0.0, 400.0, 300.0),
            Size::new(400.0, 1000.0),
            Vector::new(0.0, offset),
            0,
            vec![annotated(
                Role::ListItem,
                "Row",
                rect(0.0, 100.0, 400.0, 40.0),
            )],
        )])
    };
    let before = list(0.0);
    let after = list(50.0);
    let mut history = PressHistory::new();
    history.record(RecordedPress::at(
        &before,
        WINDOW,
        Button::Left,
        Point::new(50.0, 120.0),
    ));
    let moved = RecordedPress::at(&after, WINDOW, Button::Left, Point::new(50.0, 70.0));
    let (_, frame) = history.conflict(&moved).unwrap();
    assert_eq!(frame, Frame::Content);
    // The same window point after the scroll lands elsewhere in the content.
    let still = RecordedPress::at(&after, WINDOW, Button::Left, Point::new(50.0, 120.0));
    assert_ne!(
        history.conflict(&still).map(|(_, f)| f),
        Some(Frame::Content)
    );
}

#[test]
fn window_points_are_compared_only_with_window_points() {
    let origin = Point::new(0.0, 0.0);
    let outside = RecordedPress {
        button: Button::Left,
        window: WINDOW,
        point: Point::new(50.0, 320.0),
        content: Vec::new(),
        offsets: Vec::new(),
    };
    let inside = RecordedPress {
        button: Button::Left,
        window: WINDOW,
        point: Point::new(50.0, 20.0),
        content: vec![ContentPoint {
            origin,
            point: Point::new(50.0, 320.0),
        }],
        offsets: Vec::new(),
    };
    let mut history = PressHistory::new();
    history.record(outside);
    assert!(history.conflict(&inside).is_none());

    let mut scrolled = PressHistory::new();
    scrolled.record(RecordedPress {
        content: vec![ContentPoint {
            origin,
            point: Point::new(52.0, 322.0),
        }],
        ..inside.clone()
    });
    let again = RecordedPress {
        point: Point::new(50.0, 200.0),
        ..inside
    };
    assert_eq!(
        scrolled.conflict(&again).map(|(_, f)| f),
        Some(Frame::Content)
    );
}

#[test]
fn a_text_box_whose_name_changed_is_still_refused() {
    let named = tree(vec![annotated(
        Role::TextBox,
        "Title",
        rect(10.0, 10.0, 300.0, 30.0),
    )]);
    let unnamed = tree(vec![annotated(
        Role::TextBox,
        "",
        rect(10.0, 10.0, 300.0, 30.0),
    )]);
    let mut history = PressHistory::new();
    let at = Point::new(120.0, 25.0);
    press(
        &mut history,
        &named,
        &path(&named, Role::TextBox, "Title"),
        at,
    );
    let field = path(&unnamed, Role::TextBox, "");
    let error =
        place_press(&history, &unnamed, &field, Button::Left, Logical(at), false).unwrap_err();
    assert!(matches!(
        &error,
        ClickRefused::WouldMerge {
            frame: Frame::Window,
            reason: MergeReason::PositionMatters,
            ..
        }
    ));
    let message = error.to_string();
    assert!(
        message.contains("An earlier press in this test was at 120,25, less than 6 px away"),
        "{message}"
    );
    assert!(message.contains("icedwright does not move presses in a text box"));
    assert!(message.contains("To focus the field, use focus()."));
}

#[test]
fn adjacent_unannotated_nodes_are_kept_apart() {
    let t = tree(vec![container(
        rect(0.0, 0.0, 400.0, 300.0),
        vec![
            RawNode::new(RawCall::Container, rect(100.0, 100.0, 50.0, 30.0)),
            RawNode::new(RawCall::Container, rect(150.0, 100.0, 50.0, 30.0)),
        ],
    )]);
    let second = t
        .iter()
        .find(|n| n.bounds == rect(150.0, 100.0, 50.0, 30.0))
        .unwrap()
        .path
        .clone();
    let first = t
        .iter()
        .find(|n| n.bounds == rect(100.0, 100.0, 50.0, 30.0))
        .unwrap()
        .path
        .clone();
    let mut history = PressHistory::new();
    press(&mut history, &t, &first, Point::new(148.0, 115.0));
    let placed = place_press(
        &history,
        &t,
        &second,
        Button::Left,
        Logical(Point::new(152.0, 115.0)),
        false,
    )
    .unwrap();
    assert_eq!(placed.point, Logical(Point::new(154.0, 115.0)));
}

#[test]
fn a_text_editor_that_moved_is_refused_by_its_own_offset() {
    let editor = |y: f32| {
        annotated_with(Role::TextBox, "Body", rect(50.0, y, 400.0, 200.0), |a| {
            a.states
                .push((icedwright_types::StateName::Multiline, true.into()));
        })
    };
    let before = tree(vec![editor(80.0)]);
    let after = tree(vec![
        annotated(Role::Alert, "Unsaved changes", rect(0.0, 0.0, 800.0, 20.0)),
        editor(100.0),
    ]);
    let mut history = PressHistory::new();
    press(
        &mut history,
        &before,
        &path(&before, Role::TextBox, "Body"),
        Point::new(100.0, 100.0),
    );
    let body = path(&after, Role::TextBox, "Body");
    let error = place_press(
        &history,
        &after,
        &body,
        Button::Left,
        Logical(Point::new(100.0, 120.0)),
        false,
    )
    .unwrap_err();
    assert!(
        matches!(
            error,
            ClickRefused::WouldMerge {
                frame: Frame::NodeOffset,
                ..
            }
        ),
        "{error:?}"
    );
}

#[test]
fn selectable_text_with_geometry_is_refused() {
    let t = tree(vec![annotated_with(
        Role::Text,
        "Dig the beds.",
        rect(10.0, 10.0, 300.0, 20.0),
        |a| {
            a.carets = vec![(0, Point::new(10.0, 10.0)), (3, Point::new(30.0, 10.0))];
        },
    )]);
    let node = path(&t, Role::Text, "Dig the beds.");
    let mut history = PressHistory::new();
    let at = Point::new(20.0, 20.0);
    press(&mut history, &t, &node, at);
    let error = place_press(&history, &t, &node, Button::Left, Logical(at), false).unwrap_err();
    assert!(matches!(
        error,
        ClickRefused::WouldMerge {
            reason: MergeReason::PositionMatters,
            ..
        }
    ));
}

#[test]
fn a_fixed_position_is_refused_rather_than_moved() {
    let t = tree(vec![annotated(
        Role::Button,
        "Save",
        rect(100.0, 100.0, 80.0, 40.0),
    )]);
    let save = path(&t, Role::Button, "Save");
    let mut history = PressHistory::new();
    let at = Point::new(110.0, 110.0);
    press(&mut history, &t, &save, at);
    let error = place_press(&history, &t, &save, Button::Left, Logical(at), true).unwrap_err();
    assert!(matches!(
        error,
        ClickRefused::WouldMerge {
            reason: MergeReason::FixedPosition,
            ..
        }
    ));
}

#[test]
fn a_target_with_no_free_point_is_refused() {
    let t = tree(vec![annotated(
        Role::Button,
        "Tiny",
        rect(100.0, 100.0, 4.0, 4.0),
    )]);
    let tiny = path(&t, Role::Button, "Tiny");
    let mut history = PressHistory::new();
    let at = Point::new(102.0, 102.0);
    press(&mut history, &t, &tiny, at);
    let error = place_press(&history, &t, &tiny, Button::Left, Logical(at), false).unwrap_err();
    assert!(matches!(
        error,
        ClickRefused::WouldMerge {
            reason: MergeReason::NoFreePoint {
                presses: 1,
                width: 4,
                height: 4,
            },
            ..
        }
    ));
}

/// Every press stays live, so a 24 px icon button runs out of room after a fixed number of
/// clicks, the same on every run, and the refusal names that budget and a way on.
#[test]
fn repeated_clicks_on_a_24_px_button_run_out_at_a_fixed_count_with_a_precise_refusal() {
    let t = tree(vec![annotated(
        Role::Button,
        "Add",
        rect(100.0, 100.0, 24.0, 24.0),
    )]);
    let add = path(&t, Role::Button, "Add");
    let centre = Logical(Point::new(112.0, 112.0));
    let run = || {
        let mut history = PressHistory::new();
        loop {
            match place_press(&history, &t, &add, Button::Left, centre, false) {
                Ok(placement) => history.record(RecordedPress::at(
                    &t,
                    WINDOW,
                    Button::Left,
                    placement.point.0,
                )),
                Err(error) => return (history.presses().len(), error),
            }
        }
    };
    let (sent, error) = run();
    assert_eq!(run().0, sent);
    assert_eq!(sent, 13, "presses fitted");
    assert!(matches!(
        error,
        ClickRefused::WouldMerge {
            reason: MergeReason::NoFreePoint {
                presses,
                width: 24,
                height: 24,
            },
            ..
        } if presses == sent
    ));
    let message = error.to_string();
    assert!(
        message.contains(&format!("already sent {sent} presses")),
        "{message}"
    );
    assert!(message.contains("24x24 px"), "{message}");
    assert!(
        message.contains("split these clicks across tests"),
        "{message}"
    );
}

/// Two same-sized buttons share their room: presses on one are kept 6 px from presses at
/// the same offset on the other, since a widget that moved could have taken both.
#[test]
fn a_press_on_one_button_still_counts_for_another_of_the_same_size() {
    let t = tree(vec![
        annotated(Role::Button, "One", rect(100.0, 100.0, 24.0, 24.0)),
        annotated(Role::Button, "Two", rect(200.0, 100.0, 24.0, 24.0)),
    ]);
    let one = path(&t, Role::Button, "One");
    let two = path(&t, Role::Button, "Two");
    let mut history = PressHistory::new();
    press(&mut history, &t, &one, Point::new(112.0, 112.0));
    let placed = place_press(
        &history,
        &t,
        &two,
        Button::Left,
        Logical(Point::new(212.0, 112.0)),
        false,
    )
    .unwrap();
    assert!(placed.nudged_from.is_some());
}

#[test]
fn multi_clicks_need_a_probe_clock() {
    let inferred = tree(vec![RawNode::new(
        RawCall::TextInput {
            text: "Title".to_owned(),
        },
        rect(10.0, 10.0, 200.0, 30.0),
    )]);
    let input = inferred
        .iter()
        .find(|n| n.role == Role::TextBox)
        .unwrap()
        .path
        .clone();
    let error = multi_click_allowed(&inferred, &input).unwrap_err();
    assert!(matches!(
        &error,
        ClickRefused::RealClockClickCount {
            counter: RealCounter::TextInput,
            ..
        }
    ));
    let message = error.to_string();
    assert!(message.contains("This target is an iced text_input, which counts clicks that way."));
    assert!(message.contains("select_text_range(..)"));

    let undeclared = tree(vec![annotated(
        Role::ListItem,
        "Row",
        rect(10.0, 10.0, 200.0, 30.0),
    )]);
    assert!(matches!(
        multi_click_allowed(&undeclared, &path(&undeclared, Role::ListItem, "Row")),
        Err(ClickRefused::RealClockClickCount {
            counter: RealCounter::Undeclared(Role::ListItem),
            ..
        })
    ));

    let clock = |value: &str| {
        let value = value.to_owned();
        move |a: &mut icedwright_protocol::RawAnnotation| {
            a.props.insert(ClickClock::PROP.to_owned(), value);
        }
    };
    let declared = tree(vec![annotated_with(
        Role::Text,
        "Words",
        rect(10.0, 10.0, 200.0, 30.0),
        clock("probe"),
    )]);
    assert!(multi_click_allowed(&declared, &path(&declared, Role::Text, "Words")).is_ok());

    let inside_mouse_area = tree(vec![
        annotated_with(
            Role::Group,
            "Area",
            rect(0.0, 0.0, 400.0, 100.0),
            clock("iced"),
        )
        .with_children(vec![annotated_with(
            Role::Text,
            "Words",
            rect(10.0, 10.0, 200.0, 30.0),
            clock("probe"),
        )]),
    ]);
    assert!(matches!(
        multi_click_allowed(
            &inside_mouse_area,
            &path(&inside_mouse_area, Role::Text, "Words")
        ),
        Err(ClickRefused::RealClockClickCount {
            counter: RealCounter::DeclaredIced(_),
            ..
        })
    ));
}

/// Feeds the placed points to iced's own click counter, at the frame a window-coordinate
/// widget compares them in, so the rule is checked against `click.rs` rather than a copy.
fn iced_sees_single_clicks(points: &[Point]) -> bool {
    let mut previous: Option<Click> = None;
    points.iter().all(|point| {
        let click = Click::new((*point).into(), Button::Left, previous);
        previous = Some(click);
        click.kind() == Kind::Single
    })
}

#[test]
fn iced_counts_every_placed_press_as_a_single_click() {
    let t = tree(vec![annotated(
        Role::Button,
        "Save",
        rect(100.0, 100.0, 80.0, 40.0),
    )]);
    let save = path(&t, Role::Button, "Save");
    let mut history = PressHistory::new();
    let points: Vec<Point> = (0..10)
        .map(|_| press(&mut history, &t, &save, Point::new(140.0, 120.0)))
        .collect();
    assert!(iced_sees_single_clicks(&points));
}

proptest! {
    #![proptest_config(seeded("placed_presses_are_6_px_apart_and_single_clicks"))]

    #[test]
    fn placed_presses_are_6_px_apart_and_single_clicks(
        aims in proptest::collection::vec((0.0f32..80.0, 0.0f32..40.0), 1..12)
    ) {
        let t = tree(vec![annotated(Role::Button, "Save", rect(100.0, 100.0, 80.0, 40.0))]);
        let save = path(&t, Role::Button, "Save");
        let mut history = PressHistory::new();
        let mut points = Vec::new();
        for (x, y) in aims {
            let wanted = Logical(Point::new(100.0 + x, 100.0 + y));
            let Ok(placed) = place_press(&history, &t, &save, Button::Left, wanted, false) else {
                continue;
            };
            history.record(RecordedPress::at(&t, WINDOW, Button::Left, placed.point.0));
            points.push(placed.point.0);
        }
        for (i, a) in points.iter().enumerate() {
            for b in points.iter().skip(i + 1) {
                prop_assert!(a.distance(*b) >= 6.0, "{a:?} and {b:?}");
            }
        }
        prop_assert!(iced_sees_single_clicks(&points));
    }
}
