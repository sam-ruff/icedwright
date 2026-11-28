//! Masks: regions filled with one colour before a comparison, so content that changes from run
//! to run (a clock, a generated id) does not fail it.

use icedwright_types::{Frame, FrameError, Logical, Physical, Point, Rect, Size};

use super::{PixelRect, Rgba};

/// Which pixels of a frame are masked.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PixelMask {
    size: Physical<Size<u32>>,
    pixels: Vec<bool>,
}

impl PixelMask {
    /// A mask over nothing for a frame of `size`.
    #[must_use]
    pub fn new(size: Physical<Size<u32>>) -> Self {
        let size_value = size.get();
        let count = size_value.width as usize * size_value.height as usize;
        Self {
            size,
            pixels: vec![false; count],
        }
    }

    /// The size of the frame it was made for.
    #[must_use]
    pub fn size(&self) -> Physical<Size<u32>> {
        self.size
    }

    /// Whether the pixel at `x`, `y` is masked.
    #[must_use]
    pub fn contains(&self, x: u32, y: u32) -> bool {
        let size = self.size.get();
        if x >= size.width || y >= size.height {
            return false;
        }
        let index = y as usize * size.width as usize + x as usize;
        self.pixels.get(index).copied().unwrap_or(false)
    }

    /// How many pixels are masked.
    #[must_use]
    pub fn count(&self) -> usize {
        self.pixels.iter().filter(|on| **on).count()
    }

    /// Whether no pixel is masked.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        !self.pixels.iter().any(|on| *on)
    }

    fn fill(&mut self, rect: PixelRect) {
        let width = self.size.get().width as usize;
        for y in rect.top..rect.bottom {
            for x in rect.left..rect.right {
                if let Some(pixel) = self.pixels.get_mut(y as usize * width + x as usize) {
                    *pixel = true;
                }
            }
        }
    }
}

/// A frame with its masks painted in.
#[derive(Debug, Clone, PartialEq)]
pub struct Masked {
    /// The frame, masked regions filled with the mask colour.
    pub frame: Frame,
    /// The pixels that were filled, for [`DiffOptions::mask`](super::DiffOptions::mask).
    pub mask: PixelMask,
    /// Indices into `regions` of those that covered no pixel of the frame, which a report
    /// lists.
    pub missed: Vec<usize>,
}

/// Fills each region with `colour`. Regions are in window logical coordinates; `origin` is
/// the frame's top-left corner in window physical pixels, which is zero for a whole window
/// and [`Crop::origin`](super::Crop::origin) for a crop. Each region is widened to whole
/// physical pixels and clipped to the frame.
pub fn mask(
    frame: &Frame,
    regions: &[Logical<Rect>],
    origin: Physical<Point<u32>>,
    colour: Rgba,
) -> Result<Masked, FrameError> {
    let size = frame.size();
    let Size { width, height } = size.get();
    let origin = origin.get();
    let mut pixels = PixelMask::new(size);
    let mut missed = Vec::new();
    for (index, region) in regions.iter().enumerate() {
        let rect = PixelRect::from_logical(
            region.get(),
            frame.scale().get(),
            (origin.x, origin.y),
            width,
            height,
        );
        match rect {
            Some(rect) => pixels.fill(rect),
            None => missed.push(index),
        }
    }
    let mut rgba = frame.rgba().to_vec();
    let (whole, _) = rgba.as_chunks_mut::<4>();
    for (pixel, masked) in whole.iter_mut().zip(&pixels.pixels) {
        if *masked {
            *pixel = colour.0;
        }
    }
    Ok(Masked {
        frame: Frame::new(rgba, size, frame.scale())?,
        mask: pixels,
        missed,
    })
}
