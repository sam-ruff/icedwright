//! The pure half of visual snapshots: a perceptual pixel diff ported from pixelmatch, masks
//! over regions, and crops to a node's visible bounds.
//!
//! Everything here works on [`Frame`](icedwright_types::Frame)s, so the harness and the remote client compare
//! screenshots with the same code.

mod crop;
mod diff;
mod mask;
#[cfg(test)]
mod tests;

use core::fmt;

pub use crop::{Crop, CropError, crop_to_node};
pub use diff::{DiffError, DiffOptions, DiffResult, diff};
pub use mask::{Masked, PixelMask, mask};

/// One pixel's colour: red, green, blue and alpha.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub struct Rgba(pub [u8; 4]);

impl Rgba {
    /// The default mask colour, `#ff00ff`.
    pub const MASK: Rgba = Rgba([255, 0, 255, 255]);
    /// Changed pixels in a diff image.
    pub const CHANGED: Rgba = Rgba([255, 0, 0, 255]);
    /// Anti-aliased pixels in a diff image.
    pub const ANTI_ALIASED: Rgba = Rgba([255, 255, 0, 255]);
    /// Opaque white.
    pub const WHITE: Rgba = Rgba([255, 255, 255, 255]);
    /// Opaque black.
    pub const BLACK: Rgba = Rgba([0, 0, 0, 255]);

    /// An opaque colour.
    #[must_use]
    pub const fn rgb(red: u8, green: u8, blue: u8) -> Rgba {
        Rgba([red, green, blue, 255])
    }
}

/// `#rrggbb`, with the alpha appended when it is not opaque.
impl fmt::Display for Rgba {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [r, g, b, a] = self.0;
        write!(f, "#{r:02x}{g:02x}{b:02x}")?;
        if a != 255 {
            write!(f, "{a:02x}")?;
        }
        Ok(())
    }
}

/// A rectangle of whole physical pixels, `left..right` by `top..bottom`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PixelRect {
    pub left: u32,
    pub top: u32,
    pub right: u32,
    pub bottom: u32,
}

impl PixelRect {
    /// A logical rectangle widened to whole physical pixels, shifted by `origin` and clipped
    /// to `width` by `height`. `None` when it is not finite or covers no pixel.
    pub fn from_logical(
        rect: icedwright_types::Rect,
        scale: f32,
        origin: (u32, u32),
        width: u32,
        height: u32,
    ) -> Option<PixelRect> {
        let finite = [rect.x, rect.y, rect.width, rect.height]
            .iter()
            .all(|value| value.is_finite());
        if !finite || rect.width < 0.0 || rect.height < 0.0 {
            return None;
        }
        let edge = |value: f32, offset: u32, limit: u32| {
            (value - offset as f32).clamp(0.0, limit as f32) as u32
        };
        let left = edge((rect.x * scale).floor(), origin.0, width);
        let top = edge((rect.y * scale).floor(), origin.1, height);
        let right = edge(((rect.x + rect.width) * scale).ceil(), origin.0, width);
        let bottom = edge(((rect.y + rect.height) * scale).ceil(), origin.1, height);
        (right > left && bottom > top).then_some(PixelRect {
            left,
            top,
            right,
            bottom,
        })
    }
}
