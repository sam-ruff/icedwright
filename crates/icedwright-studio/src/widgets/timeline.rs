//! A timeline across the steps of a trace: a tick per step, coloured by outcome, and a
//! playhead that follows a press or a drag. It is generic and belongs in iced-cube, where it
//! is planned (`docs/plan/upstream.md`); it lives here until iced-cube releases one.

use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::{Tree, Widget, tree};
use iced::advanced::{Clipboard, Shell, renderer};
use iced::{Border, Color, Element, Event, Length, Rectangle, Size, Theme, mouse};

/// The timeline's height.
pub const HEIGHT: f32 = 28.0;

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

/// One step's look.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tick {
    /// The step passed.
    Passed,
    /// The step failed or panicked.
    Failed,
}

/// The timeline widget.
pub struct Timeline<'a, Message> {
    ticks: Vec<Tick>,
    current: usize,
    on_select: Box<dyn Fn(usize) -> Message + 'a>,
}

impl<Message> std::fmt::Debug for Timeline<'_, Message> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Timeline")
            .field("ticks", &self.ticks.len())
            .field("current", &self.current)
            .finish_non_exhaustive()
    }
}

/// A timeline over `ticks` with `current` selected; pressing or dragging sends `on_select`.
pub fn timeline<'a, Message>(
    ticks: Vec<Tick>,
    current: usize,
    on_select: impl Fn(usize) -> Message + 'a,
) -> Timeline<'a, Message> {
    Timeline {
        ticks,
        current,
        on_select: Box::new(on_select),
    }
}

#[derive(Debug, Default)]
struct State {
    dragging: bool,
    last: Option<usize>,
}

impl<Message> Widget<Message, Theme, iced::Renderer> for Timeline<'_, Message> {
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
        use iced::advanced::Renderer as _;
        let bounds = layout.bounds();
        let palette = theme.extended_palette();
        let track = Rectangle {
            x: bounds.x,
            y: bounds.y + bounds.height / 2.0 - 2.0,
            width: bounds.width,
            height: 4.0,
        };
        renderer.fill_quad(
            renderer::Quad {
                bounds: track,
                border: Border::default().rounded(2.0),
                ..renderer::Quad::default()
            },
            palette.background.strong.color,
        );
        let count = self.ticks.len();
        for (index, tick) in self.ticks.iter().enumerate() {
            let x = bounds.x + position_of(index, bounds.width, count);
            let colour: Color = match tick {
                Tick::Passed => palette.secondary.strong.color,
                Tick::Failed => palette.danger.base.color,
            };
            let height = if *tick == Tick::Failed { 16.0 } else { 10.0 };
            renderer.fill_quad(
                renderer::Quad {
                    bounds: Rectangle {
                        x: (x - 1.0).clamp(bounds.x, bounds.x + bounds.width - 2.0),
                        y: bounds.y + (bounds.height - height) / 2.0,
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
                        x: (x - 6.0).clamp(bounds.x, bounds.x + bounds.width - 12.0),
                        y: bounds.y + bounds.height / 2.0 - 6.0,
                        width: 12.0,
                        height: 12.0,
                    },
                    border: Border::default().rounded(6.0),
                    ..renderer::Quad::default()
                },
                palette.primary.base.color,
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
        let count = self.ticks.len();
        let select = |state: &mut State, x: f32, shell: &mut Shell<'_, Message>| {
            let index = index_at(x - bounds.x, bounds.width, count);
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
            Event::Mouse(mouse::Event::CursorMoved { position }) if state.dragging => {
                select(state, position.x, shell);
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
}
