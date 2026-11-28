//! A filmstrip across the steps of a trace, in two parts the page stacks: thumbnails of each
//! step's frame, and a track with a tick per step coloured by outcome and a playhead on the
//! selected step. The track spans exactly its own bounds, so a slider annotation on it maps
//! values to steps; the page pads it in by half a thumbnail so each thumbnail sits over its
//! tick. Pressing or dragging either part selects the step under the pointer, and moving over
//! either reports it, so the page can preview it. It is generic and belongs in iced-cube,
//! where a timeline is planned (`docs/plan/upstream.md`); it lives here, drawn with iced-cube's
//! tokens, until iced-cube releases one.

use iced::advanced::image::{self, Renderer as _};
use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::{Tree, Widget, tree};
use iced::advanced::{Clipboard, Renderer as _, Shell, renderer};
use iced::{Border, Color, Element, Event, Length, Rectangle, Size, Theme, mouse};
use iced_cube::theme::{Tokens, mix};

use crate::frame::FrameImage;

/// The thumbnails' height.
pub const THUMB: f32 = 52.0;
/// The thumbnails part's height.
pub const THUMBS_HEIGHT: f32 = THUMB + 8.0;
/// The track part's height.
pub const TRACK_HEIGHT: f32 = 20.0;
/// The gap between thumbnails.
const GAP: f32 = 4.0;

/// The step under `x`, for a track `width` wide holding `count` steps placed evenly from its
/// left edge to its right edge.
#[must_use]
pub fn index_at(x: f32, width: f32, count: usize) -> usize {
    if count < 2 || width <= 0.0 {
        return 0;
    }
    let last = count - 1;
    let fraction = (x / width).clamp(0.0, 1.0);
    let index = (fraction * last as f32).round();
    (index as usize).min(last)
}

/// Where step `index` sits along a track `width` wide.
#[must_use]
pub fn position_of(index: usize, width: f32, count: usize) -> f32 {
    if count < 2 {
        return 0.0;
    }
    width * index.min(count - 1) as f32 / (count - 1) as f32
}

/// Which steps get a thumbnail, for `count` steps in a strip `width` wide whose thumbnails are
/// `thumb` wide. With room for every step, each gets its own; otherwise the thumbnails sample
/// the steps evenly, always showing the first and the last.
#[must_use]
pub fn slots(count: usize, width: f32, thumb: f32) -> Vec<usize> {
    if count == 0 || width <= 0.0 || thumb <= 0.0 {
        return Vec::new();
    }
    let fit = (((width + GAP) / (thumb + GAP)).floor() as usize).max(1);
    if count <= fit {
        return (0..count).collect();
    }
    let mut shown: Vec<usize> = (0..fit)
        .map(|slot| {
            let fraction = if fit == 1 {
                0.0
            } else {
                slot as f32 / (fit - 1) as f32
            };
            ((fraction * (count - 1) as f32).round() as usize).min(count - 1)
        })
        .collect();
    shown.dedup();
    shown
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

/// One step's look.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tick {
    /// The step passed.
    Passed,
    /// The step failed or panicked.
    Failed,
}

/// Which part of the filmstrip a widget draws.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    Thumbnails,
    Track,
}

/// One part of the filmstrip.
pub struct Timeline<'a, Message> {
    part: Part,
    ticks: Vec<Tick>,
    frames: Vec<Option<&'a FrameImage>>,
    current: usize,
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

/// The track over `ticks` with `current` selected; pressing or dragging sends `on_select`.
pub fn timeline<'a, Message>(
    ticks: Vec<Tick>,
    current: usize,
    on_select: impl Fn(usize) -> Message + 'a,
) -> Timeline<'a, Message> {
    Timeline {
        part: Part::Track,
        frames: vec![None; ticks.len()],
        ticks,
        current,
        hovered: None,
        on_select: Box::new(on_select),
        on_hover: None,
    }
}

/// The thumbnails of `frames`, one per step, with `current` selected; pressing sends
/// `on_select`.
pub fn thumbnails<'a, Message>(
    frames: Vec<Option<&'a FrameImage>>,
    ticks: Vec<Tick>,
    current: usize,
    on_select: impl Fn(usize) -> Message + 'a,
) -> Timeline<'a, Message> {
    let mut strip = timeline(ticks, current, on_select);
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

    fn height(&self) -> f32 {
        match self.part {
            Part::Thumbnails => THUMBS_HEIGHT,
            Part::Track => TRACK_HEIGHT,
        }
    }

    /// The span steps sit along: the whole track, or the thumbnails inset by half a
    /// thumbnail so each one is centred over its tick.
    fn span(&self, bounds: Rectangle) -> Rectangle {
        if self.part == Part::Track {
            return bounds;
        }
        let inset = (thumb_width(&self.frames) / 2.0).min(bounds.width / 2.0);
        Rectangle {
            x: bounds.x + inset,
            width: (bounds.width - 2.0 * inset).max(0.0),
            ..bounds
        }
    }

    fn draw_thumbnails(&self, renderer: &mut iced::Renderer, tokens: &Tokens, bounds: Rectangle) {
        let count = self.ticks.len();
        let thumb = thumb_width(&self.frames);
        let span = self.span(bounds);
        for index in slots(count, bounds.width, thumb) {
            let centre = span.x + position_of(index, span.width, count);
            let outer = Rectangle {
                x: centre - thumb / 2.0,
                y: bounds.y + 4.0,
                width: thumb,
                height: THUMB,
            };
            let selected = index == self.current;
            let hovered = self.hovered == Some(index);
            let failed = self.ticks.get(index) == Some(&Tick::Failed);
            renderer.fill_quad(
                renderer::Quad {
                    bounds: outer,
                    border: Border {
                        color: match (selected, hovered, failed) {
                            (true, _, _) => tokens.primary,
                            (false, true, _) => tokens.ring,
                            (false, false, true) => tokens.destructive,
                            _ => tokens.border,
                        },
                        width: if selected || hovered { 2.0 } else { 1.0 },
                        radius: 4.0.into(),
                    },
                    ..renderer::Quad::default()
                },
                mix(tokens.background, tokens.muted, 0.8),
            );
            let Some(frame) = self.frames.get(index).copied().flatten() else {
                continue;
            };
            let inner = Rectangle {
                x: outer.x + 2.0,
                y: outer.y + 2.0,
                width: (outer.width - 4.0).max(0.0),
                height: (outer.height - 4.0).max(0.0),
            };
            let fitted = centred(frame.logical_size(), inner);
            renderer.draw_image(image::Image::new(frame.handle.clone()), fitted, inner);
            if !selected && !hovered {
                renderer.fill_quad(
                    renderer::Quad {
                        bounds: fitted,
                        ..renderer::Quad::default()
                    },
                    Color {
                        a: if tokens.is_dark { 0.3 } else { 0.15 },
                        ..tokens.background
                    },
                );
            }
        }
    }

    fn draw_track(&self, renderer: &mut iced::Renderer, tokens: &Tokens, bounds: Rectangle) {
        let count = self.ticks.len();
        let middle = bounds.y + bounds.height / 2.0;
        renderer.fill_quad(
            renderer::Quad {
                bounds: Rectangle {
                    x: bounds.x,
                    y: middle - 1.0,
                    width: bounds.width,
                    height: 2.0,
                },
                border: Border::default().rounded(1.0),
                ..renderer::Quad::default()
            },
            tokens.border,
        );
        if count > 0 {
            let x = bounds.x + position_of(self.current, bounds.width, count);
            renderer.fill_quad(
                renderer::Quad {
                    bounds: Rectangle {
                        x: bounds.x,
                        y: middle - 1.0,
                        width: (x - bounds.x).max(0.0),
                        height: 2.0,
                    },
                    border: Border::default().rounded(1.0),
                    ..renderer::Quad::default()
                },
                mix(tokens.primary, tokens.background, 0.4),
            );
        }
        for (index, tick) in self.ticks.iter().enumerate() {
            let x = bounds.x + position_of(index, bounds.width, count);
            let (colour, height) = match tick {
                Tick::Passed => (tokens.muted_foreground, 8.0),
                Tick::Failed => (tokens.destructive, 14.0),
            };
            renderer.fill_quad(
                renderer::Quad {
                    bounds: Rectangle {
                        x: (x - 1.0).clamp(bounds.x, (bounds.x + bounds.width - 2.0).max(bounds.x)),
                        y: middle - height / 2.0,
                        width: 2.0,
                        height,
                    },
                    ..renderer::Quad::default()
                },
                colour,
            );
        }
        if count > 0 {
            let x = bounds.x + position_of(self.current, bounds.width, count);
            renderer.fill_quad(
                renderer::Quad {
                    bounds: Rectangle {
                        x: x - 6.0,
                        y: middle - 6.0,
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
            Part::Track => self.draw_track(renderer, &tokens, layout.bounds()),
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
        let span = self.span(bounds);
        let count = self.ticks.len();
        let select = |state: &mut State, x: f32, shell: &mut Shell<'_, Message>| {
            let index = index_at(x - span.x, span.width, count);
            if state.last != Some(index) && index != self.current {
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
                    .then(|| index_at(position.x - span.x, span.width, count))
                    .filter(|_| count > 0);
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
        if cursor.is_over(layout.bounds()) {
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
    fn positions_and_indices_agree_at_every_step() {
        for count in [1, 2, 3, 10, 57] {
            for index in 0..count {
                let x = position_of(index, 600.0, count);
                assert_eq!(index_at(x, 600.0, count), index, "{index} of {count}");
            }
        }
    }

    #[test]
    fn points_outside_the_track_clamp_to_the_ends() {
        assert_eq!(index_at(-50.0, 100.0, 5), 0);
        assert_eq!(index_at(150.0, 100.0, 5), 4);
        assert_eq!(index_at(10.0, 0.0, 5), 0);
    }

    #[test]
    fn points_go_to_the_nearest_step() {
        assert_eq!(index_at(24.0, 100.0, 5), 1);
        assert_eq!(index_at(26.0, 100.0, 5), 1);
        assert_eq!(index_at(38.0, 100.0, 5), 2);
    }

    #[test]
    fn every_step_gets_a_thumbnail_when_there_is_room() {
        assert_eq!(slots(3, 600.0, 60.0), [0, 1, 2]);
        assert_eq!(slots(0, 600.0, 60.0), Vec::<usize>::new());
    }

    #[test]
    fn a_long_trace_samples_its_thumbnails_and_keeps_both_ends() {
        let shown = slots(100, 320.0, 60.0);
        assert_eq!(shown.len(), 5);
        assert_eq!(shown.first(), Some(&0));
        assert_eq!(shown.last(), Some(&99));
        assert!(shown.windows(2).all(|pair| pair[0] < pair[1]));
        assert_eq!(
            slots(10, 30.0, 60.0),
            [0],
            "a strip too narrow shows the first"
        );
    }

    #[test]
    fn thumbnails_take_the_frames_shape_within_bounds() {
        assert_eq!(thumb_width(&[]), THUMB * 4.0 / 3.0);
        let wide = FrameImage::from_rgba(1000, 100, vec![0; 400_000], 1.0);
        assert_eq!(thumb_width(&[Some(&wide)]), THUMB * 2.0);
    }
}
