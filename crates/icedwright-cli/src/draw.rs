//! The marks `trace step --frame action` draws on a frame: an outline around what the step
//! acted on and a cross at the point it pressed, as studio's Action tab shows them.

use icedwright_insight::InsightError;
use icedwright_insight::frame::Rgba;
use icedwright_trace::Png;
use icedwright_types::units::{Physical, ScaleFactor};
use icedwright_types::{Frame, Point, Rect, Size};

use crate::error::CliError;

/// The outline's colour, an opaque magenta that no app's theme is likely to use.
pub const OUTLINE: [u8; 4] = [236, 0, 140, 255];

/// The cross's colour, an orange that shows on the blues and greys apps use for controls.
pub const CROSS: [u8; 4] = [255, 110, 0, 255];

/// The outline's and the cross's width, in logical pixels.
const STROKE: f32 = 2.0;

/// How far each arm of the cross reaches from its point, in logical pixels.
const ARM: f32 = 8.0;

fn put(rgba: &mut Rgba, x: i64, y: i64, colour: [u8; 4]) {
    let (Ok(x), Ok(y)) = (u32::try_from(x), u32::try_from(y)) else {
        return;
    };
    if x >= rgba.width || y >= rgba.height {
        return;
    }
    let Some(index) = usize::try_from(u64::from(y) * u64::from(rgba.width) + u64::from(x))
        .ok()
        .and_then(|i| i.checked_mul(4))
    else {
        return;
    };
    if let Some(pixel) = rgba.pixels.get_mut(index..index + 4) {
        pixel.copy_from_slice(&colour);
    }
}

fn fill(rgba: &mut Rgba, x: (i64, i64), y: (i64, i64), colour: [u8; 4]) {
    for py in y.0..y.1 {
        for px in x.0..x.1 {
            put(rgba, px, py, colour);
        }
    }
}

fn physical(value: f32, scale: f32) -> i64 {
    (value * scale).round() as i64
}

/// Draws `outline` and a cross at `point`, both in logical pixels, onto `rgba` drawn at
/// `scale`. The outline lies inside the rectangle, so its top-left pixel is the rectangle's.
pub fn mark(rgba: &mut Rgba, scale: f32, outline: Option<Rect>, point: Option<Point>) {
    let stroke = physical(STROKE, scale).max(1);
    if let Some(rect) = outline {
        let (left, top) = (physical(rect.x, scale), physical(rect.y, scale));
        let right = physical(rect.x + rect.width, scale);
        let bottom = physical(rect.y + rect.height, scale);
        fill(rgba, (left, right), (top, top + stroke), OUTLINE);
        fill(rgba, (left, right), (bottom - stroke, bottom), OUTLINE);
        fill(rgba, (left, left + stroke), (top, bottom), OUTLINE);
        fill(rgba, (right - stroke, right), (top, bottom), OUTLINE);
    }
    if let Some(point) = point {
        let (x, y) = (physical(point.x, scale), physical(point.y, scale));
        let arm = physical(ARM, scale);
        let half = stroke / 2;
        fill(
            rgba,
            (x - arm, x + arm + 1),
            (y - half, y - half + stroke),
            CROSS,
        );
        fill(
            rgba,
            (x - half, x - half + stroke),
            (y - arm, y + arm + 1),
            CROSS,
        );
    }
}

/// `rgba` as PNG bytes, recorded at `scale`.
pub fn encode(rgba: Rgba, scale: f32) -> Result<Vec<u8>, CliError> {
    let bad = |reason: String| CliError::Insight(InsightError::Trace(reason));
    let scale = ScaleFactor::new(scale).map_err(|e| bad(e.to_string()))?;
    let size = Physical::new(Size::new(rgba.width, rgba.height));
    let frame = Frame::new(rgba.pixels, size, scale).map_err(|e| bad(e.to_string()))?;
    Ok(Png::encode(&frame)
        .map_err(InsightError::from)?
        .into_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn blank() -> Rgba {
        Rgba {
            width: 40,
            height: 20,
            pixels: vec![0; 4 * 40 * 20],
        }
    }

    fn at(rgba: &Rgba, x: usize, y: usize) -> [u8; 4] {
        let i = (y * 40 + x) * 4;
        [
            rgba.pixels[i],
            rgba.pixels[i + 1],
            rgba.pixels[i + 2],
            rgba.pixels[i + 3],
        ]
    }

    #[test]
    fn the_outline_follows_the_rectangle_at_the_frame_scale() {
        let mut rgba = blank();
        mark(
            &mut rgba,
            2.0,
            Some(Rect::new(Point::new(1.0, 1.0), Size::new(16.0, 8.0))),
            None,
        );
        assert_eq!(at(&rgba, 2, 2), OUTLINE);
        assert_eq!(at(&rgba, 33, 17), OUTLINE);
        assert_eq!(at(&rgba, 20, 10), [0; 4], "inside is left alone");
        assert_eq!(at(&rgba, 1, 1), [0; 4], "outside is left alone");
        assert_eq!(at(&rgba, 36, 2), [0; 4], "outside is left alone");
    }

    #[test]
    fn a_cross_off_the_frame_draws_only_what_fits() {
        let mut rgba = blank();
        mark(&mut rgba, 1.0, None, Some(Point::new(0.0, 0.0)));
        assert_eq!(at(&rgba, 0, 0), CROSS);
        assert_eq!(at(&rgba, 8, 0), CROSS);
        assert_eq!(at(&rgba, 9, 5), [0; 4]);
    }

    #[test]
    fn a_marked_frame_encodes_as_a_png() -> Result<(), CliError> {
        let bytes = encode(blank(), 1.0)?;
        assert!(bytes.starts_with(b"\x89PNG"));
        Ok(())
    }
}
