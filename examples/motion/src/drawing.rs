//! The canvas programs: the dashboard chart and the spinner.

use std::f32::consts::TAU;

use iced::mouse;
use iced::widget::canvas::{self, Frame, Geometry, Path, Stroke};
use iced::{Color, Point, Rectangle, Renderer, Size, Theme};

/// Bars that grow to their values as `progress` goes from 0 to 1.
#[derive(Debug, Clone, PartialEq)]
pub struct Chart {
    /// Each bar's value, from 0 to 1.
    pub values: Vec<f32>,
    /// How far the bars have grown, from 0 to 1.
    pub progress: f32,
    /// The bars' colour.
    pub accent: Color,
}

impl<Message> canvas::Program<Message> for Chart {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let count = self.values.len().max(1) as f32;
        let slot = bounds.width / count;
        let progress = self.progress.clamp(0.0, 1.0);
        for (index, value) in self.values.iter().enumerate() {
            let height = bounds.height * value.clamp(0.0, 1.0) * progress;
            let x = slot * index as f32 + slot * 0.15;
            frame.fill_rectangle(
                Point::new(x, bounds.height - height),
                Size::new(slot * 0.7, height),
                self.accent,
            );
        }
        vec![frame.into_geometry()]
    }
}

/// An arc that turns with `turns`, a fraction of a full turn.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spinner {
    /// How far round the arc has turned.
    pub turns: f32,
    /// The arc's colour.
    pub accent: Color,
}

impl<Message> canvas::Program<Message> for Spinner {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let radius = bounds.width.min(bounds.height) / 2.0 - 3.0;
        let start = self.turns.fract() * TAU;
        let arc = Path::new(|path| {
            path.arc(canvas::path::Arc {
                center: frame.center(),
                radius,
                start_angle: iced::Radians(start),
                end_angle: iced::Radians(start + TAU * 0.75),
            });
        });
        frame.stroke(
            &arc,
            Stroke::default().with_width(4.0).with_color(self.accent),
        );
        vec![frame.into_geometry()]
    }
}
