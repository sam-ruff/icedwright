//! The marks `trace step --frame action` draws on a frame: an outline around what the step
//! acted on and the press at the point it used, in the style studio's snapshot draws them
//! ([`icedwright_insight::marks`]).

use icedwright_insight::InsightError;
use icedwright_insight::frame::Rgba;
use icedwright_insight::marks::{
    DOT, DOT_EDGE, EDGE, OUTLINE_WIDTH, RED, RIPPLE, RIPPLE_EDGE, RIPPLE_FILL,
};
use icedwright_trace::Png;
use icedwright_types::units::{Physical, ScaleFactor};
use icedwright_types::{Frame, Point, Rect, Size};

use crate::error::CliError;

/// The outline's colour.
pub const OUTLINE: [u8; 4] = RED;

/// Lays `colour` over the pixel at `alpha`, 0 to 1.
fn blend(rgba: &mut Rgba, x: i64, y: i64, colour: [u8; 4], alpha: f32) {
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
    let Some(pixel) = rgba.pixels.get_mut(index..index + 4) else {
        return;
    };
    for (channel, value) in pixel.iter_mut().zip(colour).take(3) {
        let mixed = f32::from(*channel) * (1.0 - alpha) + f32::from(value) * alpha;
        *channel = mixed.round().clamp(0.0, 255.0) as u8;
    }
    if let Some(a) = pixel.get_mut(3) {
        *a = (*a).max((alpha * 255.0).round() as u8);
    }
}

fn fill(rgba: &mut Rgba, x: (i64, i64), y: (i64, i64), colour: [u8; 4]) {
    for py in y.0..y.1 {
        for px in x.0..x.1 {
            blend(rgba, px, py, colour, 1.0);
        }
    }
}

/// A disc of `radius` around `centre`, both in physical pixels: `inside` at `alpha` within
/// it and a ring of `edge` `width` wide at its rim.
fn disc(
    rgba: &mut Rgba,
    centre: (f32, f32),
    radius: f32,
    (inside, alpha): ([u8; 4], f32),
    (edge, width): ([u8; 4], f32),
) {
    let reach = radius.ceil() as i64 + 1;
    let (cx, cy) = (centre.0.round() as i64, centre.1.round() as i64);
    for py in cy - reach..=cy + reach {
        for px in cx - reach..=cx + reach {
            let dx = px as f32 + 0.5 - centre.0;
            let dy = py as f32 + 0.5 - centre.1;
            let distance = (dx * dx + dy * dy).sqrt();
            if distance > radius {
                continue;
            }
            if distance > radius - width {
                blend(rgba, px, py, edge, 1.0);
            } else if alpha > 0.0 {
                blend(rgba, px, py, inside, alpha);
            }
        }
    }
}

fn physical(value: f32, scale: f32) -> i64 {
    (value * scale).round() as i64
}

/// Draws `outline` and the press at `point`, both in logical pixels, onto `rgba` drawn at
/// `scale`. The outline lies inside the rectangle, so its top-left pixel is the rectangle's.
pub fn mark(rgba: &mut Rgba, scale: f32, outline: Option<Rect>, point: Option<Point>) {
    let stroke = physical(OUTLINE_WIDTH, scale).max(1);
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
        let centre = (point.x * scale, point.y * scale);
        disc(
            rgba,
            centre,
            RIPPLE * scale,
            (RED, RIPPLE_FILL),
            (RED, RIPPLE_EDGE * scale),
        );
        disc(
            rgba,
            centre,
            DOT * scale,
            (RED, 1.0),
            (EDGE, DOT_EDGE * scale),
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
    fn the_press_is_a_red_dot_with_a_white_edge_inside_a_faint_ripple() {
        let mut rgba = blank();
        mark(&mut rgba, 1.0, None, Some(Point::new(20.0, 10.0)));
        assert_eq!(at(&rgba, 20, 10), RED, "the dot");
        assert_eq!(at(&rgba, 25, 10), EDGE, "the dot's edge");
        let ripple = at(&rgba, 28, 10);
        assert!(ripple[0] > 0 && ripple[0] < RED[0], "{ripple:?}");
        assert_eq!(at(&rgba, 32, 10), RED, "the ripple's ring");
        assert_eq!(at(&rgba, 39, 0), [0; 4], "outside is left alone");
    }

    #[test]
    fn a_press_off_the_frame_draws_only_what_fits() {
        let mut rgba = blank();
        mark(&mut rgba, 1.0, None, Some(Point::new(0.0, 0.0)));
        assert_eq!(at(&rgba, 0, 0), RED);
        assert_eq!(at(&rgba, 30, 15), [0; 4]);
    }

    #[test]
    fn a_marked_frame_encodes_as_a_png() -> Result<(), CliError> {
        let bytes = encode(blank(), 1.0)?;
        assert!(bytes.starts_with(b"\x89PNG"));
        Ok(())
    }
}
