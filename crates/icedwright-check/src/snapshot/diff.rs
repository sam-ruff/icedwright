//! A port of pixelmatch (ISC licence): pixels compared by their distance in YIQ colour space,
//! with anti-aliased edges told apart from real changes after Vysniauskas (2009).

use core::fmt;

use icedwright_types::{Frame, FrameError, Physical, Ratio, ScaleFactor, Size};

use super::Rgba;
use super::mask::PixelMask;

/// How [`diff`] compares and when it passes.
#[derive(Debug, Clone, PartialEq)]
pub struct DiffOptions {
    /// The per-pixel colour distance that counts as a change, as in pixelmatch. 0.1 by
    /// default; smaller is stricter.
    pub threshold: Ratio,
    /// Count changed pixels on anti-aliased edges as changed. Off by default.
    pub include_anti_aliased: bool,
    /// The most changed pixels that still pass. 0 by default.
    pub max_diff_pixels: u32,
    /// The largest share of changed pixels that still passes. 0 by default.
    pub max_diff_ratio: Ratio,
    /// Masked pixels, drawn in `mask_colour` in the diff image. Empty by default.
    pub mask: PixelMask,
    /// The colour masks are drawn in.
    pub mask_colour: Rgba,
}

const DEFAULT_THRESHOLD: Ratio = match Ratio::new(0.1) {
    Ok(ratio) => ratio,
    Err(_) => Ratio::ZERO,
};

impl Default for DiffOptions {
    fn default() -> Self {
        Self {
            threshold: DEFAULT_THRESHOLD,
            include_anti_aliased: false,
            max_diff_pixels: 0,
            max_diff_ratio: Ratio::ZERO,
            mask: PixelMask::default(),
            mask_colour: Rgba::MASK,
        }
    }
}

/// What [`diff`] found.
#[derive(Debug, Clone, PartialEq)]
pub struct DiffResult {
    /// Pixels that changed by more than the threshold and are not anti-aliasing.
    pub changed: u32,
    /// Pixels that changed but sit on an anti-aliased edge in either image. Counted in
    /// `changed` instead when `include_anti_aliased` is set.
    pub anti_aliased: u32,
    /// Pixels under the mask, never compared.
    pub masked: u32,
    /// Every pixel in the frame.
    pub total: u32,
    /// Whether `changed` is within both limits.
    pub passed: bool,
    /// The expected image faded to light grey, with changed pixels red, anti-aliased pixels
    /// yellow and masks in the mask colour.
    pub image: Frame,
}

impl DiffResult {
    /// `changed / total`, or 0 for an empty frame.
    #[must_use]
    pub fn changed_ratio(&self) -> f64 {
        if self.total == 0 {
            return 0.0;
        }
        f64::from(self.changed) / f64::from(self.total)
    }
}

impl fmt::Display for DiffResult {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} of {} pixels changed ({:.3}%), {} anti-aliased, {} masked",
            self.changed,
            self.total,
            self.changed_ratio() * 100.0,
            self.anti_aliased,
            self.masked
        )
    }
}

/// Why two frames could not be compared.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
#[non_exhaustive]
pub enum DiffError {
    /// The frames differ in size or scale, which usually means the window size or scale
    /// factor changed.
    #[error(
        "the frames differ in size: expected {}x{} at scale {}, actual {}x{} at scale {}",
        expected.width, expected.height, expected_scale.get(),
        actual.width, actual.height, actual_scale.get()
    )]
    SizeMismatch {
        /// The expected frame's size in physical pixels.
        expected: Size<u32>,
        /// The actual frame's size in physical pixels.
        actual: Size<u32>,
        /// The expected frame's scale factor.
        expected_scale: ScaleFactor,
        /// The actual frame's scale factor.
        actual_scale: ScaleFactor,
    },
    /// The mask was made for a frame of another size.
    #[error(
        "the mask is {}x{} but the frames are {}x{}",
        mask.width, mask.height, frame.width, frame.height
    )]
    MaskMismatch {
        /// The mask's size.
        mask: Size<u32>,
        /// The frames' size.
        frame: Size<u32>,
    },
    /// The diff image could not be built.
    #[error(transparent)]
    Frame(#[from] FrameError),
}

/// How much the expected image shows through the grey of the diff image.
const FADE: f64 = 0.1;

/// The largest YIQ distance between two colours, pixelmatch's `35215`.
const MAX_DELTA: f64 = 35215.0;

/// Compares `actual` with `expected` pixel by pixel. The result is the same with the two
/// swapped, apart from the diff image, which is drawn from `expected`.
pub fn diff(
    expected: &Frame,
    actual: &Frame,
    options: &DiffOptions,
) -> Result<DiffResult, DiffError> {
    let size = expected.size().get();
    if size != actual.size().get() || expected.scale() != actual.scale() {
        return Err(DiffError::SizeMismatch {
            expected: size,
            actual: actual.size().get(),
            expected_scale: expected.scale(),
            actual_scale: actual.scale(),
        });
    }
    let masked_pixels = (!options.mask.is_empty()).then_some(&options.mask);
    if let Some(mask) = masked_pixels
        && mask.size().get() != size
    {
        return Err(DiffError::MaskMismatch {
            mask: mask.size().get(),
            frame: size,
        });
    }

    let first = Image::new(expected);
    let second = Image::new(actual);
    let threshold = f64::from(options.threshold.get());
    let max_delta = MAX_DELTA * threshold * threshold;
    let mut out = Vec::with_capacity(expected.rgba().len());
    let (mut changed, mut anti_aliased, mut masked) = (0_u32, 0_u32, 0_u32);

    for y in 0..size.height {
        for x in 0..size.width {
            if masked_pixels.is_some_and(|mask| mask.contains(x, y)) {
                masked += 1;
                out.extend_from_slice(&options.mask_colour.0);
                continue;
            }
            let a = first.at(x, y);
            let b = second.at(x, y);
            let delta = colour_delta(a, b, false);
            if delta.abs() <= max_delta {
                out.extend_from_slice(&grey(a));
                continue;
            }
            let on_edge = antialiased(&first, x, y, &second) || antialiased(&second, x, y, &first);
            if on_edge && !options.include_anti_aliased {
                anti_aliased += 1;
                out.extend_from_slice(&Rgba::ANTI_ALIASED.0);
            } else {
                changed += 1;
                out.extend_from_slice(&Rgba::CHANGED.0);
            }
        }
    }

    let total = size.width.saturating_mul(size.height);
    // In f32, the precision `Ratio` is written in, so a limit of 0.01 admits 1 pixel in 100.
    let ratio = if total == 0 {
        0.0
    } else {
        changed as f32 / total as f32
    };
    let passed = changed <= options.max_diff_pixels && ratio <= options.max_diff_ratio.get();
    let image = Frame::new(out, Physical::new(size), expected.scale())?;
    Ok(DiffResult {
        changed,
        anti_aliased,
        masked,
        total,
        passed,
        image,
    })
}

/// A frame's pixels with its width, for neighbour lookups.
struct Image<'a> {
    rgba: &'a [u8],
    width: u32,
    height: u32,
}

impl<'a> Image<'a> {
    fn new(frame: &'a Frame) -> Self {
        let size = frame.size().get();
        Self {
            rgba: frame.rgba(),
            width: size.width,
            height: size.height,
        }
    }

    fn at(&self, x: u32, y: u32) -> [u8; 4] {
        let index = (y as usize * self.width as usize + x as usize) * 4;
        self.rgba
            .get(index..index + 4)
            .and_then(|bytes| bytes.try_into().ok())
            .unwrap_or_default()
    }

    /// The 3 by 3 neighbourhood of a pixel, clipped to the image, and whether the pixel is on
    /// the image's edge.
    fn neighbourhood(&self, x: u32, y: u32) -> (u32, u32, u32, u32, bool) {
        let x0 = x.saturating_sub(1);
        let y0 = y.saturating_sub(1);
        let x2 = (x + 1).min(self.width.saturating_sub(1));
        let y2 = (y + 1).min(self.height.saturating_sub(1));
        let on_edge = x == x0 || x == x2 || y == y0 || y == y2;
        (x0, y0, x2, y2, on_edge)
    }
}

/// Whether the pixel at `x`, `y` of `image` looks like anti-aliasing: it has at most two
/// identical neighbours, and its darkest or brightest neighbour sits in a flat area in both
/// images.
fn antialiased(image: &Image<'_>, x: u32, y: u32, other: &Image<'_>) -> bool {
    let (x0, y0, x2, y2, on_edge) = image.neighbourhood(x, y);
    let centre = image.at(x, y);
    let mut zeroes = u32::from(on_edge);
    let (mut min, mut max) = (0.0_f64, 0.0_f64);
    let (mut darkest, mut brightest) = (None, None);
    for nx in x0..=x2 {
        for ny in y0..=y2 {
            if nx == x && ny == y {
                continue;
            }
            let delta = colour_delta(centre, image.at(nx, ny), true);
            if delta == 0.0 {
                zeroes += 1;
                if zeroes > 2 {
                    return false;
                }
            } else if delta < min {
                min = delta;
                darkest = Some((nx, ny));
            } else if delta > max {
                max = delta;
                brightest = Some((nx, ny));
            }
        }
    }
    let (Some(darkest), Some(brightest)) = (darkest, brightest) else {
        return false;
    };
    let flat =
        |(px, py): (u32, u32)| has_many_siblings(image, px, py) && has_many_siblings(other, px, py);
    flat(darkest) || flat(brightest)
}

/// Whether a pixel has more than two neighbours of exactly its colour.
fn has_many_siblings(image: &Image<'_>, x: u32, y: u32) -> bool {
    let (x0, y0, x2, y2, on_edge) = image.neighbourhood(x, y);
    let centre = image.at(x, y);
    let mut zeroes = u32::from(on_edge);
    for nx in x0..=x2 {
        for ny in y0..=y2 {
            if nx == x && ny == y {
                continue;
            }
            if image.at(nx, ny) == centre {
                zeroes += 1;
            }
            if zeroes > 2 {
                return true;
            }
        }
    }
    false
}

/// Blends a channel with white by `alpha`.
fn blend(channel: f64, alpha: f64) -> f64 {
    255.0 + (channel - 255.0) * alpha
}

fn composite(pixel: [u8; 4]) -> (f64, f64, f64) {
    let [r, g, b, a] = pixel.map(f64::from);
    if a >= 255.0 {
        return (r, g, b);
    }
    let alpha = a / 255.0;
    (blend(r, alpha), blend(g, alpha), blend(b, alpha))
}

fn luma(r: f64, g: f64, b: f64) -> f64 {
    r * 0.298_895_31 + g * 0.586_622_47 + b * 0.114_482_23
}

fn in_phase(r: f64, g: f64, b: f64) -> f64 {
    r * 0.595_977_99 - g * 0.274_176_10 - b * 0.321_801_89
}

fn quadrature(r: f64, g: f64, b: f64) -> f64 {
    r * 0.211_470_17 - g * 0.522_617_11 + b * 0.311_146_94
}

/// The squared YIQ distance between two pixels, negative when the first is brighter, or with
/// `luma_only` the signed difference in brightness.
fn colour_delta(first: [u8; 4], second: [u8; 4], luma_only: bool) -> f64 {
    if first == second {
        return 0.0;
    }
    let (r1, g1, b1) = composite(first);
    let (r2, g2, b2) = composite(second);
    let y1 = luma(r1, g1, b1);
    let y2 = luma(r2, g2, b2);
    let y = y1 - y2;
    if luma_only {
        return y;
    }
    let i = in_phase(r1, g1, b1) - in_phase(r2, g2, b2);
    let q = quadrature(r1, g1, b1) - quadrature(r2, g2, b2);
    let delta = 0.5053 * y * y + 0.299 * i * i + 0.1957 * q * q;
    if y1 > y2 { -delta } else { delta }
}

/// The expected pixel faded towards white, as the background of the diff image.
fn grey(pixel: [u8; 4]) -> [u8; 4] {
    let (r, g, b) = composite(pixel);
    let alpha = FADE * f64::from(pixel[3]) / 255.0;
    let value = blend(luma(r, g, b), alpha).clamp(0.0, 255.0) as u8;
    [value, value, value, 255]
}
