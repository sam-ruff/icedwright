//! Widgets studio needs that iced-cube does not have. The step timeline and the before and
//! after compare are iced-cube's `timeline` and `image_compare`; these draw what those leave
//! out: frame thumbnails over the timeline, and a single frame that zooms, pans and marks the
//! point and keys a step used.

pub mod ellipsis;
pub mod filmstrip;
pub mod frame_view;
