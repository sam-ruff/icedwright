//! How a step's marks look on a frame, shared so studio's snapshot and the frames
//! `cargo icedwright trace step --frame action` writes draw the same thing: the node the step
//! acted on outlined, and a press drawn as a dot inside a faint ripple, all in one red that
//! shows on the blues and greys apps use for controls. Sizes are in logical pixels.

/// The outline's and the press's colour, as RGBA.
pub const RED: [u8; 4] = [0xdc, 0x26, 0x26, 0xff];

/// The edge around the press dot, as RGBA.
pub const EDGE: [u8; 4] = [0xff, 0xff, 0xff, 0xff];

/// The outline's width.
pub const OUTLINE_WIDTH: f32 = 2.0;

/// The press dot's radius.
pub const DOT: f32 = 6.0;

/// The width of the white edge around the press dot.
pub const DOT_EDGE: f32 = 2.0;

/// The ripple's radius around the press.
pub const RIPPLE: f32 = 13.0;

/// The width of the ripple's ring.
pub const RIPPLE_EDGE: f32 = 1.5;

/// How opaque the ripple's fill is.
pub const RIPPLE_FILL: f32 = 0.15;
