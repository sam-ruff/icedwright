//! WCAG 2.2 criterion 2.5.8, Target Size (Minimum), applied literally.

use icedwright_check::actionability::visible_part;
use icedwright_semantics::{Node, SemanticTree};
use icedwright_types::{Point, Rect, Role};

use super::{controls, describe, disabled, is_text, related};
use crate::finding::{Finding, Measurement};
use crate::rule::Rule;

const MINIMUM: f32 = 24.0;
const RADIUS: f32 = MINIMUM / 2.0;

fn undersized(rect: Rect) -> bool {
    rect.width < MINIMUM || rect.height < MINIMUM
}

/// The distance from a point to the nearest point of a rectangle, zero inside it.
fn distance_to(point: Point, rect: Rect) -> f32 {
    // `f32::clamp` panics on a negative size or NaN bounds.
    let x = point.x.max(rect.x).min(rect.x + rect.width);
    let y = point.y.max(rect.y).min(rect.y + rect.height);
    point.distance(Point::new(x, y))
}

/// A link inside a run of text, which the criterion exempts.
fn inline_link(tree: &SemanticTree, node: &Node) -> bool {
    node.role == Role::Link
        && tree
            .ancestors(node.id)
            .filter_map(|id| tree.get(id))
            .find(|n| !n.ignored)
            .is_some_and(|parent| is_text(parent.role))
}

/// Targets a person can press: interactive, visible and enabled.
fn targets(tree: &SemanticTree) -> Vec<(&Node, Rect)> {
    controls(tree)
        .filter(|node| !disabled(tree, node) && !node.states.inert)
        .filter(|node| visible_part(node).is_some())
        .map(|node| (node, node.bounds))
        .collect()
}

/// Under 24 by 24 passes when a 24-pixel circle centred on the target intersects no other
/// target and no other undersized target's circle.
pub(super) fn target_size(tree: &SemanticTree) -> Vec<Finding> {
    let targets = targets(tree);
    let mut findings = Vec::new();
    for (node, rect) in &targets {
        if !undersized(*rect) || inline_link(tree, node) {
            continue;
        }
        let centre = rect.center();
        let others = targets
            .iter()
            .filter(|(other, _)| other.window == node.window && !related(tree, node.id, other.id));
        let crowded = others
            .clone()
            .find(|(_, other)| distance_to(centre, *other) < RADIUS);
        let circles = others
            .filter(|(_, other)| undersized(*other))
            .find(|(_, other)| centre.distance(other.center()) < MINIMUM);
        let Some((neighbour, _)) = crowded.or(circles) else {
            continue;
        };
        let message = format!(
            "{} is {}x{}, under {MINIMUM}x{MINIMUM}, and too close to {} for the spacing exception",
            describe(node),
            rect.width,
            rect.height,
            describe(neighbour)
        );
        findings.push(
            Finding::new(Rule::TargetSize, tree, node, message).measured(Measurement::Size {
                width: rect.width,
                height: rect.height,
            }),
        );
    }
    findings
}

#[cfg(test)]
mod tests {
    use super::*;
    use icedwright_types::Size;

    #[test]
    fn distance_to_a_malformed_rectangle_does_not_panic() {
        let point = Point::new(5.0, 5.0);
        let negative = Rect::new(Point::new(10.0, 0.0), Size::new(-4.0, 10.0));
        assert!(distance_to(point, negative).is_finite());
        let nan = Rect::new(Point::new(f32::NAN, 0.0), Size::new(1.0, 1.0));
        let _ = distance_to(point, nan);
        let plain = Rect::new(Point::new(10.0, 0.0), Size::new(4.0, 10.0));
        assert_eq!(distance_to(point, plain), 5.0);
    }
}
