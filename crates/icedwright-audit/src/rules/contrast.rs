//! Contrast measured from the frame, because iced reports no colours.

use icedwright_check::Rgba;
use icedwright_check::actionability::visible_part;
use icedwright_semantics::{Node, SemanticTree};
use icedwright_types::{Frame, Point, Rect, Role, Size};

use super::{controls, describe, disabled, is_text};
use crate::finding::{Finding, Measurement};
use crate::input::AuditInput;
use crate::pixels::{PixelBox, contrast_ratio, dominant};
use crate::rule::Rule;

/// The least share of a region the background colour must cover to be called one colour.
const BACKGROUND_SHARE: f32 = 0.4;
/// Text at least this size in logical pixels is large.
const LARGE_TEXT: f32 = 24.0;
const TEXT_RATIO: f32 = 4.5;
const LARGE_TEXT_RATIO: f32 = 3.0;
const CONTROL_RATIO: f32 = 3.0;
/// How far around a control its surroundings are sampled, in logical pixels.
const SURROUNDINGS: f32 = 3.0;
/// The width of a control's boundary band, in logical pixels.
const BOUNDARY: f32 = 1.0;

/// What the frame shows inside a text node's bounds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum TextReading {
    /// One background colour and the pixel that contrasts most with it.
    Measured {
        ratio: f32,
        foreground: Rgba,
        background: Rgba,
    },
    /// No colour covers enough of the region to be its background.
    Indeterminate { share: f32, colour: Rgba },
}

pub(crate) fn read_text(frame: &Frame, region: Rect) -> Option<TextReading> {
    let pixels = PixelBox::new(frame, region)?;
    let (background, share) = dominant(pixels.pixels(frame))?;
    if share < BACKGROUND_SHARE {
        return Some(TextReading::Indeterminate {
            share,
            colour: background,
        });
    }
    let mut foreground = background;
    let mut best = 1.0_f32;
    for pixel in pixels.pixels(frame) {
        let ratio = contrast_ratio(pixel, background);
        if ratio > best {
            best = ratio;
            foreground = pixel;
        }
    }
    Some(TextReading::Measured {
        ratio: best,
        foreground,
        background,
    })
}

/// The text size from the node or the nearest ancestor that reports one.
fn text_size(tree: &SemanticTree, node: &Node) -> Option<f32> {
    node.text_size.or_else(|| {
        tree.ancestors(node.id)
            .filter_map(|id| tree.get(id))
            .find_map(|n| n.text_size)
    })
}

/// Text contrast, or with `indeterminate` the text whose background is not one colour.
pub(super) fn text(input: &AuditInput<'_>, indeterminate: bool) -> Vec<Finding> {
    let tree = input.tree();
    let mut findings = Vec::new();
    for node in tree.iter() {
        if !is_text(node.role) || node.states.hidden || tree.text_content(node.id).trim().is_empty()
        {
            continue;
        }
        let (Some(region), Some(frame)) = (visible_part(node), input.window_frame(node.window))
        else {
            continue;
        };
        if disabled(tree, node) {
            continue;
        }
        let Some(reading) = read_text(frame, region) else {
            continue;
        };
        let scale = frame.scale();
        match (reading, indeterminate) {
            (TextReading::Indeterminate { share, colour }, true) => {
                let message = format!(
                    "{} sits on a background with no single colour, such as an image or gradient; check its contrast by eye",
                    describe(node)
                );
                findings.push(
                    Finding::new(Rule::ContrastIndeterminate, tree, node, message).measured(
                        Measurement::Background {
                            share,
                            colour,
                            scale,
                        },
                    ),
                );
            }
            (
                TextReading::Measured {
                    ratio,
                    foreground,
                    background,
                },
                false,
            ) => {
                let size = text_size(tree, node);
                let large = size.is_some_and(|s| s >= LARGE_TEXT);
                let required = if large { LARGE_TEXT_RATIO } else { TEXT_RATIO };
                if ratio >= required {
                    continue;
                }
                let kind = match size {
                    Some(size) if large => format!("large text ({size}px)"),
                    Some(size) => format!("text at {size}px"),
                    None => "text of unknown size, held to the normal-text ratio,".to_owned(),
                };
                let message = format!(
                    "{} is {kind} with a contrast of {ratio:.2}:1, below {required}:1",
                    describe(node)
                );
                findings.push(
                    Finding::new(Rule::TextContrast, tree, node, message).measured(
                        Measurement::Contrast {
                            ratio,
                            required,
                            foreground,
                            background,
                            scale,
                        },
                    ),
                );
            }
            _ => {}
        }
    }
    findings
}

/// Roles whose look is their text, so 1.4.3 covers them rather than 1.4.11.
const TEXT_LIKE: &[Role] = &[
    Role::Link,
    Role::ListItem,
    Role::TreeItem,
    Role::Row,
    Role::Cell,
    Role::ColumnHeader,
    Role::ListOption,
    Role::MenuItem,
    Role::MenuItemCheckBox,
    Role::MenuItemRadio,
];

fn grow(rect: Rect, by: f32) -> Rect {
    Rect::new(
        Point::new(rect.x - by, rect.y - by),
        Size::new(rect.width + 2.0 * by, rect.height + 2.0 * by),
    )
}

/// The control's fill or boundary, whichever contrasts more with its surroundings, or `None`
/// when there are no surroundings to compare with.
pub(crate) fn read_control(frame: &Frame, bounds: Rect) -> Option<(f32, Rgba, Rgba)> {
    let inner = PixelBox::new(frame, bounds)?;
    let outer = PixelBox::new(frame, grow(bounds, SURROUNDINGS))?;
    let (surroundings, _) = dominant(outer.ring(frame, inner))?;
    let (fill, _) = dominant(inner.pixels(frame))?;
    let core = PixelBox::new(frame, grow(bounds, -BOUNDARY));
    let boundary = match core {
        Some(core) => dominant(inner.ring(frame, core)).map(|(colour, _)| colour),
        None => Some(fill),
    };
    let candidates = [Some(fill), boundary];
    candidates
        .into_iter()
        .flatten()
        .map(|colour| (contrast_ratio(colour, surroundings), colour))
        .fold(
            None,
            |best: Option<(f32, Rgba)>, (ratio, colour)| match best {
                Some((top, _)) if top >= ratio => best,
                _ => Some((ratio, colour)),
            },
        )
        .map(|(ratio, colour)| (ratio, colour, surroundings))
}

pub(super) fn controls_contrast(input: &AuditInput<'_>) -> Vec<Finding> {
    let tree = input.tree();
    let mut findings = Vec::new();
    for node in controls(tree) {
        if TEXT_LIKE.contains(&node.role) || disabled(tree, node) {
            continue;
        }
        let (Some(region), Some(frame)) = (visible_part(node), input.window_frame(node.window))
        else {
            continue;
        };
        let Some((ratio, foreground, background)) = read_control(frame, region) else {
            continue;
        };
        if ratio >= CONTROL_RATIO {
            continue;
        }
        let message = format!(
            "{} has neither a fill nor a boundary that stands out from its surroundings: {ratio:.2}:1, below {CONTROL_RATIO}:1",
            describe(node)
        );
        findings.push(
            Finding::new(Rule::ControlContrast, tree, node, message).measured(
                Measurement::Contrast {
                    ratio,
                    required: CONTROL_RATIO,
                    foreground,
                    background,
                    scale: frame.scale(),
                },
            ),
        );
    }
    findings
}
