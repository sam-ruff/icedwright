//! An image compare: the frame after a step, with the frame before it showing left of a
//! divider that can be dragged, outlines drawn over both and the point an action used marked.
//! With one frame it is a plain frame view that reports where the pointer is, for hit testing.
//! It is generic and belongs in iced-cube, where it is planned (`docs/plan/upstream.md`); it
//! lives here, drawn with iced-cube's tokens, until iced-cube releases one.

use iced::advanced::image::{self, Renderer as _};
use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::{Tree, Widget, tree};
use iced::advanced::{Clipboard, Renderer as _, Shell, renderer};
use iced::{Border, Color, Element, Event, Length, Rectangle, Shadow, Size, Theme, Vector, mouse};
use iced_cube::theme::{Tokens, mix};
use icedwright_types::{Point, Rect};

use crate::frame::FrameImage;

/// How close to the divider a press grabs it.
const GRAB: f32 = 8.0;
/// The gap kept around the frame inside the widget.
const INSET: f32 = 12.0;
/// The action point marker's radius.
const MARKER: f32 = 6.0;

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

fn mark_colour(tokens: &Tokens, mark: Mark) -> Color {
    match mark {
        Mark::Target => tokens.destructive,
        Mark::Hovered => mix(tokens.primary, tokens.background, 0.35),
        Mark::Picked => tokens.primary,
        Mark::Match => tokens.warning,
    }
}

/// Where a frame of `frame` logical size is drawn inside `bounds`: as large as fits, keeping
/// its shape, centred.
#[must_use]
pub fn fit(frame: icedwright_types::Size, bounds: Rectangle) -> Rectangle {
    if frame.width <= 0.0 || frame.height <= 0.0 {
        return Rectangle {
            width: 0.0,
            height: 0.0,
            ..bounds
        };
    }
    let scale = (bounds.width / frame.width).min(bounds.height / frame.height);
    let width = frame.width * scale;
    let height = frame.height * scale;
    Rectangle {
        x: bounds.x + (bounds.width - width) / 2.0,
        y: bounds.y + (bounds.height - height) / 2.0,
        width,
        height,
    }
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

/// The compare widget.
pub struct Compare<'a, Message> {
    before: Option<&'a FrameImage>,
    after: Option<&'a FrameImage>,
    divider: f32,
    outlines: Vec<Outline>,
    point: Option<Point>,
    on_divider: Option<Box<dyn Fn(f32) -> Message + 'a>>,
    on_hover: Option<Box<dyn Fn(Option<Point>) -> Message + 'a>>,
    on_press: Option<Box<dyn Fn(Point) -> Message + 'a>>,
}

impl<Message> std::fmt::Debug for Compare<'_, Message> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Compare")
            .field("before", &self.before)
            .field("after", &self.after)
            .field("divider", &self.divider)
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
        divider: divider.clamp(0.0, 1.0),
        outlines: Vec::new(),
        point: None,
        on_divider: None,
        on_hover: None,
        on_press: None,
    }
}

impl<'a, Message> Compare<'a, Message> {
    /// Rectangles to outline, in frame coordinates.
    pub fn outlines(mut self, outlines: impl IntoIterator<Item = Outline>) -> Self {
        self.outlines = outlines.into_iter().collect();
        self
    }

    /// The point an action used, in frame coordinates, marked with a dot.
    pub fn point(mut self, point: Option<Point>) -> Self {
        self.point = point;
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

    fn reference(&self) -> Option<&FrameImage> {
        self.after.or(self.before)
    }

    fn divider_x(&self, fitted: Rectangle) -> Option<f32> {
        (self.before.is_some() && self.after.is_some())
            .then_some(fitted.x + fitted.width * self.divider)
    }
}

#[derive(Debug, Default)]
struct State {
    dragging: bool,
    hovered: Option<Point>,
}

fn draw_frame(
    renderer: &mut iced::Renderer,
    frame: &FrameImage,
    fitted: Rectangle,
    clip: Rectangle,
) {
    renderer.draw_image(image::Image::new(frame.handle.clone()), fitted, clip);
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
        _tree: &Tree,
        renderer: &mut iced::Renderer,
        theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        let Some(reference) = self.reference() else {
            return;
        };
        let tokens = Tokens::of(theme);
        let size = reference.logical_size();
        let fitted = fit(size, stage(bounds));
        renderer.fill_quad(
            renderer::Quad {
                bounds: fitted,
                border: Border {
                    color: tokens.border,
                    width: 1.0,
                    radius: 0.0.into(),
                },
                shadow: Shadow {
                    color: Color {
                        a: if tokens.is_dark { 0.5 } else { 0.12 },
                        ..Color::BLACK
                    },
                    offset: Vector::new(0.0, 2.0),
                    blur_radius: 8.0,
                },
                ..renderer::Quad::default()
            },
            tokens.background,
        );
        if let Some(after) = self.after {
            draw_frame(renderer, after, fitted, bounds);
        }
        if let Some(before) = self.before {
            let clip = match self.divider_x(fitted) {
                Some(x) => Rectangle {
                    width: x - fitted.x,
                    ..fitted
                },
                None => fitted,
            };
            draw_frame(renderer, before, fitted, clip);
        }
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
                            width: 2.0,
                            radius: 2.0.into(),
                        },
                        ..renderer::Quad::default()
                    },
                    Color { a: 0.10, ..colour },
                );
            }
            if let Some(point) = self.point {
                let centre = from_frame(
                    Rect::new(point, icedwright_types::Size::new(0.0, 0.0)),
                    fitted,
                    size,
                );
                renderer.fill_quad(
                    renderer::Quad {
                        bounds: Rectangle {
                            x: centre.x - MARKER,
                            y: centre.y - MARKER,
                            width: 2.0 * MARKER,
                            height: 2.0 * MARKER,
                        },
                        border: Border {
                            color: Color::WHITE,
                            width: 2.0,
                            radius: MARKER.into(),
                        },
                        shadow: Shadow {
                            color: Color {
                                a: 0.4,
                                ..Color::BLACK
                            },
                            offset: Vector::new(0.0, 1.0),
                            blur_radius: 3.0,
                        },
                        ..renderer::Quad::default()
                    },
                    tokens.destructive,
                );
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
        let Some(reference) = self.reference() else {
            return;
        };
        let size = reference.logical_size();
        let fitted = fit(size, stage(layout.bounds()));
        match event {
            Event::Mouse(mouse::Event::CursorMoved { position }) => {
                if state.dragging
                    && let Some(on_divider) = &self.on_divider
                    && fitted.width > 0.0
                {
                    let ratio = ((position.x - fitted.x) / fitted.width).clamp(0.0, 1.0);
                    shell.publish(on_divider(ratio));
                    return;
                }
                let point = to_frame(*position, fitted, size);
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
                let Some(position) = cursor.position_over(fitted) else {
                    return;
                };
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
        _tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        let Some(reference) = self.reference() else {
            return mouse::Interaction::None;
        };
        let fitted = fit(reference.logical_size(), stage(layout.bounds()));
        let Some(position) = cursor.position_over(fitted) else {
            return mouse::Interaction::None;
        };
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

    fn area() -> Rectangle {
        Rectangle {
            x: 100.0,
            y: 50.0,
            width: 400.0,
            height: 400.0,
        }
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
    fn the_stage_keeps_a_gap_and_never_goes_negative() {
        let inside = stage(area());
        assert_eq!((inside.x, inside.width), (112.0, 376.0));
        let tiny = stage(Rectangle {
            x: 0.0,
            y: 0.0,
            width: 10.0,
            height: 10.0,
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
