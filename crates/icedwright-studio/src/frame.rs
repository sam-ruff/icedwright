//! Frames ready to draw: decoded once, when a trace or a live snapshot arrives.

use std::fmt;
use std::io::Cursor;

use iced::widget::image;
use icedwright_types::{Frame, Size};

use crate::error::StudioError;

/// A decoded frame and its size in logical pixels.
#[derive(Clone, PartialEq)]
pub struct FrameImage {
    /// The pixels, for iced's image renderer.
    pub handle: image::Handle,
    /// Width and height in physical pixels.
    pub pixels: (u32, u32),
    /// Physical pixels per logical pixel.
    pub scale: f32,
}

impl fmt::Debug for FrameImage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FrameImage")
            .field("pixels", &self.pixels)
            .field("scale", &self.scale)
            .finish_non_exhaustive()
    }
}

impl FrameImage {
    /// A frame from RGBA bytes.
    #[must_use]
    pub fn from_rgba(width: u32, height: u32, rgba: Vec<u8>, scale: f32) -> Self {
        Self {
            handle: image::Handle::from_rgba(width, height, rgba),
            pixels: (width, height),
            scale: if scale > 0.0 { scale } else { 1.0 },
        }
    }

    /// A frame the harness or a running app rendered.
    #[must_use]
    pub fn from_frame(frame: &Frame) -> Self {
        let size = frame.size().get();
        Self::from_rgba(
            size.width,
            size.height,
            frame.rgba().to_vec(),
            frame.scale().get(),
        )
    }

    /// A frame from PNG bytes, as traces store them, drawn at `scale`.
    pub fn decode_png(bytes: &[u8], scale: f32) -> Result<Self, StudioError> {
        let error = |reason: String| StudioError::Trace(format!("a frame is not a PNG: {reason}"));
        let mut decoder = png::Decoder::new(Cursor::new(bytes));
        decoder.set_transformations(png::Transformations::normalize_to_color8());
        let mut reader = decoder.read_info().map_err(|e| error(e.to_string()))?;
        let length = reader
            .output_buffer_size()
            .ok_or_else(|| error("the image is too large".to_owned()))?;
        let mut buffer = vec![0; length];
        let info = reader
            .next_frame(&mut buffer)
            .map_err(|e| error(e.to_string()))?;
        buffer.truncate(info.buffer_size());
        let rgba = match info.color_type {
            png::ColorType::Rgba => buffer,
            png::ColorType::Rgb => buffer
                .as_chunks::<3>()
                .0
                .iter()
                .flat_map(|[r, g, b]| [*r, *g, *b, 255])
                .collect(),
            png::ColorType::GrayscaleAlpha => buffer
                .as_chunks::<2>()
                .0
                .iter()
                .flat_map(|[g, a]| [*g, *g, *g, *a])
                .collect(),
            png::ColorType::Grayscale => buffer.iter().flat_map(|g| [*g, *g, *g, 255]).collect(),
            png::ColorType::Indexed => return Err(error("an indexed image".to_owned())),
        };
        Ok(Self::from_rgba(info.width, info.height, rgba, scale))
    }

    /// The RGBA pixels, row by row.
    #[must_use]
    pub fn rgba(&self) -> Option<&[u8]> {
        match &self.handle {
            image::Handle::Rgba { pixels, .. } => Some(pixels),
            _ => None,
        }
    }

    /// The size in logical pixels.
    #[must_use]
    pub fn logical_size(&self) -> Size {
        Size::new(
            self.pixels.0 as f32 / self.scale,
            self.pixels.1 as f32 / self.scale,
        )
    }
}

#[cfg(test)]
mod tests {
    use icedwright_trace::Png;
    use icedwright_types::units::{Physical, ScaleFactor};

    use super::*;

    #[test]
    fn a_trace_png_decodes_to_its_logical_size() -> Result<(), Box<dyn std::error::Error>> {
        let scale = ScaleFactor::new(2.0)?;
        let frame = Frame::new(
            vec![255; 4 * 8 * 6],
            Physical::new(icedwright_types::Size::new(8, 6)),
            scale,
        )?;
        let png = Png::encode(&frame)?;
        let image = FrameImage::decode_png(png.as_bytes(), 2.0)?;
        assert_eq!(image.pixels, (8, 6));
        assert_eq!(image.logical_size(), Size::new(4.0, 3.0));
        assert_eq!(
            FrameImage::from_frame(&frame).logical_size(),
            Size::new(4.0, 3.0)
        );
        Ok(())
    }

    #[test]
    fn bytes_that_are_not_a_png_are_an_error() {
        assert!(matches!(
            FrameImage::decode_png(b"nope", 1.0),
            Err(StudioError::Trace(_))
        ));
    }

    #[test]
    fn a_zero_scale_draws_at_one() {
        assert_eq!(FrameImage::from_rgba(1, 1, vec![0; 4], 0.0).scale, 1.0);
    }
}
