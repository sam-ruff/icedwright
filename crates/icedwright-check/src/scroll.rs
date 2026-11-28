//! The offsets that bring a node into view, one per enclosing scrollable, innermost first.
//!
//! The harness applies each with `scroll_to` on the scrollable with that ordinal. A
//! scrollable anchored to its end measures offsets from the far side, which the callback does
//! not say, so when the translation read back afterwards misses the target the harness applies
//! [`ScrollStep::end_anchored`] instead.

use icedwright_semantics::Node;
use icedwright_types::{Rect, Size, Vector};

/// Where the node ends up in each viewport.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ScrollAlign {
    /// The least movement that puts the node inside the viewport.
    #[default]
    Nearest,
    /// The node's centre at the viewport's centre, as far as the content allows.
    Center,
}

/// One `scroll_to` on one scrollable.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScrollStep {
    /// The scrollable's ordinal among scrollable callbacks.
    pub ordinal: u32,
    /// The absolute offset to scroll to, from the start of the content.
    pub offset: Vector,
    /// The content's size.
    pub content: Size,
    /// The viewport's size.
    pub viewport: Size,
}

impl ScrollStep {
    /// The same offset measured from the far side, for a scrollable anchored to its end.
    #[must_use]
    pub fn end_anchored(&self) -> Vector {
        Vector::new(
            (self.content.width - self.viewport.width - self.offset.x).max(0.0),
            (self.content.height - self.viewport.height - self.offset.y).max(0.0),
        )
    }
}

/// The steps that bring `node` inside every enclosing viewport, innermost first. Scrollables
/// that need no movement are left out, so a node already in view gives no steps.
#[must_use]
pub fn scroll_into_view(node: &Node, align: ScrollAlign) -> Vec<ScrollStep> {
    let mut bounds = node.bounds;
    let mut steps = Vec::new();
    for ancestor in node.scroll_ancestors.iter().rev() {
        let viewport = ancestor.bounds;
        let content = ancestor.content_bounds.size();
        let max = Vector::new(
            (content.width - viewport.width).max(0.0),
            (content.height - viewport.height).max(0.0),
        );
        let now = ancestor.translation;
        let wanted = Vector::new(
            axis(bounds.x, bounds.width, viewport.x, viewport.width, align),
            axis(bounds.y, bounds.height, viewport.y, viewport.height, align),
        );
        let offset = Vector::new(
            (now.x + wanted.x).clamp(0.0, max.x),
            (now.y + wanted.y).clamp(0.0, max.y),
        );
        let moved = offset - now;
        if moved == Vector::ZERO {
            continue;
        }
        bounds = shift(bounds, moved);
        steps.push(ScrollStep {
            ordinal: ancestor.ordinal,
            offset,
            content,
            viewport: viewport.size(),
        });
    }
    steps
}

/// How far to scroll on one axis. A target larger than the viewport aligns its start.
fn axis(start: f32, length: f32, view_start: f32, view_length: f32, align: ScrollAlign) -> f32 {
    let end = start + length;
    let view_end = view_start + view_length;
    match align {
        ScrollAlign::Center => (start + length / 2.0) - (view_start + view_length / 2.0),
        ScrollAlign::Nearest if length > view_length => start - view_start,
        ScrollAlign::Nearest if start < view_start => start - view_start,
        ScrollAlign::Nearest if end > view_end => end - view_end,
        ScrollAlign::Nearest => 0.0,
    }
}

fn shift(rect: Rect, by: Vector) -> Rect {
    Rect {
        x: rect.x - by.x,
        y: rect.y - by.y,
        ..rect
    }
}
