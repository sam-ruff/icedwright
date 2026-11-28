//! An image compare: the frame after a step, with the frame before it showing left of a
//! divider that can be dragged, and outlines drawn over both. With one frame it is a plain
//! frame view that reports where the pointer is, for hit testing. It is generic and belongs
//! in iced-cube, where it is planned (`docs/plan/upstream.md`); it lives here until iced-cube
//! releases one.

use iced::advanced::image::{self, Renderer as _};
use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::{Tree, Widget, tree};
use iced::advanced::{Clipboard, Renderer as _, Shell, renderer};
use iced::{Border, Color, Element, Event, Length, Rectangle, Size, Theme, mouse};
use icedwright_types::{Point, Rect};

use crate::frame::FrameImage;

/// How close to the divider a press grabs it.
const GRAB: f32 = 6.0;

/// Where a frame of `frame` logical size is drawn inside `bounds`: as large as fits, keeping
/// its shape, from the top-left corner.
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
    Rectangle {
        x: bounds.x,
        y: bounds.y,
        width: frame.width * scale,
        height: frame.height * scale,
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
    outlines: Vec<Rect>,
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
        on_divider: None,
        on_hover: None,
        on_press: None,
    }
}

/// One frame, without a divider.
pub fn frame_view<'a, Message>(frame: Option<&'a FrameImage>) -> Compare<'a, Message> {
    compare(None, frame, 0.0)
}

impl<'a, Message> Compare<'a, Message> {
    /// Rectangles to outline, in frame coordinates.
    pub fn outlines(mut self, outlines: impl IntoIterator<Item = Rect>) -> Self {
        self.outlines = outlines.into_iter().collect();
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
        let size = reference.logical_size();
        let fitted = fit(size, bounds);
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
        let palette = theme.extended_palette();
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
                    palette.primary.base.color,
                );
            }
            for outline in &self.outlines {
                renderer.fill_quad(
                    renderer::Quad {
                        bounds: from_frame(*outline, fitted, size),
                        border: Border {
                            color: palette.danger.base.color,
                            width: 2.0,
                            radius: 2.0.into(),
                        },
                        ..renderer::Quad::default()
                    },
                    Color::TRANSPARENT,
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
        let fitted = fit(size, layout.bounds());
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
        let fitted = fit(reference.logical_size(), layout.bounds());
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
    fn a_wide_frame_fits_the_width_from_the_top_left() {
        let fitted = fit(icedwright_types::Size::new(800.0, 400.0), area());
        assert_eq!(
            fitted,
            Rectangle {
                x: 100.0,
                y: 50.0,
                width: 400.0,
                height: 200.0
            }
        );
    }

    #[test]
    fn screen_and_frame_points_round_trip() {
        let size = icedwright_types::Size::new(800.0, 400.0);
        let fitted = fit(size, area());
        let point = to_frame(iced::Point::new(300.0, 150.0), fitted, size);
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
                y: 150.0,
                width: 40.0,
                height: 20.0
            }
        );
    }

    #[test]
    fn points_outside_the_frame_are_none() {
        let size = icedwright_types::Size::new(800.0, 400.0);
        let fitted = fit(size, area());
        assert_eq!(to_frame(iced::Point::new(300.0, 300.0), fitted, size), None);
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
