use icedwright_types::{Role, Size, Vector};

use super::{annotated, container, path, rect, scrollable, tree};
use crate::scroll::{ScrollAlign, scroll_into_view};

fn list(row_y: f32, row_height: f32, translation: f32) -> icedwright_semantics::SemanticTree {
    tree(vec![scrollable(
        rect(0.0, 0.0, 400.0, 300.0),
        Size::new(400.0, 1000.0),
        Vector::new(0.0, translation),
        3,
        vec![annotated(
            Role::ListItem,
            "Row",
            rect(0.0, row_y, 400.0, row_height),
        )],
    )])
}

fn steps(
    t: &icedwright_semantics::SemanticTree,
    align: ScrollAlign,
) -> Vec<crate::scroll::ScrollStep> {
    let row = t.node_at(&path(t, Role::ListItem, "Row")).unwrap();
    scroll_into_view(row, align)
}

#[test]
fn a_node_in_view_needs_no_scroll() {
    assert!(steps(&list(100.0, 40.0, 0.0), ScrollAlign::Nearest).is_empty());
}

#[test]
fn nearest_alignment_moves_the_least() {
    let below = steps(&list(500.0, 40.0, 0.0), ScrollAlign::Nearest);
    assert_eq!(below.len(), 1);
    assert_eq!(below[0].ordinal, 3);
    assert_eq!(below[0].offset, Vector::new(0.0, 240.0));
    // Scrolled past it: back up to its top.
    let above = steps(&list(100.0, 40.0, 400.0), ScrollAlign::Nearest);
    assert_eq!(above[0].offset, Vector::new(0.0, 100.0));
}

#[test]
fn centred_alignment_puts_the_centre_in_the_middle() {
    let centred = steps(&list(500.0, 40.0, 0.0), ScrollAlign::Center);
    assert_eq!(centred[0].offset, Vector::new(0.0, 370.0));
}

#[test]
fn offsets_are_clamped_to_the_content() {
    let last = steps(&list(980.0, 20.0, 0.0), ScrollAlign::Center);
    assert_eq!(last[0].offset, Vector::new(0.0, 700.0));
}

#[test]
fn a_target_larger_than_the_viewport_aligns_its_start() {
    let tall = steps(&list(400.0, 500.0, 0.0), ScrollAlign::Nearest);
    assert_eq!(tall[0].offset, Vector::new(0.0, 400.0));
}

#[test]
fn end_anchored_offsets_measure_from_the_far_side() {
    let below = steps(&list(500.0, 40.0, 0.0), ScrollAlign::Nearest);
    // 1000 of content, 300 of viewport, 240 from the start.
    assert_eq!(below[0].end_anchored(), Vector::new(0.0, 460.0));
    assert_eq!(below[0].content, Size::new(400.0, 1000.0));
    assert_eq!(below[0].viewport, Size::new(400.0, 300.0));
}

#[test]
fn nested_scrollables_scroll_innermost_first() {
    let inner = scrollable(
        rect(0.0, 500.0, 400.0, 200.0),
        Size::new(400.0, 1000.0),
        Vector::ZERO,
        1,
        vec![annotated(
            Role::ListItem,
            "Row",
            rect(0.0, 900.0, 400.0, 40.0),
        )],
    );
    let outer = scrollable(
        rect(0.0, 0.0, 400.0, 300.0),
        Size::new(400.0, 2000.0),
        Vector::ZERO,
        0,
        vec![container(rect(0.0, 500.0, 400.0, 200.0), vec![inner])],
    );
    let t = tree(vec![outer]);
    let found = steps(&t, ScrollAlign::Nearest);
    assert_eq!(found.len(), 2, "{found:?}");
    assert_eq!(found[0].ordinal, 1);
    // Row bottom 940 in the inner viewport ending at 700.
    assert_eq!(found[0].offset, Vector::new(0.0, 240.0));
    assert_eq!(found[1].ordinal, 0);
    // The row now spans 660 to 700, and the outer viewport ends at 300.
    assert_eq!(found[1].offset, Vector::new(0.0, 400.0));
}
