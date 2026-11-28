//! A filmstrip across the steps of a trace, in two parts the page stacks: thumbnails of the
//! steps' frames placed along a time ruler, and the ruler itself, with regular labelled marks
//! and a tick per step coloured by outcome under a playhead on the selected step. Steps sit at
//! the places the page gives (by virtual time, or evenly when time did not move), and both
//! parts share one horizontal span, so a thumbnail sits over its tick. Pressing or dragging
//! either part selects the nearest step, and moving over either reports it, so the page can
//! preview it. It is generic and belongs in iced-cube, where a timeline is planned
//! (`docs/plan/upstream.md`); it lives here, drawn with iced-cube's tokens, until iced-cube
//! releases one.

use iced::advanced::image::{self, Renderer as _};
use iced::advanced::layout::{self, Layout};
use iced::advanced::text::Renderer as _;
use iced::advanced::widget::{Tree, Widget, tree};
use iced::advanced::{Clipboard, Renderer as _, Shell, renderer};
use iced::{
    Border, Color, Element, Event, Length, Pixels, Point, Rectangle, Size, Theme, alignment, mouse,
};
use iced_cube::theme::{Tokens, mix};

use crate::frame::FrameImage;

/// The thumbnails' height.
pub const THUMB: f32 = 64.0;
/// The thumbnails part's height.
pub const THUMBS_HEIGHT: f32 = THUMB + 8.0;
/// The ruler part's height: the track and the labels under it.
pub const TRACK_HEIGHT: f32 = 32.0;
/// Where the track line runs in the ruler part.
const TRACK_Y: f32 = 9.0;
/// The ruler labels' size.
const LABEL: f32 = 11.0;

/// The step nearest `x` along a span starting at `left` and `width` wide, for steps at
/// `positions` (each 0 to 1 along it).
#[must_use]
pub fn nearest(x: f32, left: f32, width: f32, positions: &[f32]) -> Option<usize> {
    if width <= 0.0 {
        return (!positions.is_empty()).then_some(0);
    }
    let at = ((x - left) / width).clamp(0.0, 1.0);
    positions
        .iter()
        .enumerate()
        .min_by(|a, b| (a.1 - at).abs().total_cmp(&(b.1 - at).abs()))
        .map(|(index, _)| index)
}

/// How wide each thumbnail is: the first frame's shape at [`THUMB`] high, within reason.
#[must_use]
pub fn thumb_width(frames: &[Option<&FrameImage>]) -> f32 {
    let aspect = frames
        .iter()
        .flatten()
        .next()
        .map(|frame| frame.logical_size())
        .filter(|size| size.height > 0.0)
        .map_or(4.0 / 3.0, |size| size.width / size.height);
    (THUMB * aspect).clamp(THUMB * 0.6, THUMB * 2.0)
}

/// Which steps get a thumbnail along a span `width` wide, with thumbnails `thumb` wide at
/// `positions`: from the left, each one that does not overlap the last drawn, and always the
/// selected one, which replaces any it overlaps.
#[must_use]
pub fn placed(positions: &[f32], width: f32, thumb: f32, selected: usize) -> Vec<usize> {
    let mut shown: Vec<usize> = Vec::new();
    let mut right = f32::NEG_INFINITY;
    for (index, position) in positions.iter().enumerate() {
        let x = position * width;
        if x - thumb / 2.0 >= right {
            shown.push(index);
            right = x + thumb / 2.0;
        }
    }
    if let Some(&at) = positions.get(selected)
        && !shown.contains(&selected)
    {
        let x = at * width;
        shown.retain(|i| {
            positions
                .get(*i)
                .is_none_or(|p| (p * width - x).abs() >= thumb)
        });
        shown.push(selected);
        shown.sort_unstable();
    }
    shown
}

/// One step's look.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tick {
    /// The step passed.
    Passed,
    /// The step failed or panicked.
    Failed,
    /// The step a paused test waits before, which has not run.
    Next,
}

/// Which part of the filmstrip a widget draws.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    Thumbnails,
    Ruler,
}

/// One part of the filmstrip.
pub struct Timeline<'a, Message> {
    part: Part,
    ticks: Vec<Tick>,
    positions: Vec<f32>,
    marks: Vec<(f32, String)>,
    frames: Vec<Option<&'a FrameImage>>,
    inset: f32,
    current: Option<usize>,
    hovered: Option<usize>,
    on_select: Box<dyn Fn(usize) -> Message + 'a>,
    on_hover: Option<Box<dyn Fn(Option<usize>) -> Message + 'a>>,
}

impl<Message> std::fmt::Debug for Timeline<'_, Message> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Timeline")
            .field("part", &self.part)
            .field("ticks", &self.ticks.len())
            .field("current", &self.current)
            .field("hovered", &self.hovered)
            .finish_non_exhaustive()
    }
}

/// The ruler over `ticks` at `positions`, with `marks` (a place and a label each) and
/// `current` selected; pressing or dragging sends `on_select`.
pub fn ruler<'a, Message>(
    ticks: Vec<Tick>,
    positions: Vec<f32>,
    marks: Vec<(f32, String)>,
    current: Option<usize>,
    on_select: impl Fn(usize) -> Message + 'a,
) -> Timeline<'a, Message> {
    Timeline {
        part: Part::Ruler,
        frames: vec![None; ticks.len()],
        ticks,
        positions,
        marks,
        inset: 0.0,
        current,
        hovered: None,
        on_select: Box::new(on_select),
        on_hover: None,
    }
}

/// The thumbnails of `frames` at `positions`, with `current` selected; pressing sends
/// `on_select`.
pub fn thumbnails<'a, Message>(
    frames: Vec<Option<&'a FrameImage>>,
    ticks: Vec<Tick>,
    positions: Vec<f32>,
    current: Option<usize>,
    on_select: impl Fn(usize) -> Message + 'a,
) -> Timeline<'a, Message> {
    let mut strip = ruler(ticks, positions, Vec::new(), current, on_select);
    strip.part = Part::Thumbnails;
    strip.frames = frames;
    strip.frames.resize(strip.ticks.len(), None);
    strip
}

impl<'a, Message> Timeline<'a, Message> {
    /// The step the page is previewing, outlined.
    pub fn hovered(mut self, hovered: Option<usize>) -> Self {
        self.hovered = hovered;
        self
    }

    /// Sent with the step under the pointer as it moves, and `None` once it leaves.
    pub fn on_hover(mut self, on_hover: impl Fn(Option<usize>) -> Message + 'a) -> Self {
        self.on_hover = Some(Box::new(on_hover));
        self
    }

    /// Keeps the span `inset` in from each edge, so the first and last thumbnails fit.
    pub fn inset(mut self, inset: f32) -> Self {
        self.inset = inset;
        self
    }

    fn height(&self) -> f32 {
        match self.part {
            Part::Thumbnails => THUMBS_HEIGHT,
            Part::Ruler => TRACK_HEIGHT,
        }
    }

    /// The span steps sit along.
    fn span(&self, bounds: Rectangle) -> Rectangle {
        let inset = self.inset.min(bounds.width / 2.0).max(0.0);
        Rectangle {
            x: bounds.x + inset,
            width: (bounds.width - 2.0 * inset).max(0.0),
            ..bounds
        }
    }

    fn index_at(&self, x: f32, bounds: Rectangle) -> Option<usize> {
        let span = self.span(bounds);
        nearest(x, span.x, span.width, &self.positions)
    }

    fn x_of(&self, index: usize, span: Rectangle) -> Option<f32> {
        self.positions.get(index).map(|p| span.x + p * span.width)
    }

    fn draw_thumbnails(&self, renderer: &mut iced::Renderer, tokens: &Tokens, bounds: Rectangle) {
        let span = self.span(bounds);
        let thumb = thumb_width(&self.frames);
        let selected = self.current.unwrap_or(usize::MAX);
        for index in placed(&self.positions, span.width, thumb, selected) {
            let Some(centre) = self.x_of(index, span) else {
                continue;
            };
            let outer = Rectangle {
                x: centre - thumb / 2.0,
                y: bounds.y + 4.0,
                width: thumb,
                height: THUMB,
            };
            let is_selected = Some(index) == self.current;
            let hovered = self.hovered == Some(index);
            let tick = self.ticks.get(index).copied();
            let edge = match (is_selected, hovered, tick) {
                (true, _, _) => (tokens.primary, 2.0),
                (false, true, _) => (tokens.ring, 2.0),
                (false, false, Some(Tick::Failed)) => (tokens.destructive, 2.0),
                (false, false, Some(Tick::Next)) => (tokens.warning, 1.0),
                _ => (tokens.border, 1.0),
            };
            let frame = self.frames.get(index).copied().flatten();
            let fitted = frame.map_or(outer, |frame| centred(frame.logical_size(), outer));
            renderer.fill_quad(
                renderer::Quad {
                    bounds: fitted,
                    ..renderer::Quad::default()
                },
                mix(tokens.background, tokens.muted, 0.5),
            );
            if let Some(frame) = frame {
                renderer.draw_image(image::Image::new(frame.handle.clone()), fitted, bounds);
            }
            renderer.fill_quad(
                renderer::Quad {
                    bounds: Rectangle {
                        x: fitted.x - edge.1,
                        y: fitted.y - edge.1,
                        width: fitted.width + 2.0 * edge.1,
                        height: fitted.height + 2.0 * edge.1,
                    },
                    border: Border {
                        color: edge.0,
                        width: edge.1,
                        radius: 2.0.into(),
                    },
                    ..renderer::Quad::default()
                },
                Color::TRANSPARENT,
            );
        }
    }

    fn draw_ruler(&self, renderer: &mut iced::Renderer, tokens: &Tokens, bounds: Rectangle) {
        let span = self.span(bounds);
        let line_y = bounds.y + TRACK_Y;
        let ink = crate::style::muted_ink(tokens);
        renderer.fill_quad(
            renderer::Quad {
                bounds: Rectangle {
                    x: bounds.x,
                    y: line_y - 0.5,
                    width: bounds.width,
                    height: 1.0,
                },
                ..renderer::Quad::default()
            },
            tokens.border,
        );
        for (position, label) in &self.marks {
            let x = span.x + position * span.width;
            renderer.fill_quad(
                renderer::Quad {
                    bounds: Rectangle {
                        x: x - 0.5,
                        y: line_y,
                        width: 1.0,
                        height: 5.0,
                    },
                    ..renderer::Quad::default()
                },
                tokens.border,
            );
            renderer.fill_text(
                iced::advanced::Text {
                    content: label.clone(),
                    bounds: Size::new(120.0, LABEL * 1.4),
                    size: Pixels(LABEL),
                    line_height: iced::widget::text::LineHeight::default(),
                    font: crate::style::MONO,
                    align_x: iced::widget::text::Alignment::Center,
                    align_y: alignment::Vertical::Top,
                    shaping: iced::widget::text::Shaping::Basic,
                    wrapping: iced::widget::text::Wrapping::None,
                },
                Point::new(x, line_y + 7.0),
                ink,
                bounds,
            );
        }
        if let Some(x) = self.current.and_then(|c| self.x_of(c, span)) {
            renderer.fill_quad(
                renderer::Quad {
                    bounds: Rectangle {
                        x: span.x,
                        y: line_y - 1.0,
                        width: (x - span.x).max(0.0),
                        height: 2.0,
                    },
                    ..renderer::Quad::default()
                },
                mix(tokens.primary, tokens.background, 0.4),
            );
        }
        for (index, tick) in self.ticks.iter().enumerate() {
            let Some(x) = self.x_of(index, span) else {
                continue;
            };
            let (colour, height, hollow) = match tick {
                Tick::Passed => (ink, 8.0, false),
                Tick::Failed => (tokens.destructive, 12.0, false),
                Tick::Next => (tokens.warning, 10.0, true),
            };
            renderer.fill_quad(
                renderer::Quad {
                    bounds: Rectangle {
                        x: x - if hollow { 3.0 } else { 1.0 },
                        y: line_y - height / 2.0,
                        width: if hollow { 6.0 } else { 2.0 },
                        height,
                    },
                    border: Border {
                        color: colour,
                        width: if hollow { 1.5 } else { 0.0 },
                        radius: if hollow { 3.0.into() } else { 0.0.into() },
                    },
                    ..renderer::Quad::default()
                },
                if hollow { tokens.background } else { colour },
            );
        }
        if let Some(x) = self.current.and_then(|c| self.x_of(c, span)) {
            renderer.fill_quad(
                renderer::Quad {
                    bounds: Rectangle {
                        x: x - 6.0,
                        y: line_y - 6.0,
                        width: 12.0,
                        height: 12.0,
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
    }
}

#[derive(Debug, Default)]
struct State {
    dragging: bool,
    last: Option<usize>,
    hovered: Option<usize>,
}

/// `inner` fitted inside `outer`, keeping its shape and centred.
fn centred(inner: icedwright_types::Size, outer: Rectangle) -> Rectangle {
    if inner.width <= 0.0 || inner.height <= 0.0 {
        return outer;
    }
    let scale = (outer.width / inner.width).min(outer.height / inner.height);
    let width = inner.width * scale;
    let height = inner.height * scale;
    Rectangle {
        x: outer.x + (outer.width - width) / 2.0,
        y: outer.y + (outer.height - height) / 2.0,
        width,
        height,
    }
}

impl<Message> Widget<Message, Theme, iced::Renderer> for Timeline<'_, Message> {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fixed(self.height()))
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
        layout::Node::new(limits.resolve(Length::Fill, Length::Fixed(self.height()), Size::ZERO))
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
        let tokens = Tokens::of(theme);
        match self.part {
            Part::Thumbnails => self.draw_thumbnails(renderer, &tokens, layout.bounds()),
            Part::Ruler => self.draw_ruler(renderer, &tokens, layout.bounds()),
        }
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
        let select = |state: &mut State, x: f32, shell: &mut Shell<'_, Message>| {
            let Some(index) = self.index_at(x, bounds) else {
                return;
            };
            if state.last != Some(index) && Some(index) != self.current {
                shell.publish((self.on_select)(index));
            }
            state.last = Some(index);
        };
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let Some(position) = cursor.position_over(bounds) else {
                    return;
                };
                state.dragging = true;
                state.last = None;
                select(state, position.x, shell);
                shell.capture_event();
            }
            Event::Mouse(mouse::Event::CursorMoved { position }) => {
                if state.dragging {
                    select(state, position.x, shell);
                }
                let over = bounds
                    .contains(*position)
                    .then(|| self.index_at(position.x, bounds))
                    .flatten();
                if over != state.hovered {
                    state.hovered = over;
                    if let Some(on_hover) = &self.on_hover {
                        shell.publish(on_hover(over));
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
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) if state.dragging => {
                state.dragging = false;
                state.last = None;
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
        if cursor.is_over(layout.bounds()) && !self.positions.is_empty() {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::None
        }
    }
}

impl<'a, Message: 'a> From<Timeline<'a, Message>> for Element<'a, Message> {
    fn from(timeline: Timeline<'a, Message>) -> Self {
        Element::new(timeline)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_point_selects_the_nearest_step() {
        let positions = [0.0, 0.1, 0.5, 1.0];
        assert_eq!(nearest(0.0, 0.0, 100.0, &positions), Some(0));
        assert_eq!(nearest(4.0, 0.0, 100.0, &positions), Some(0));
        assert_eq!(nearest(6.0, 0.0, 100.0, &positions), Some(1));
        assert_eq!(nearest(80.0, 0.0, 100.0, &positions), Some(3));
        assert_eq!(nearest(-50.0, 0.0, 100.0, &positions), Some(0));
        assert_eq!(nearest(500.0, 0.0, 100.0, &positions), Some(3));
        assert_eq!(nearest(10.0, 0.0, 100.0, &[]), None);
    }

    #[test]
    fn thumbnails_skip_the_ones_that_would_overlap_but_keep_the_selected() {
        let positions = [0.0, 0.05, 0.1, 0.5, 1.0];
        assert_eq!(placed(&positions, 1000.0, 80.0, 0), [0, 2, 3, 4]);
        assert_eq!(placed(&positions, 1000.0, 80.0, 1), [1, 3, 4]);
        assert_eq!(placed(&[], 1000.0, 80.0, 0), Vec::<usize>::new());
    }

    #[test]
    fn thumbnails_take_the_frames_shape_within_bounds() {
        assert_eq!(thumb_width(&[]), THUMB * 4.0 / 3.0);
        let wide = FrameImage::from_rgba(1000, 100, vec![0; 400_000], 1.0);
        assert_eq!(thumb_width(&[Some(&wide)]), THUMB * 2.0);
    }
}
