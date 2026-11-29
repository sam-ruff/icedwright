//! Single-line text that ends in an ellipsis where it stops fitting the width it is laid out
//! in, measured with the text's own font rather than estimated. iced-cube has the same widget
//! for its tables but keeps it private; it lives here, drawn the same way, until iced-cube
//! exports it (`docs/plan/upstream.md`).

use std::borrow::Cow;

use iced::advanced::layout::{self, Layout};
use iced::advanced::text::{self as core_text, Paragraph, paragraph};
use iced::advanced::widget::{Operation, Tree, Widget, text as text_widget, tree};
use iced::advanced::{Text, renderer};
use iced::alignment::Vertical;
use iced::widget::text::{self, LineHeight, Shaping, Wrapping};
use iced::{Color, Element, Font, Length, Pixels, Rectangle, Renderer, Size, Theme, mouse};

/// The character that ends shortened text.
const MARK: char = '\u{2026}';

/// `content` as it fits in `max` pixels, cut at a character boundary and ended with
/// [`MARK`] when it is too wide. `measure` gives a string's width.
#[must_use]
pub fn fit<'a>(content: &'a str, max: f32, measure: impl Fn(&str) -> f32) -> Cow<'a, str> {
    if measure(content) <= max + 0.5 {
        return Cow::Borrowed(content);
    }
    let ends: Vec<usize> = content
        .char_indices()
        .map(|(index, _)| index)
        .skip(1)
        .collect();
    let shortened = |count: usize| {
        let end = ends.get(count).copied().unwrap_or(content.len());
        let mut cut = content.get(..end).unwrap_or_default().trim_end().to_owned();
        cut.push(MARK);
        cut
    };
    let (mut low, mut high) = (0, ends.len());
    while low < high {
        let middle = (low + high).div_ceil(2);
        if measure(&shortened(middle)) <= max + 0.5 {
            low = middle;
        } else {
            high = middle - 1;
        }
    }
    let best = shortened(low);
    if low == 0 && measure(&best) > max + 0.5 {
        let mark = MARK.to_string();
        if measure(&mark) > max + 0.5 {
            return Cow::Borrowed("");
        }
        return Cow::Owned(mark);
    }
    Cow::Owned(best)
}

type Colour<'a> = Box<dyn Fn(&Theme) -> Color + 'a>;

/// Text on one line, shortened with an ellipsis to the width it gets.
pub struct Ellipsis<'a> {
    content: Cow<'a, str>,
    size: f32,
    font: Font,
    width: Length,
    colour: Option<Colour<'a>>,
}

impl std::fmt::Debug for Ellipsis<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Ellipsis")
            .field("content", &self.content)
            .finish_non_exhaustive()
    }
}

/// `content` at `size` in `font`, filling the width it is given and ending in an ellipsis
/// when it does not fit.
pub fn ellipsis<'a>(content: impl Into<Cow<'a, str>>, size: f32, font: Font) -> Ellipsis<'a> {
    Ellipsis {
        content: content.into(),
        size,
        font,
        width: Length::Fill,
        colour: None,
    }
}

impl<'a> Ellipsis<'a> {
    /// Takes only the width the text needs, up to what it is given, instead of filling it.
    pub fn shrink(mut self) -> Self {
        self.width = Length::Shrink;
        self
    }

    /// The text's colour, from the theme.
    pub fn colour(mut self, colour: impl Fn(&Theme) -> Color + 'a) -> Self {
        self.colour = Some(Box::new(colour));
        self
    }

    fn measure(&self, content: &str) -> f32 {
        <Renderer as core_text::Renderer>::Paragraph::with_text(Text {
            content,
            bounds: Size::INFINITE,
            size: Pixels(self.size),
            line_height: LineHeight::default(),
            font: self.font,
            align_x: text::Alignment::Default,
            align_y: Vertical::Top,
            shaping: Shaping::Advanced,
            wrapping: Wrapping::None,
        })
        .min_width()
    }
}

/// The paragraph, and the shortened text for the last content and width.
#[derive(Default)]
struct State {
    paragraph: paragraph::Plain<<Renderer as core_text::Renderer>::Paragraph>,
    fitted: Option<(String, f32, String)>,
}

impl<Message> Widget<Message, Theme, Renderer> for Ellipsis<'_> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn size(&self) -> Size<Length> {
        Size::new(self.width, Length::Shrink)
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let state = tree.state.downcast_mut::<State>();
        let max = limits.max().width;
        let cached = state
            .fitted
            .as_ref()
            .filter(|(source, width, _)| source == self.content.as_ref() && *width == max);
        let shown = match cached {
            Some((_, _, shown)) => shown.clone(),
            None => {
                let shown = fit(&self.content, max, |value| self.measure(value)).into_owned();
                state.fitted = Some((self.content.to_string(), max, shown.clone()));
                shown
            }
        };
        text_widget::layout(
            &mut state.paragraph,
            renderer,
            limits,
            &shown,
            text_widget::Format {
                width: self.width,
                height: Length::Shrink,
                size: Some(Pixels(self.size)),
                font: Some(self.font),
                line_height: LineHeight::default(),
                align_x: text::Alignment::Default,
                align_y: Vertical::Top,
                shaping: Shaping::Advanced,
                wrapping: Wrapping::None,
            },
        )
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_ref::<State>();
        text_widget::draw(
            renderer,
            style,
            layout.bounds(),
            state.paragraph.raw(),
            text::Style {
                color: self.colour.as_ref().map(|colour| colour(theme)),
            },
            viewport,
        );
    }

    fn operate(
        &mut self,
        _tree: &mut Tree,
        layout: Layout<'_>,
        _renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        operation.text(None, layout.bounds(), &self.content);
    }
}

impl<'a, Message: 'a> From<Ellipsis<'a>> for Element<'a, Message> {
    fn from(ellipsis: Ellipsis<'a>) -> Self {
        Element::new(ellipsis)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every character is ten pixels wide.
    fn width(value: &str) -> f32 {
        value.chars().count() as f32 * 10.0
    }

    #[test]
    fn text_that_fits_is_left_whole() {
        assert!(matches!(fit("Invoices", 200.0, width), Cow::Borrowed(_)));
    }

    #[test]
    fn long_text_keeps_the_longest_prefix_that_fits() {
        let shown = fit("role=button[name=\"Add\"]", 60.0, width);
        assert_eq!(shown, "role=\u{2026}");
        assert_eq!(fit("Tax year 2026", 50.0, width), "Tax\u{2026}");
        assert_eq!(fit("Report", 10.0, width), "\u{2026}");
        assert_eq!(fit("Report", 5.0, width), "", "not even the ellipsis fits");
    }
}
