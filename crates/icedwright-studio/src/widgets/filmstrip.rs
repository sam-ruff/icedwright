//! Thumbnails of a trace's steps, stacked over iced-cube's timeline: each step's frame in step
//! order, sampled evenly when they do not all fit, and each placed over its tick on the
//! timeline below as nearly as the strip allows. Pressing a thumbnail selects its step, and
//! moving over one reports it, so the page can preview it. iced-cube's timeline draws the
//! ticks and the playhead; it has no thumbnails, so these stay here.

use iced::advanced::image::{self, Renderer as _};
use iced::advanced::layout::{self, Layout};
use iced::advanced::text::Renderer as _;
use iced::advanced::widget::{Tree, Widget, tree};
use iced::advanced::{Clipboard, Renderer as _, Shell, renderer};
use iced::{
    Border, Color, Element, Event, Length, Pixels, Rectangle, Size, Theme, alignment, mouse,
};
use iced_cube::data::timeline as cube_timeline;
use iced_cube::theme::{Tokens, mix};

use crate::frame::FrameImage;

/// The thumbnails' height.
pub const THUMB: f32 = 56.0;
/// The strip's height.
pub const HEIGHT: f32 = THUMB + 8.0;
/// The space kept between thumbnails.
const GAP: f32 = 6.0;
/// The size of the label on a step that has not run.
const LABEL: f32 = 11.0;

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

/// Where a tick `place` along the track (0 to 1) sits in a strip `width` wide, when iced-cube's
/// timeline is laid out at the same width under it.
#[must_use]
pub fn tick_x(place: f32, width: f32) -> f32 {
    let track = cube_timeline::track_bounds(
        iced::Rectangle {
            x: 0.0,
            y: 0.0,
            width,
            height: 0.0,
        },
        0.0,
    );
    track.x + place * track.width
}

/// Which of the steps at `places` get a thumbnail in a strip `width` wide, with thumbnails
/// `thumb` wide, each with its left edge from the strip's start: every step when they fit, or
/// an even sample that always keeps `selected`. Each sits centred over its tick where it can,
/// kept apart from its neighbours and wholly inside the strip.
#[must_use]
pub fn placed(places: &[f32], width: f32, thumb: f32, selected: usize) -> Vec<(usize, f32)> {
    let count = places.len();
    if count == 0 || thumb <= 0.0 || width < thumb {
        return Vec::new();
    }
    let fits = ((width + GAP) / (thumb + GAP)).floor().max(1.0) as usize;
    let shown = count.min(fits);
    let mut indices: Vec<usize> = if shown == count {
        (0..count).collect()
    } else if shown == 1 {
        vec![selected.min(count - 1)]
    } else {
        (0..shown)
            .map(|k| ((k * (count - 1)) as f32 / (shown - 1) as f32).round() as usize)
            .collect()
    };
    if selected < count
        && !indices.contains(&selected)
        && let Some(nearest) = indices
            .iter()
            .enumerate()
            .min_by_key(|(_, i)| i.abs_diff(selected))
            .map(|(k, _)| k)
        && let Some(slot) = indices.get_mut(nearest)
    {
        *slot = selected;
    }
    let pitch = thumb + GAP;
    let mut lefts: Vec<f32> = indices
        .iter()
        .map(|index| tick_x(places.get(*index).copied().unwrap_or(0.0), width) - thumb / 2.0)
        .collect();
    let mut floor = 0.0_f32;
    for left in &mut lefts {
        *left = left.max(floor);
        floor = *left + pitch;
    }
    let mut ceiling = width - thumb;
    for left in lefts.iter_mut().rev() {
        *left = left.min(ceiling);
        ceiling = *left - pitch;
    }
    indices.into_iter().zip(lefts).collect()
}

/// The thumbnail under `x`, from the strip's start, among `shown` ones `thumb` wide, counting
/// half the gap either side of each.
fn thumbnail_at(shown: &[(usize, f32)], thumb: f32, x: f32) -> Option<usize> {
    shown
        .iter()
        .find(|(_, left)| x >= left - GAP / 2.0 && x <= left + thumb + GAP / 2.0)
        .map(|(index, _)| *index)
}

/// One step's outcome, which edges its thumbnail.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tick {
    /// The step passed.
    Passed,
    /// The step failed or panicked.
    Failed,
    /// The step a paused test waits before, which has not run.
    Next,
}

impl Tick {
    /// The tone iced-cube's timeline draws the step's tick in.
    #[must_use]
    pub fn tone(self) -> iced_cube::theme::Tone {
        match self {
            Tick::Passed => iced_cube::theme::Tone::Neutral,
            Tick::Failed => iced_cube::theme::Tone::Destructive,
            Tick::Next => iced_cube::theme::Tone::Warning,
        }
    }
}

/// The thumbnail strip.
pub struct Filmstrip<'a, Message> {
    ticks: Vec<Tick>,
    places: Vec<f32>,
    frames: Vec<Option<&'a FrameImage>>,
    current: Option<usize>,
    hovered: Option<usize>,
    on_select: Box<dyn Fn(usize) -> Message + 'a>,
    on_hover: Option<Box<dyn Fn(Option<usize>) -> Message + 'a>>,
}

impl<Message> std::fmt::Debug for Filmstrip<'_, Message> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Filmstrip")
            .field("ticks", &self.ticks.len())
            .field("current", &self.current)
            .field("hovered", &self.hovered)
            .finish_non_exhaustive()
    }
}

/// The thumbnails of `frames` in step order, over ticks at `places` along the timeline (0 to
/// 1), with `current` selected; pressing sends `on_select`.
pub fn filmstrip<'a, Message>(
    frames: Vec<Option<&'a FrameImage>>,
    ticks: Vec<Tick>,
    places: Vec<f32>,
    current: Option<usize>,
    on_select: impl Fn(usize) -> Message + 'a,
) -> Filmstrip<'a, Message> {
    let mut frames = frames;
    frames.resize(ticks.len(), None);
    let mut places = places;
    places.resize(ticks.len(), places.last().copied().unwrap_or(0.0));
    Filmstrip {
        ticks,
        places,
        frames,
        current,
        hovered: None,
        on_select: Box::new(on_select),
        on_hover: None,
    }
}

impl<'a, Message> Filmstrip<'a, Message> {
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

    /// The thumbnails drawn in a strip `width` wide.
    fn shown(&self, width: f32) -> Vec<(usize, f32)> {
        let thumb = thumb_width(&self.frames);
        let selected = self.current.unwrap_or(usize::MAX);
        placed(&self.places, width, thumb, selected)
    }

    fn index_at(&self, x: f32, bounds: Rectangle) -> Option<usize> {
        let thumb = thumb_width(&self.frames);
        thumbnail_at(&self.shown(bounds.width), thumb, x - bounds.x)
    }
}

#[derive(Debug, Default)]
struct State {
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

impl<Message> Widget<Message, Theme, iced::Renderer> for Filmstrip<'_, Message> {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fixed(HEIGHT))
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
        layout::Node::new(limits.resolve(Length::Fill, Length::Fixed(HEIGHT), Size::ZERO))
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
        let bounds = layout.bounds();
        let thumb = thumb_width(&self.frames);
        for (index, left) in self.shown(bounds.width) {
            let outer = Rectangle {
                x: bounds.x + left,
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
            } else if tick == Some(Tick::Next) {
                renderer.fill_text(
                    iced::advanced::Text {
                        content: "Next".to_owned(),
                        bounds: fitted.size(),
                        size: Pixels(LABEL),
                        line_height: iced::widget::text::LineHeight::default(),
                        font: crate::SANS,
                        align_x: iced::widget::text::Alignment::Center,
                        align_y: alignment::Vertical::Center,
                        shaping: iced::widget::text::Shaping::Basic,
                        wrapping: iced::widget::text::Wrapping::None,
                    },
                    fitted.center(),
                    tokens.warning,
                    bounds,
                );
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
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let Some(position) = cursor.position_over(bounds) else {
                    return;
                };
                let Some(index) = self.index_at(position.x, bounds) else {
                    return;
                };
                if Some(index) != self.current {
                    shell.publish((self.on_select)(index));
                }
                shell.capture_event();
            }
            Event::Mouse(mouse::Event::CursorMoved { position }) => {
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
        let bounds = layout.bounds();
        let over = cursor
            .position_over(bounds)
            .and_then(|position| self.index_at(position.x, bounds));
        if over.is_some() {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::None
        }
    }
}

impl<'a, Message: 'a> From<Filmstrip<'a, Message>> for Element<'a, Message> {
    fn from(strip: Filmstrip<'a, Message>) -> Self {
        Element::new(strip)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn indices(placed: &[(usize, f32)]) -> Vec<usize> {
        placed.iter().map(|t| t.0).collect()
    }

    fn inside(placed: &[(usize, f32)], thumb: f32, width: f32) -> bool {
        placed
            .iter()
            .all(|(_, left)| *left >= 0.0 && left + thumb <= width)
    }

    fn apart(placed: &[(usize, f32)], thumb: f32) -> bool {
        placed
            .windows(2)
            .all(|w| w[1].1 - w[0].1 >= thumb + GAP - 1e-3)
    }

    /// `count` places spread evenly from 0 to 1.
    fn even(count: usize) -> Vec<f32> {
        (0..count)
            .map(|index| cube_timeline::position_of(index, 1.0, count))
            .collect()
    }

    #[test]
    fn thumbnails_sit_over_their_ticks_when_there_is_room() {
        let places = even(5);
        let all = placed(&places, 1000.0, 80.0, 0);
        assert_eq!(indices(&all), [0, 1, 2, 3, 4]);
        assert!(inside(&all, 80.0, 1000.0), "{all:?}");
        assert!(apart(&all, 80.0), "{all:?}");
        for (index, left) in all.iter().skip(1).take(3) {
            let centre = left + 40.0;
            assert!(
                (centre - tick_x(places[*index], 1000.0)).abs() < 1e-3,
                "{all:?}"
            );
        }
        assert_eq!(all.first().map(|t| t.1), Some(0.0), "the first stays in");
        assert_eq!(all.last().map(|t| t.1), Some(920.0), "the last stays in");
    }

    #[test]
    fn thumbnails_follow_ticks_placed_by_time_and_push_apart_where_they_crowd() {
        let places = [0.0, 0.02, 0.5, 1.0];
        let all = placed(&places, 1000.0, 80.0, 0);
        assert_eq!(indices(&all), [0, 1, 2, 3]);
        assert!(inside(&all, 80.0, 1000.0), "{all:?}");
        assert!(apart(&all, 80.0), "{all:?}");
        let centre = all.get(2).map_or(0.0, |t| t.1 + 40.0);
        assert!((centre - tick_x(0.5, 1000.0)).abs() < 1e-3, "{all:?}");
        assert_eq!(
            all.get(1).map(|t| t.1),
            Some(80.0 + GAP),
            "the second sits just after the first, not over its own tick"
        );
    }

    #[test]
    fn crowded_thumbnails_are_sampled_in_order_keeping_the_selected_step() {
        let sampled = placed(&even(40), 430.0, 80.0, 17);
        let shown = indices(&sampled);
        assert_eq!(shown.len(), 5, "{shown:?}");
        assert!(shown.contains(&17) && shown.contains(&0), "{shown:?}");
        assert!(shown.windows(2).all(|w| w[0] < w[1]), "{shown:?}");
        assert!(inside(&sampled, 80.0, 430.0), "{sampled:?}");
        assert!(apart(&sampled, 80.0), "{sampled:?}");
    }

    #[test]
    fn no_room_or_no_steps_shows_nothing() {
        assert_eq!(placed(&[], 1000.0, 80.0, 0), []);
        assert_eq!(placed(&even(3), 50.0, 80.0, 0), []);
        assert_eq!(indices(&placed(&even(9), 100.0, 80.0, 4)), [4]);
    }

    #[test]
    fn a_point_finds_the_thumbnail_under_it_or_none_between() {
        let all = placed(&even(3), 1000.0, 80.0, 0);
        assert_eq!(thumbnail_at(&all, 80.0, 10.0), Some(0));
        let middle = all.get(1).map_or(0.0, |t| t.1 + 40.0);
        assert_eq!(thumbnail_at(&all, 80.0, middle), Some(1));
        assert_eq!(thumbnail_at(&all, 80.0, 300.0), None, "between thumbnails");
        assert_eq!(thumbnail_at(&all, 80.0, 999.0), Some(2));
    }

    #[test]
    fn thumbnails_take_the_frames_shape_within_bounds() {
        assert_eq!(thumb_width(&[]), THUMB * (4.0 / 3.0));
        let wide = FrameImage::from_rgba(1000, 100, vec![0; 400_000], 1.0);
        assert_eq!(thumb_width(&[Some(&wide)]), THUMB * 2.0);
        let square = FrameImage::from_rgba(100, 100, vec![0; 40_000], 1.0);
        assert_eq!(thumb_width(&[Some(&square)]), THUMB);
    }

    #[test]
    fn outcomes_take_the_timelines_tones() {
        use iced_cube::theme::Tone;
        assert_eq!(Tick::Passed.tone(), Tone::Neutral);
        assert_eq!(Tick::Failed.tone(), Tone::Destructive);
        assert_eq!(Tick::Next.tone(), Tone::Warning);
    }
}
