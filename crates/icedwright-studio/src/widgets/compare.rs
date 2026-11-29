//! An image compare: the frame after a step, with the frame before it showing left of a
//! divider that can be dragged, outlines drawn over both and the point an action used marked.
//! With one frame it is a plain frame view that reports where the pointer is, for hit testing.
//! The frame fills the widget at its own shape, or is drawn at a zoom the page chooses, where
//! Ctrl and the wheel zoom and the wheel alone pans. It is generic and belongs in iced-cube,
//! where it is planned (`docs/plan/upstream.md`); it lives here, drawn with iced-cube's
//! tokens, until iced-cube releases one.

use iced::advanced::image::{self, Renderer as _};
use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::{Tree, Widget, tree};
use iced::advanced::{Clipboard, Renderer as _, Shell, renderer};
use iced::{
    Border, Color, Element, Event, Length, Rectangle, Size, Theme, Vector, keyboard, mouse,
};
use iced_cube::theme::{Tokens, mix};
use icedwright_insight::marks;
use icedwright_types::{Point, Rect};

use crate::frame::FrameImage;

/// How close to the divider a press grabs it.
const GRAB: f32 = 8.0;
/// The gap kept around the frame inside the widget.
const INSET: f32 = 4.0;
/// How far one wheel line pans a zoomed frame.
const LINE: f32 = 48.0;
/// How opaque an overlay such as a diff is over the frame.
const OVERLAY: f32 = 0.45;
/// How much one wheel line zooms.
const ZOOM_STEP: f32 = 1.12;

/// What an outline marks, which decides its colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    /// The node the step acted on.
    Target,
    /// The node under the pointer.
    Hovered,
    /// The node picked for a locator.
    Picked,
    /// A node a typed locator matches.
    Match,
    /// The node a failed locator came closest to.
    Closest,
}

/// A rectangle in frame coordinates and what it marks.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Outline {
    /// Where, in logical frame pixels.
    pub rect: Rect,
    /// What it marks.
    pub mark: Mark,
}

impl Outline {
    /// An outline of `rect` marking `mark`.
    #[must_use]
    pub fn new(rect: Rect, mark: Mark) -> Self {
        Self { rect, mark }
    }
}

/// A colour of [`marks`] as iced draws it.
fn rgba([r, g, b, a]: [u8; 4]) -> Color {
    Color::from_rgba8(r, g, b, f32::from(a) / 255.0)
}

/// The colour each mark is drawn in. The step's target takes the red the CLI's frames use
/// as well, since it is drawn over the app rather than studio.
#[must_use]
pub fn mark_colour(tokens: &Tokens, mark: Mark) -> Color {
    match mark {
        Mark::Target => rgba(marks::RED),
        Mark::Hovered => mix(tokens.primary, tokens.background, 0.35),
        Mark::Picked => tokens.primary,
        Mark::Match | Mark::Closest => tokens.warning,
    }
}

/// Where a frame is drawn inside `bounds`: fitted when `zoom` is `None`, otherwise at `zoom`
/// screen pixels per frame pixel, moved by `pan` but never further than its edges allow;
/// against the top when `top`, centred otherwise. Returns the place and the pan it used.
#[must_use]
pub fn place(
    frame: icedwright_types::Size,
    bounds: Rectangle,
    zoom: Option<f32>,
    pan: Vector,
    top: bool,
) -> (Rectangle, Vector) {
    if frame.width <= 0.0 || frame.height <= 0.0 {
        let empty = Rectangle {
            width: 0.0,
            height: 0.0,
            ..bounds
        };
        return (empty, Vector::ZERO);
    }
    let fitted = (bounds.width / frame.width).min(bounds.height / frame.height);
    let scale = zoom.unwrap_or(fitted).max(0.0);
    let width = frame.width * scale;
    let height = frame.height * scale;
    // A frame larger than its room starts at its top-left corner, as an image viewer opens
    // one at actual size, and pans no further than its far edge.
    let axis = |start: f32, room: f32, size: f32, pan: f32, top: bool| {
        if size <= room {
            let x = if top {
                start
            } else {
                start + (room - size) / 2.0
            };
            return (x, 0.0);
        }
        let pan = pan.clamp(room - size, 0.0);
        (start + pan, pan)
    };
    let (x, pan_x) = axis(bounds.x, bounds.width, width, pan.x, false);
    let (y, pan_y) = axis(bounds.y, bounds.height, height, pan.y, top);
    (
        Rectangle {
            x,
            y,
            width,
            height,
        },
        Vector::new(pan_x, pan_y),
    )
}

/// The area inside the widget a frame is fitted to.
fn stage(bounds: Rectangle) -> Rectangle {
    Rectangle {
        x: bounds.x + INSET,
        y: bounds.y + INSET,
        width: (bounds.width - 2.0 * INSET).max(0.0),
        height: (bounds.height - 2.0 * INSET).max(0.0),
    }
}

/// The frame point under `position`, or `None` outside the drawn frame.
#[must_use]
pub fn to_frame(
    position: iced::Point,
    fitted: Rectangle,
    frame: icedwright_types::Size,
) -> Option<Point> {
    if fitted.width <= 0.0 || !fitted.contains(position) {
        return None;
    }
    let scale = fitted.width / frame.width;
    Some(Point::new(
        (position.x - fitted.x) / scale,
        (position.y - fitted.y) / scale,
    ))
}

/// A rectangle in frame coordinates, on screen.
#[must_use]
pub fn from_frame(rect: Rect, fitted: Rectangle, frame: icedwright_types::Size) -> Rectangle {
    let scale = if frame.width > 0.0 {
        fitted.width / frame.width
    } else {
        0.0
    };
    Rectangle {
        x: fitted.x + rect.x * scale,
        y: fitted.y + rect.y * scale,
        width: rect.width * scale,
        height: rect.height * scale,
    }
}

/// The zoom after `lines` wheel lines from `current`, kept within `range`.
#[must_use]
pub fn zoomed(current: f32, lines: f32, range: (f32, f32)) -> f32 {
    (current * ZOOM_STEP.powf(lines)).clamp(range.0, range.1)
}

/// The compare widget.
pub struct Compare<'a, Message> {
    before: Option<&'a FrameImage>,
    after: Option<&'a FrameImage>,
    overlay: Option<&'a FrameImage>,
    divider: f32,
    outlines: Vec<Outline>,
    point: Option<Point>,
    cursor: Option<Point>,
    badge: Option<(Option<Rect>, String)>,
    zoom: Option<f32>,
    top: bool,
    on_divider: Option<Box<dyn Fn(f32) -> Message + 'a>>,
    on_hover: Option<Box<dyn Fn(Option<Point>) -> Message + 'a>>,
    on_press: Option<Box<dyn Fn(Point) -> Message + 'a>>,
    on_zoom: Option<Box<dyn Fn(Option<f32>) -> Message + 'a>>,
}

impl<Message> std::fmt::Debug for Compare<'_, Message> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Compare")
            .field("before", &self.before)
            .field("after", &self.after)
            .field("divider", &self.divider)
            .field("zoom", &self.zoom)
            .finish_non_exhaustive()
    }
}

/// The frame after, with the frame before left of a divider at `divider` (0 to 1).
pub fn compare<'a, Message>(
    before: Option<&'a FrameImage>,
    after: Option<&'a FrameImage>,
    divider: f32,
) -> Compare<'a, Message> {
    Compare {
        before,
        after,
        overlay: None,
        divider: divider.clamp(0.0, 1.0),
        outlines: Vec::new(),
        point: None,
        cursor: None,
        badge: None,
        zoom: None,
        top: false,
        on_divider: None,
        on_hover: None,
        on_press: None,
        on_zoom: None,
    }
}

impl<'a, Message> Compare<'a, Message> {
    /// Rectangles to outline, in frame coordinates.
    pub fn outlines(mut self, outlines: impl IntoIterator<Item = Outline>) -> Self {
        self.outlines = outlines.into_iter().collect();
        self
    }

    /// Where the mouse rests in the frame, marked with a small dark dot.
    pub fn cursor(mut self, cursor: Option<Point>) -> Self {
        self.cursor = cursor;
        self
    }

    /// Words pinned to a node, or to the frame's corner, such as the chord a key press sent.
    pub fn badge(mut self, badge: Option<(Option<Rect>, String)>) -> Self {
        self.badge = badge;
        self
    }

    /// The point a mouse action pressed, in frame coordinates, marked with a dot and a ring.
    pub fn point(mut self, point: Option<Point>) -> Self {
        self.point = point;
        self
    }

    /// An image drawn half see-through over the frame, such as a snapshot's diff.
    pub fn overlay(mut self, overlay: Option<&'a FrameImage>) -> Self {
        self.overlay = overlay;
        self
    }

    /// Screen pixels per frame pixel, or fitted when `None`.
    pub fn zoom(mut self, zoom: Option<f32>) -> Self {
        self.zoom = zoom;
        self
    }

    /// Keeps the frame against the top instead of centring it.
    pub fn top(mut self) -> Self {
        self.top = true;
        self
    }

    /// Sent while the divider is dragged, with its new place.
    pub fn on_divider(mut self, on_divider: impl Fn(f32) -> Message + 'a) -> Self {
        self.on_divider = Some(Box::new(on_divider));
        self
    }

    /// Sent when the frame point under the pointer changes.
    pub fn on_hover(mut self, on_hover: impl Fn(Option<Point>) -> Message + 'a) -> Self {
        self.on_hover = Some(Box::new(on_hover));
        self
    }

    /// Sent when the frame is pressed away from the divider.
    pub fn on_press(mut self, on_press: impl Fn(Point) -> Message + 'a) -> Self {
        self.on_press = Some(Box::new(on_press));
        self
    }

    /// Sent with a new zoom when Ctrl and the wheel turn over the frame.
    pub fn on_zoom(mut self, on_zoom: impl Fn(Option<f32>) -> Message + 'a) -> Self {
        self.on_zoom = Some(Box::new(on_zoom));
        self
    }

    fn reference(&self) -> Option<&FrameImage> {
        self.after.or(self.before)
    }

    fn divider_x(&self, fitted: Rectangle) -> Option<f32> {
        (self.before.is_some() && self.after.is_some())
            .then_some(fitted.x + fitted.width * self.divider)
    }

    fn placed(&self, state: &State, bounds: Rectangle) -> Option<(Rectangle, Vector)> {
        let size = self.reference()?.logical_size();
        Some(place(size, stage(bounds), self.zoom, state.pan, self.top))
    }
}

/// A dark pill with `label` in it, its right edge at `anchor` and its bottom just above it,
/// kept inside `bounds`.
/// Where a badge `size` goes for a step on `target` (the frame's top-left corner when there
/// is none), inside `room`: under the target from its left edge, or over it when there is
/// no room under it, so it covers the target's neighbours as little as it can.
#[must_use]
pub fn badge_place(target: Option<Rectangle>, size: Size, room: Rectangle) -> Rectangle {
    const GAP: f32 = 4.0;
    let target = target.unwrap_or(Rectangle::new(room.position(), Size::ZERO));
    let below = target.y + target.height + GAP;
    let y = if below + size.height <= room.y + room.height {
        below
    } else {
        target.y - GAP - size.height
    };
    let fit = |start: f32, at: f32, length: f32, room: f32| {
        at.clamp(start, (start + room - length).max(start))
    };
    Rectangle {
        x: fit(room.x, target.x, size.width, room.width),
        y: fit(room.y, y, size.height, room.height),
        width: size.width,
        height: size.height,
    }
}

fn draw_badge(
    renderer: &mut iced::Renderer,
    tokens: &Tokens,
    target: Option<Rectangle>,
    label: &str,
    room: Rectangle,
) {
    use iced::advanced::text::Renderer as _;
    const SIZE: f32 = 12.0;
    let width = label.chars().count() as f32 * SIZE * 0.6 + 16.0;
    let height = SIZE + 10.0;
    let pill = badge_place(target, Size::new(width, height), room);
    let bounds = room;
    let (fill, ink) = if tokens.is_dark {
        (tokens.foreground, tokens.background)
    } else {
        (
            mix(tokens.foreground, tokens.background, 0.1),
            tokens.background,
        )
    };
    renderer.fill_quad(
        renderer::Quad {
            bounds: pill,
            border: Border {
                color: fill,
                width: 0.0,
                radius: (height / 2.0).into(),
            },
            ..renderer::Quad::default()
        },
        fill,
    );
    renderer.fill_text(
        iced::advanced::Text {
            content: label.to_owned(),
            bounds: Size::new(width, height),
            size: iced::Pixels(SIZE),
            line_height: iced::widget::text::LineHeight::default(),
            font: crate::style::MONO,
            align_x: iced::widget::text::Alignment::Center,
            align_y: iced::alignment::Vertical::Center,
            shaping: iced::widget::text::Shaping::Basic,
            wrapping: iced::widget::text::Wrapping::None,
        },
        iced::Point::new(pill.x + width / 2.0, pill.y + height / 2.0),
        ink,
        bounds,
    );
}

#[derive(Debug, Default)]
struct State {
    dragging: bool,
    hovered: Option<Point>,
    pan: Vector,
    control: bool,
}

fn draw_frame(
    renderer: &mut iced::Renderer,
    frame: &FrameImage,
    fitted: Rectangle,
    clip: Rectangle,
    opacity: f32,
) {
    let mut image = image::Image::new(frame.handle.clone());
    image.opacity = opacity;
    renderer.draw_image(image, fitted, clip);
}

impl<Message> Widget<Message, Theme, iced::Renderer> for Compare<'_, Message> {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn layout(
        &mut self,
        _tree: &mut Tree,
        _renderer: &iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        layout::Node::new(limits.resolve(Length::Fill, Length::Fill, Size::ZERO))
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut iced::Renderer,
        theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        let state = tree.state.downcast_ref::<State>();
        let Some(reference) = self.reference() else {
            return;
        };
        let Some((fitted, _)) = self.placed(state, bounds) else {
            return;
        };
        let tokens = Tokens::of(theme);
        let size = reference.logical_size();
        renderer.with_layer(bounds, |renderer| {
            renderer.fill_quad(
                renderer::Quad {
                    bounds: Rectangle {
                        x: fitted.x - 1.0,
                        y: fitted.y - 1.0,
                        width: fitted.width + 2.0,
                        height: fitted.height + 2.0,
                    },
                    ..renderer::Quad::default()
                },
                tokens.border,
            );
            if let Some(after) = self.after {
                draw_frame(renderer, after, fitted, bounds, 1.0);
            }
            if let Some(before) = self.before {
                let clip = match self.divider_x(fitted) {
                    Some(x) => Rectangle {
                        width: (x - fitted.x).max(0.0),
                        ..fitted
                    },
                    None => fitted,
                }
                .intersection(&bounds)
                .unwrap_or(Rectangle {
                    width: 0.0,
                    height: 0.0,
                    ..bounds
                });
                draw_frame(renderer, before, fitted, clip, 1.0);
            }
            if let Some(overlay) = self.overlay {
                draw_frame(renderer, overlay, fitted, bounds, OVERLAY);
            }
        });
        renderer.with_layer(bounds, |renderer| {
            if let Some(x) = self.divider_x(fitted) {
                renderer.fill_quad(
                    renderer::Quad {
                        bounds: Rectangle {
                            x: x - 1.0,
                            y: fitted.y,
                            width: 2.0,
                            height: fitted.height,
                        },
                        ..renderer::Quad::default()
                    },
                    tokens.primary,
                );
                renderer.fill_quad(
                    renderer::Quad {
                        bounds: Rectangle {
                            x: x - 6.0,
                            y: fitted.y + fitted.height / 2.0 - 14.0,
                            width: 12.0,
                            height: 28.0,
                        },
                        border: Border {
                            color: tokens.background,
                            width: 2.0,
                            radius: 6.0.into(),
                        },
                        ..renderer::Quad::default()
                    },
                    tokens.primary,
                );
            }
            for outline in &self.outlines {
                let colour = mark_colour(&tokens, outline.mark);
                renderer.fill_quad(
                    renderer::Quad {
                        bounds: from_frame(outline.rect, fitted, size),
                        border: Border {
                            color: colour,
                            width: marks::OUTLINE_WIDTH,
                            radius: 2.0.into(),
                        },
                        ..renderer::Quad::default()
                    },
                    Color { a: 0.12, ..colour },
                );
            }
            let at = |point: Point| {
                let spot = from_frame(
                    Rect::new(point, icedwright_types::Size::new(0.0, 0.0)),
                    fitted,
                    size,
                );
                iced::Point::new(spot.x, spot.y)
            };
            let circle = |renderer: &mut iced::Renderer,
                          centre: iced::Point,
                          radius: f32,
                          fill: Color,
                          edge: Color,
                          width: f32| {
                renderer.fill_quad(
                    renderer::Quad {
                        bounds: Rectangle {
                            x: centre.x - radius,
                            y: centre.y - radius,
                            width: 2.0 * radius,
                            height: 2.0 * radius,
                        },
                        border: Border {
                            color: edge,
                            width,
                            radius: radius.into(),
                        },
                        ..renderer::Quad::default()
                    },
                    fill,
                );
            };
            if let Some(cursor) = self.cursor.filter(|c| Some(*c) != self.point) {
                circle(renderer, at(cursor), 4.0, Color::BLACK, Color::WHITE, 1.5);
            }
            if let Some(point) = self.point {
                let centre = at(point);
                let red = rgba(marks::RED);
                // The ripple of the press, then the press itself.
                circle(
                    renderer,
                    centre,
                    marks::RIPPLE,
                    Color {
                        a: marks::RIPPLE_FILL,
                        ..red
                    },
                    red,
                    marks::RIPPLE_EDGE,
                );
                circle(
                    renderer,
                    centre,
                    marks::DOT,
                    red,
                    rgba(marks::EDGE),
                    marks::DOT_EDGE,
                );
            }
            if let Some((on, label)) = &self.badge
                && let Some(room) = fitted.intersection(&bounds)
            {
                let target = on.map(|rect| from_frame(rect, fitted, size));
                draw_badge(renderer, &tokens, target, label, room.shrink(4.0));
            }
        });
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &iced::Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        _viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<State>();
        let bounds = layout.bounds();
        let Some(reference) = self.reference() else {
            return;
        };
        let size = reference.logical_size();
        let Some((fitted, pan)) = self.placed(state, bounds) else {
            return;
        };
        state.pan = pan;
        match event {
            Event::Keyboard(keyboard::Event::ModifiersChanged(modifiers)) => {
                state.control = modifiers.control() || modifiers.logo();
            }
            Event::Mouse(mouse::Event::WheelScrolled { delta }) => {
                if !cursor.is_over(bounds) {
                    return;
                }
                let (x, y) = match delta {
                    mouse::ScrollDelta::Lines { x, y } => (x * LINE, y * LINE),
                    mouse::ScrollDelta::Pixels { x, y } => (*x, *y),
                };
                if state.control {
                    let Some(on_zoom) = &self.on_zoom else {
                        return;
                    };
                    let current = fitted.width / size.width;
                    let lines = y / LINE;
                    let next = zoomed(current, lines, crate::viewer::ZOOM_RANGE);
                    shell.publish(on_zoom(Some(next)));
                    shell.capture_event();
                    return;
                }
                if self.zoom.is_none() {
                    return;
                }
                state.pan += Vector::new(x, y);
                shell.request_redraw();
                shell.capture_event();
            }
            Event::Mouse(mouse::Event::CursorMoved { position }) => {
                if state.dragging
                    && let Some(on_divider) = &self.on_divider
                    && fitted.width > 0.0
                {
                    let ratio = ((position.x - fitted.x) / fitted.width).clamp(0.0, 1.0);
                    shell.publish(on_divider(ratio));
                    return;
                }
                let point = bounds
                    .contains(*position)
                    .then(|| to_frame(*position, fitted, size))
                    .flatten();
                if point != state.hovered {
                    state.hovered = point;
                    if let Some(on_hover) = &self.on_hover {
                        shell.publish(on_hover(point));
                    }
                }
            }
            Event::Mouse(mouse::Event::CursorLeft) => {
                if state.hovered.take().is_some()
                    && let Some(on_hover) = &self.on_hover
                {
                    shell.publish(on_hover(None));
                }
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let Some(position) = cursor.position_over(bounds) else {
                    return;
                };
                if !fitted.contains(position) {
                    return;
                }
                let on_divider = self
                    .divider_x(fitted)
                    .is_some_and(|x| (position.x - x).abs() <= GRAB);
                if on_divider && self.on_divider.is_some() {
                    state.dragging = true;
                    shell.capture_event();
                    return;
                }
                if let (Some(on_press), Some(point)) =
                    (&self.on_press, to_frame(position, fitted, size))
                {
                    shell.publish(on_press(point));
                    shell.capture_event();
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) if state.dragging => {
                state.dragging = false;
                shell.capture_event();
            }
            _ => {}
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        let state = tree.state.downcast_ref::<State>();
        let Some((fitted, _)) = self.placed(state, layout.bounds()) else {
            return mouse::Interaction::None;
        };
        let Some(position) = cursor.position_over(layout.bounds()) else {
            return mouse::Interaction::None;
        };
        if !fitted.contains(position) {
            return mouse::Interaction::None;
        }
        match self.divider_x(fitted) {
            Some(x) if (position.x - x).abs() <= GRAB => mouse::Interaction::ResizingHorizontally,
            _ if self.on_press.is_some() => mouse::Interaction::Crosshair,
            _ => mouse::Interaction::None,
        }
    }
}

impl<'a, Message: 'a> From<Compare<'a, Message>> for Element<'a, Message> {
    fn from(compare: Compare<'a, Message>) -> Self {
        Element::new(compare)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As large as fits, keeping its shape, centred.
    fn fit(frame: icedwright_types::Size, bounds: Rectangle) -> Rectangle {
        place(frame, bounds, None, Vector::ZERO, false).0
    }

    fn area() -> Rectangle {
        Rectangle {
            x: 100.0,
            y: 50.0,
            width: 400.0,
            height: 400.0,
        }
    }

    #[test]
    fn a_badge_sits_under_its_target_inside_the_frame() {
        let room = area();
        let pill = Size::new(80.0, 20.0);
        let field = Rectangle::new(iced::Point::new(120.0, 100.0), Size::new(200.0, 30.0));
        let under = badge_place(Some(field), pill, room);
        assert_eq!((under.x, under.y), (120.0, 134.0));

        let low = Rectangle::new(iced::Point::new(460.0, 420.0), Size::new(100.0, 20.0));
        let over = badge_place(Some(low), pill, room);
        assert_eq!((over.x, over.y), (420.0, 396.0));
        assert!(room.contains(over.position()) && over.x + over.width <= room.x + room.width);

        let corner = badge_place(None, pill, room);
        assert_eq!((corner.x, corner.y), (100.0, 54.0));
    }

    #[test]
    fn a_wide_frame_fits_the_width_centred() {
        let fitted = fit(icedwright_types::Size::new(800.0, 400.0), area());
        assert_eq!(
            fitted,
            Rectangle {
                x: 100.0,
                y: 150.0,
                width: 400.0,
                height: 200.0
            }
        );
        let tall = fit(icedwright_types::Size::new(100.0, 400.0), area());
        assert_eq!((tall.x, tall.width), (250.0, 100.0));
    }

    #[test]
    fn a_small_frame_is_scaled_up_to_fill() {
        let fitted = fit(icedwright_types::Size::new(200.0, 100.0), area());
        assert_eq!((fitted.width, fitted.height), (400.0, 200.0));
    }

    #[test]
    fn a_top_aligned_frame_sits_against_the_top() {
        let size = icedwright_types::Size::new(800.0, 400.0);
        let (placed, _) = place(size, area(), None, Vector::ZERO, true);
        assert_eq!((placed.y, placed.height), (50.0, 200.0));
    }

    #[test]
    fn a_zoomed_frame_pans_no_further_than_its_edges() {
        let size = icedwright_types::Size::new(400.0, 400.0);
        let (actual, pan) = place(size, area(), Some(2.0), Vector::ZERO, false);
        assert_eq!((actual.width, actual.x, actual.y), (800.0, 100.0, 50.0));
        assert_eq!(pan, Vector::ZERO);
        let (moved, pan) = place(size, area(), Some(2.0), Vector::new(1000.0, -1000.0), false);
        assert_eq!((moved.x, moved.y), (100.0, -350.0));
        assert_eq!(pan, Vector::new(0.0, -400.0));
        let (one, _) = place(size, area(), Some(1.0), Vector::new(30.0, 0.0), false);
        assert_eq!((one.x, one.width), (100.0, 400.0));
    }

    #[test]
    fn the_wheel_zooms_by_steps_within_range() {
        assert!((zoomed(1.0, 1.0, (0.25, 8.0)) - ZOOM_STEP).abs() < 1e-6);
        assert_eq!(zoomed(7.9, 4.0, (0.25, 8.0)), 8.0);
        assert_eq!(zoomed(0.3, -10.0, (0.25, 8.0)), 0.25);
    }

    #[test]
    fn the_stage_keeps_a_gap_and_never_goes_negative() {
        let inside = stage(area());
        assert_eq!(
            (inside.x, inside.width),
            (100.0 + INSET, 400.0 - 2.0 * INSET)
        );
        let tiny = stage(Rectangle {
            x: 0.0,
            y: 0.0,
            width: INSET,
            height: INSET,
        });
        assert_eq!((tiny.width, tiny.height), (0.0, 0.0));
    }

    #[test]
    fn screen_and_frame_points_round_trip() {
        let size = icedwright_types::Size::new(800.0, 400.0);
        let fitted = fit(size, area());
        let point = to_frame(iced::Point::new(300.0, 250.0), fitted, size);
        assert_eq!(point, Some(Point::new(400.0, 200.0)));
        let rect = from_frame(
            Rect::new(
                Point::new(400.0, 200.0),
                icedwright_types::Size::new(80.0, 40.0),
            ),
            fitted,
            size,
        );
        assert_eq!(
            rect,
            Rectangle {
                x: 300.0,
                y: 250.0,
                width: 40.0,
                height: 20.0
            }
        );
    }

    #[test]
    fn points_outside_the_frame_are_none() {
        let size = icedwright_types::Size::new(800.0, 400.0);
        let fitted = fit(size, area());
        assert_eq!(to_frame(iced::Point::new(300.0, 120.0), fitted, size), None);
        assert_eq!(to_frame(iced::Point::new(0.0, 0.0), fitted, size), None);
    }

    #[test]
    fn an_empty_frame_fits_nowhere() {
        let fitted = fit(icedwright_types::Size::new(0.0, 0.0), area());
        assert_eq!(fitted.width, 0.0);
        assert_eq!(
            to_frame(
                iced::Point::new(100.0, 50.0),
                fitted,
                icedwright_types::Size::new(0.0, 0.0)
            ),
            None
        );
    }
}
