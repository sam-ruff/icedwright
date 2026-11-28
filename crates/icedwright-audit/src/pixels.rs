//! Reading colours out of a frame: WCAG luminance and contrast, and the colours inside a
//! region.

use std::collections::BTreeMap;

use icedwright_check::Rgba;
use icedwright_types::{Frame, Rect};

/// Relative luminance from linearised sRGB, with the 0.04045 threshold WCAG 2.2 uses.
#[must_use]
pub fn relative_luminance(colour: Rgba) -> f32 {
    let linear = |channel: u8| {
        let c = f32::from(channel) / 255.0;
        if c <= 0.040_45 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    let [r, g, b, _] = colour.0;
    0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b)
}

/// The WCAG contrast ratio `(L1 + 0.05) / (L2 + 0.05)`, from 1 to 21, either way round.
#[must_use]
pub fn contrast_ratio(first: Rgba, second: Rgba) -> f32 {
    let a = relative_luminance(first);
    let b = relative_luminance(second);
    let (light, dark) = if a >= b { (a, b) } else { (b, a) };
    (light + 0.05) / (dark + 0.05)
}

/// A rectangle of whole physical pixels inside a frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PixelBox {
    pub left: u32,
    pub top: u32,
    pub right: u32,
    pub bottom: u32,
}

impl PixelBox {
    /// A logical rectangle widened to whole physical pixels and clipped to the frame.
    pub fn new(frame: &Frame, rect: Rect) -> Option<PixelBox> {
        let finite = [rect.x, rect.y, rect.width, rect.height]
            .iter()
            .all(|value| value.is_finite());
        if !finite || rect.width <= 0.0 || rect.height <= 0.0 {
            return None;
        }
        let scale = frame.scale().get();
        let size = frame.size().get();
        let clip = |value: f32, limit: u32| value.clamp(0.0, limit as f32) as u32;
        let pixels = PixelBox {
            left: clip((rect.x * scale).floor(), size.width),
            top: clip((rect.y * scale).floor(), size.height),
            right: clip(((rect.x + rect.width) * scale).ceil(), size.width),
            bottom: clip(((rect.y + rect.height) * scale).ceil(), size.height),
        };
        (pixels.right > pixels.left && pixels.bottom > pixels.top).then_some(pixels)
    }

    pub fn contains(&self, x: u32, y: u32) -> bool {
        (self.left..self.right).contains(&x) && (self.top..self.bottom).contains(&y)
    }

    /// Every pixel inside, row by row.
    pub fn pixels<'f>(&self, frame: &'f Frame) -> impl Iterator<Item = Rgba> + 'f {
        let this = *self;
        (this.top..this.bottom).flat_map(move |y| {
            (this.left..this.right).filter_map(move |x| frame.pixel(x, y).map(Rgba))
        })
    }

    /// Every pixel inside `self` and outside `inner`.
    pub fn ring<'f>(&self, frame: &'f Frame, inner: PixelBox) -> impl Iterator<Item = Rgba> + 'f {
        let this = *self;
        (this.top..this.bottom).flat_map(move |y| {
            (this.left..this.right)
                .filter(move |x| !inner.contains(*x, y))
                .filter_map(move |x| frame.pixel(x, y).map(Rgba))
        })
    }
}

/// The most frequent colour and the share of pixels it covers. Ties go to the smaller
/// colour value, so the answer never depends on scan order.
pub(crate) fn dominant(pixels: impl Iterator<Item = Rgba>) -> Option<(Rgba, f32)> {
    let mut counts: BTreeMap<Rgba, u32> = BTreeMap::new();
    let mut total = 0_u32;
    for pixel in pixels {
        *counts.entry(pixel).or_default() += 1;
        total += 1;
    }
    let (colour, count) = counts.into_iter().fold(
        None,
        |best: Option<(Rgba, u32)>, (colour, count)| match best {
            Some((_, top)) if top >= count => best,
            _ => Some((colour, count)),
        },
    )?;
    Some((colour, count as f32 / total as f32))
}
