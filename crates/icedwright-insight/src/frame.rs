//! A trace's PNG frames as RGBA pixels, for a tool to draw on or show.

use std::io::Cursor;

use crate::error::InsightError;

/// A decoded frame: physical pixels, four bytes each, row by row.
#[derive(Clone, PartialEq, Eq)]
pub struct Rgba {
    /// Width in physical pixels.
    pub width: u32,
    /// Height in physical pixels.
    pub height: u32,
    /// The pixels.
    pub pixels: Vec<u8>,
}

impl std::fmt::Debug for Rgba {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Rgba")
            .field("width", &self.width)
            .field("height", &self.height)
            .finish_non_exhaustive()
    }
}

/// Decodes PNG bytes, as traces store frames, into RGBA of any colour type but indexed.
pub fn decode_png(bytes: &[u8]) -> Result<Rgba, InsightError> {
    let error = |reason: String| InsightError::Trace(format!("a frame is not a PNG: {reason}"));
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
    let pixels = match info.color_type {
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
    Ok(Rgba {
        width: info.width,
        height: info.height,
        pixels,
    })
}

#[cfg(test)]
mod tests {
    use icedwright_trace::Png;
    use icedwright_types::units::{Physical, ScaleFactor};
    use icedwright_types::{Frame, Size};

    use super::*;

    #[test]
    fn a_trace_png_decodes_to_its_pixels() -> Result<(), Box<dyn std::error::Error>> {
        let frame = Frame::new(
            vec![200; 4 * 8 * 6],
            Physical::new(Size::new(8, 6)),
            ScaleFactor::new(2.0)?,
        )?;
        let rgba = decode_png(Png::encode(&frame)?.as_bytes())?;
        assert_eq!((rgba.width, rgba.height), (8, 6));
        assert_eq!(rgba.pixels.len(), 4 * 8 * 6);
        Ok(())
    }

    #[test]
    fn bytes_that_are_not_a_png_are_an_error() {
        assert!(matches!(decode_png(b"nope"), Err(InsightError::Trace(_))));
    }
}
