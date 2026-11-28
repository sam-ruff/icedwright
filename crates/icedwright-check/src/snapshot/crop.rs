//! Element screenshots: the whole window cropped to one node's visible bounds, so whatever
//! covers the element stays in the picture.

use icedwright_semantics::{Node, NodePath};
use icedwright_types::{Frame, FrameError, Logical, Physical, Point, Rect};

use crate::actionability::visible_part;

/// A frame cropped to a node.
#[derive(Debug, Clone, PartialEq)]
pub struct Crop {
    /// The cropped pixels.
    pub frame: Frame,
    /// The node's visible bounds the crop was taken from, in logical pixels.
    pub region: Logical<Rect>,
    /// The crop's top-left corner in the window's physical pixels, for [`mask`](super::mask).
    pub origin: Physical<Point<u32>>,
    /// Whether the region reached past the frame and was clipped to it.
    pub clamped: bool,
}

/// Why a node could not be cropped.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
#[non_exhaustive]
pub enum CropError {
    /// The node has no visible part to crop to.
    #[error("{node} has no visible part to take a screenshot of")]
    NotVisible {
        /// The node.
        node: NodePath,
    },
    /// The region could not be cut from the frame.
    #[error(transparent)]
    Frame(#[from] FrameError),
}

/// Crops `frame`, a render of the node's whole window, to the node's visible bounds times the
/// scale factor, rounded outwards to whole physical pixels and clipped to the frame.
pub fn crop_to_node(frame: &Frame, node: &Node) -> Result<Crop, CropError> {
    let Some(visible) = visible_part(node) else {
        return Err(CropError::NotVisible {
            node: node.path.clone(),
        });
    };
    let region = Logical(visible);
    let cropped = frame.crop(region)?;
    let scale = frame.scale().get();
    let size = frame.size().get();
    let left = (visible.x * scale).floor();
    let top = (visible.y * scale).floor();
    let right = ((visible.x + visible.width) * scale).ceil();
    let bottom = ((visible.y + visible.height) * scale).ceil();
    let clamped =
        left < 0.0 || top < 0.0 || right > size.width as f32 || bottom > size.height as f32;
    let origin = Point::new(
        left.clamp(0.0, size.width as f32) as u32,
        top.clamp(0.0, size.height as f32) as u32,
    );
    Ok(Crop {
        frame: cropped,
        region,
        origin: Physical::new(origin),
        clamped,
    })
}
