//! The steps page: two focusable sliders whose steps sit unevenly along the track, the way a
//! timeline places steps by when they happened. "Moments" reports its step and "Frames" does
//! not. A press picks the nearest step; with focus, the arrows move a step and Home and End
//! go to the ends.

use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::operation::Focusable;
use iced::advanced::widget::{Operation, Tree, Widget, tree};
use iced::advanced::{Clipboard, Shell, renderer};
use iced::keyboard::{self, Key, key::Named};
use iced::widget::{column, text};
use iced::{Border, Element, Event, Fill, Length, Rectangle, Renderer, Size, Theme, mouse};
use icedwright_probe::{Annotation, Messages, report, role};

/// Where each step sits along the track, from 0 to 1.
pub const PLACES: [f32; 6] = [0.0, 0.04, 0.1, 0.55, 0.6, 1.0];

const HEIGHT: f32 = 24.0;
const HANDLE_RADIUS: f32 = 8.0;

/// What the steps page reacts to.
#[derive(Debug, Clone, Messages)]
pub enum StepsMessage {
    /// A step was picked on "Moments".
    Moment(usize),
    /// A step was picked on "Frames".
    Frame(usize),
}

/// The steps page's state.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Steps {
    moment: usize,
    frame: usize,
}

impl Steps {
    /// The step picked on "Moments".
    #[must_use]
    pub fn moment(&self) -> usize {
        self.moment
    }

    /// The step picked on "Frames".
    #[must_use]
    pub fn frame(&self) -> usize {
        self.frame
    }

    pub(crate) fn update(&mut self, message: StepsMessage) {
        match message {
            StepsMessage::Moment(step) => self.moment = step,
            StepsMessage::Frame(step) => self.frame = step,
        }
    }

    pub(crate) fn view(&self) -> Element<'_, StepsMessage> {
        column![
            text("Moments"),
            Element::new(StepSlider {
                name: "Moments",
                current: self.moment,
                stepped: true,
                on_pick: StepsMessage::Moment,
            }),
            text("Frames"),
            Element::new(StepSlider {
                name: "Frames",
                current: self.frame,
                stepped: false,
                on_pick: StepsMessage::Frame,
            }),
        ]
        .spacing(12)
        .width(Fill)
        .into()
    }
}

/// The step whose place is nearest `fraction` of the way along the track.
#[must_use]
pub fn nearest(fraction: f32) -> usize {
    PLACES
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| (*a - fraction).abs().total_cmp(&(*b - fraction).abs()))
        .map_or(0, |(index, _)| index)
}

/// The step a key moves to from `current`, if the key moves the slider.
#[must_use]
pub fn keyed(key: Named, current: usize) -> Option<usize> {
    let last = PLACES.len() - 1;
    match key {
        Named::ArrowRight => Some((current + 1).min(last)),
        Named::ArrowLeft => Some(current.saturating_sub(1)),
        Named::Home => Some(0),
        Named::End => Some(last),
        _ => None,
    }
}

/// The part of the bounds the steps map onto, inset so the handle stays inside.
fn track(bounds: Rectangle) -> Rectangle {
    Rectangle {
        x: bounds.x + HANDLE_RADIUS,
        width: (bounds.width - 2.0 * HANDLE_RADIUS).max(0.0),
        ..bounds
    }
}

#[derive(Debug, Default)]
struct State {
    focused: bool,
}

impl Focusable for State {
    fn is_focused(&self) -> bool {
        self.focused
    }

    fn focus(&mut self) {
        self.focused = true;
    }

    fn unfocus(&mut self) {
        self.focused = false;
    }
}

struct StepSlider {
    name: &'static str,
    current: usize,
    stepped: bool,
    on_pick: fn(usize) -> StepsMessage,
}

impl Widget<StepsMessage, Theme, Renderer> for StepSlider {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fixed(HEIGHT))
    }

    fn layout(
        &mut self,
        _tree: &mut Tree,
        _renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        layout::atomic(limits, Length::Fill, HEIGHT)
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        use iced::advanced::Renderer as _;

        let state = tree.state.downcast_ref::<State>();
        let palette = theme.extended_palette();
        let bounds = layout.bounds();
        let track = track(bounds);
        let middle = bounds.center_y();
        renderer.fill_quad(
            renderer::Quad {
                bounds: Rectangle::new(
                    iced::Point::new(track.x, middle - 1.0),
                    Size::new(track.width, 2.0),
                ),
                ..renderer::Quad::default()
            },
            palette.background.strong.color,
        );
        for place in PLACES {
            renderer.fill_quad(
                renderer::Quad {
                    bounds: Rectangle::new(
                        iced::Point::new(track.x + track.width * place - 1.0, middle - 6.0),
                        Size::new(2.0, 12.0),
                    ),
                    ..renderer::Quad::default()
                },
                palette.background.strong.color,
            );
        }
        let place = PLACES.get(self.current).copied().unwrap_or_default();
        let centre = track.x + track.width * place;
        let border = if state.focused {
            Border::default()
                .rounded(HANDLE_RADIUS)
                .width(2.0)
                .color(palette.primary.strong.color)
        } else {
            Border::default().rounded(HANDLE_RADIUS)
        };
        renderer.fill_quad(
            renderer::Quad {
                bounds: Rectangle::new(
                    iced::Point::new(centre - HANDLE_RADIUS, middle - HANDLE_RADIUS),
                    Size::new(2.0 * HANDLE_RADIUS, 2.0 * HANDLE_RADIUS),
                ),
                border,
                ..renderer::Quad::default()
            },
            palette.primary.base.color,
        );
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, StepsMessage>,
        _viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<State>();
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let bounds = layout.bounds();
                let Some(at) = cursor.position_over(bounds) else {
                    state.focused = false;
                    return;
                };
                state.focused = true;
                let track = track(bounds);
                let fraction = if track.width > 0.0 {
                    (at.x - track.x) / track.width
                } else {
                    0.0
                };
                shell.publish((self.on_pick)(nearest(fraction)));
                shell.capture_event();
            }
            Event::Keyboard(keyboard::Event::KeyPressed {
                key: Key::Named(key),
                ..
            }) if state.focused => {
                let Some(step) = keyed(*key, self.current) else {
                    return;
                };
                shell.publish((self.on_pick)(step));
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
        _renderer: &Renderer,
    ) -> mouse::Interaction {
        if cursor.is_over(layout.bounds()) {
            return mouse::Interaction::Pointer;
        }
        mouse::Interaction::default()
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        _renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        let bounds = layout.bounds();
        let (name, stepped) = (self.name, self.stepped);
        let current = self.current as f64;
        let last = (PLACES.len() - 1) as f64;
        report(operation, bounds, || {
            let annotation = Annotation::new()
                .role(role::Slider)
                .name(name)
                .range(current, 0.0..=last);
            if stepped {
                annotation.step(1.0)
            } else {
                annotation
            }
        });
        // Reported after the annotation at the same bounds, so the two become one node.
        operation.focusable(None, bounds, tree.state.downcast_mut::<State>());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_steps_are_not_evenly_spaced() {
        let even = 1.0 / (PLACES.len() - 1) as f32;
        assert!(
            PLACES
                .windows(2)
                .any(|pair| (pair[1] - pair[0] - even).abs() > 0.1)
        );
    }

    #[test]
    fn a_press_picks_the_nearest_step() {
        assert_eq!(nearest(0.0), 0);
        assert_eq!(nearest(0.08), 2);
        assert_eq!(nearest(0.6), 4);
        assert_eq!(nearest(0.9), 5);
    }

    #[test]
    fn keys_move_a_step_or_to_an_end() {
        assert_eq!(keyed(Named::ArrowRight, 2), Some(3));
        assert_eq!(keyed(Named::ArrowRight, 5), Some(5));
        assert_eq!(keyed(Named::ArrowLeft, 0), Some(0));
        assert_eq!(keyed(Named::Home, 3), Some(0));
        assert_eq!(keyed(Named::End, 1), Some(5));
        assert_eq!(keyed(Named::Enter, 1), None);
    }

    #[test]
    fn each_slider_keeps_its_own_step() {
        let mut steps = Steps::default();
        steps.update(StepsMessage::Moment(3));
        steps.update(StepsMessage::Frame(1));
        assert_eq!((steps.moment(), steps.frame()), (3, 1));
    }
}
