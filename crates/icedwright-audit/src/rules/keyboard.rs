//! Keyboard rules, decided from what the harness recorded while walking the focus chain.

use icedwright_check::LayerCursors;
use icedwright_check::actionability::{Cover, obscured_by, visible_part};
use icedwright_semantics::{Kind, Node, NodeId, SemanticTree};
use icedwright_types::{Logical, Point, Rect, Role, Size};

use super::{controls, describe, disabled, interactive, overlap};
use crate::finding::{Finding, Measurement};
use crate::input::{AuditInput, FocusWalk};
use crate::pixels::PixelBox;
use crate::rule::Rule;

/// How closely a chain entry's bounds must cover a node's to be that node.
const SAME_NODE: f32 = 0.9;
/// How far around a focused node a focus ring may be drawn, in logical pixels.
const RING: f32 = 4.0;

/// Where iced's `focus_next` moves the focus among `count` focusables: from none to the
/// first, from each to the next, and from the last to none.
#[must_use]
pub const fn next_focus(count: usize, focused: Option<usize>) -> Option<usize> {
    match focused {
        _ if count == 0 => None,
        None => Some(0),
        Some(index) if index + 1 < count => Some(index + 1),
        Some(_) => None,
    }
}

/// How many `focus_next` steps walk the chain once round and back to the starting focus.
#[must_use]
pub const fn walk_length(count: usize) -> usize {
    count + 1
}

/// The node each chain entry focused, matched by bounds, in chain order. Entries that match
/// no node are left out.
#[must_use]
pub fn chain_nodes(tree: &SemanticTree, walk: &FocusWalk) -> Vec<NodeId> {
    walk.chain()
        .into_iter()
        .filter_map(|entry| node_at(tree, walk, entry.get()))
        .collect()
}

/// Whether `node` is in the window `walk` went through.
fn walked(walk: &FocusWalk, node: &Node) -> bool {
    walk.window.is_none_or(|window| node.window == window)
}

fn node_at(tree: &SemanticTree, walk: &FocusWalk, bounds: Rect) -> Option<NodeId> {
    tree.iter()
        .filter(|node| node.role != Role::Window && walked(walk, node))
        .map(|node| (node, overlap(node.bounds, bounds)))
        .filter(|(_, share)| *share > SAME_NODE)
        .max_by(|(a, share_a), (b, share_b)| {
            share_a
                .total_cmp(share_b)
                .then(interactive(a.role).cmp(&interactive(b.role)))
                .then(
                    tree.ancestors(a.id)
                        .count()
                        .cmp(&tree.ancestors(b.id).count()),
                )
                .then(b.id.cmp(&a.id))
        })
        .map(|(node, _)| node.id)
}

fn reachable_hint(node: &Node) -> &'static str {
    if node.role == Role::Button && !matches!(node.kind, Kind::Component(_)) {
        return "; an iced 0.14 button cannot take focus even when annotated, so use a focusable control such as iced-cube's, or allow this rule until upstream change `button-focus` lands";
    }
    ""
}

pub(super) fn reachable(input: &AuditInput<'_>) -> Vec<Finding> {
    let (tree, Some(walk)) = (input.tree(), input.walk()) else {
        return Vec::new();
    };
    let chain = walk.chain();
    controls(tree)
        .filter(|node| walked(walk, node) && !disabled(tree, node) && !node.states.inert)
        .filter(|node| {
            !chain
                .iter()
                .any(|entry| overlap(node.bounds, entry.get()) > SAME_NODE)
        })
        .map(|node| {
            let message = format!(
                "{} is not in the focus chain, so a keyboard cannot reach it{}",
                describe(node),
                reachable_hint(node)
            );
            Finding::new(Rule::KeyboardReachable, tree, node, message)
        })
        .collect()
}

pub(super) fn tab_moves_focus(input: &AuditInput<'_>) -> Vec<Finding> {
    let (tree, Some(walk), Some(press)) = (input.tree(), input.walk(), input.tab()) else {
        return Vec::new();
    };
    if walk.chain().is_empty() || press.before != press.after {
        return Vec::new();
    }
    let Some(window) = tree
        .roots()
        .iter()
        .filter_map(|id| tree.get(*id))
        .find(|root| walked(walk, root))
    else {
        return Vec::new();
    };
    let message = "pressing Tab did not move focus although the window has focusable widgets; iced 0.14 has no built-in Tab handling, so add a keyboard subscription that returns `iced::widget::operation::focus_next()`";
    vec![Finding::new(Rule::TabMovesFocus, tree, window, message)]
}

/// Whether `a` comes before `b` in reading order: by row, then left to right within a row.
fn reads_before(a: Rect, b: Rect) -> bool {
    let top = a.y.max(b.y);
    let bottom = (a.y + a.height).min(b.y + b.height);
    let same_row = bottom - top >= a.height.min(b.height) / 2.0;
    if same_row {
        return a.x < b.x;
    }
    a.y < b.y
}

pub(super) fn focus_order(input: &AuditInput<'_>) -> Vec<Finding> {
    let (tree, Some(walk)) = (input.tree(), input.walk()) else {
        return Vec::new();
    };
    let chain = chain_nodes(tree, walk);
    let mut findings = Vec::new();
    for pair in chain.windows(2) {
        let [from, to] = pair else {
            continue;
        };
        let (Some(from), Some(to)) = (tree.get(*from), tree.get(*to)) else {
            continue;
        };
        if from.parent != to.parent || !reads_before(to.bounds, from.bounds) {
            continue;
        }
        let message = format!(
            "focus moves from {} to {}, which reads before it in the same container",
            describe(from),
            describe(to)
        );
        findings.push(Finding::new(Rule::FocusOrder, tree, to, message));
    }
    findings
}

fn grow(rect: Rect, by: f32) -> Rect {
    Rect::new(
        Point::new(rect.x - by, rect.y - by),
        Size::new(rect.width + 2.0 * by, rect.height + 2.0 * by),
    )
}

/// Pixels that differ between two frames inside a region, or `None` when the frames cannot be
/// compared.
pub(crate) fn changed_pixels(
    before: &icedwright_types::Frame,
    after: &icedwright_types::Frame,
    region: Rect,
) -> Option<u32> {
    if before.size() != after.size() || before.scale() != after.scale() {
        return None;
    }
    let pixels = PixelBox::new(before, region)?;
    let mut changed = 0_u32;
    for y in pixels.top..pixels.bottom {
        for x in pixels.left..pixels.right {
            if before.pixel(x, y) != after.pixel(x, y) {
                changed += 1;
            }
        }
    }
    Some(changed)
}

pub(super) fn focus_visible(input: &AuditInput<'_>) -> Vec<Finding> {
    let (tree, Some(frames)) = (input.tree(), input.frames_around_focus()) else {
        return Vec::new();
    };
    let mut findings = Vec::new();
    for pair in frames {
        let Some(node) = tree.node_at(pair.node) else {
            continue;
        };
        let region = grow(node.bounds, RING);
        let Some(0) = changed_pixels(pair.before, pair.after, region) else {
            continue;
        };
        let message = format!(
            "focusing {} changes no pixels within {RING}px of it, so nobody can see where focus is",
            describe(node)
        );
        findings.push(
            Finding::new(Rule::FocusVisible, tree, node, message)
                .measured(Measurement::ChangedPixels { count: 0 }),
        );
    }
    findings
}

/// The centre and the corners of a rectangle, the corners pulled in by a pixel.
fn probe_points(rect: Rect) -> [Point; 5] {
    let inset = 1.0_f32.min(rect.width / 2.0).min(rect.height / 2.0);
    let (left, top) = (rect.x + inset, rect.y + inset);
    let (right, bottom) = (rect.x + rect.width - inset, rect.y + rect.height - inset);
    [
        rect.center(),
        Point::new(left, top),
        Point::new(right, top),
        Point::new(left, bottom),
        Point::new(right, bottom),
    ]
}

pub(super) fn not_obscured(input: &AuditInput<'_>) -> Vec<Finding> {
    let tree = input.tree();
    let none = LayerCursors::new();
    let cursors = input.layer_cursors().unwrap_or(&none);
    let mut findings = Vec::new();
    for node in tree.iter().filter(|n| n.states.focused == Some(true)) {
        let Some(visible) = visible_part(node) else {
            continue;
        };
        let covers: Vec<_> = probe_points(visible)
            .into_iter()
            .map(|point| obscured_by(tree, &node.path, Logical(point), cursors))
            .collect();
        let Some(Cover::Covered(by)) = covers.first() else {
            continue;
        };
        if !covers
            .iter()
            .all(|cover| matches!(cover, Cover::Covered(_)))
        {
            continue;
        }
        let message = format!(
            "{} has focus but is entirely covered by {by}",
            describe(node)
        );
        findings.push(Finding::new(Rule::FocusNotObscured, tree, node, message));
    }
    findings
}
