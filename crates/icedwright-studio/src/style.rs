//! Studio's design tokens on top of iced-cube's: one spacing scale on a 4 px grid, five type
//! sizes, the semantic colours for outcomes, and the surfaces every page is built from. Views
//! take every size and colour from here, so light and dark stay consistent.

use iced::widget::{container, text};
use iced::{Background, Border, Color, Font, Shadow, Theme, Vector, color};
use iced_cube::theme::{Config, Tokens, mix};

/// Spacing on a 4 px grid.
pub mod space {
    /// Hairline gaps inside dense rows.
    pub const XXS: f32 = 2.0;
    /// Between an icon and its label.
    pub const XS: f32 = 4.0;
    /// Between controls in a group.
    pub const SM: f32 = 8.0;
    /// Padding inside panels.
    pub const MD: f32 = 12.0;
    /// Between groups.
    pub const LG: f32 = 16.0;
    /// Around a page.
    pub const XL: f32 = 24.0;
}

/// Type sizes. Studio is a dense tool, so headings stop at 20.
pub mod size {
    /// Captions, keyboard hints and badges.
    pub const CAPTION: f32 = 12.0;
    /// Code, locators and tree rows.
    pub const CODE: f32 = 13.0;
    /// Body text and controls.
    pub const BODY: f32 = 14.0;
    /// Panel titles.
    pub const TITLE: f32 = 16.0;
    /// Page headings.
    pub const HEADING: f32 = 20.0;
}

/// Fixed sizes of studio's parts.
pub mod metric {
    /// The page header's height.
    pub const HEADER: f32 = 56.0;
    /// The status bar's height.
    pub const STATUS: f32 = 28.0;
    /// A row in the actions list.
    pub const ROW: f32 = 36.0;
    /// Below this content width a page switches to its narrow layout.
    pub const NARROW: f32 = 760.0;
    /// Below this width the step viewer shows one pane at a time.
    pub const STEPS_NARROW: f32 = 640.0;
    /// Below this width a pane's toolbar stacks its groups.
    pub const NARROW_TOOLBAR: f32 = 680.0;
    /// The smallest window studio lays out for.
    pub const MIN_WIDTH: f32 = 360.0;
    /// The smallest window height studio lays out for.
    pub const MIN_HEIGHT: f32 = 480.0;
}

/// The monospace face the harness bundles, for code, locators and tree rows.
pub const MONO: Font = Font::with_name("JetBrains Mono");

/// Studio's light theme: iced-cube's, on a faintly tinted page with an indigo primary.
#[must_use]
pub fn light() -> Theme {
    Config::light()
        .name("icedwright studio light")
        .background(color!(0xf6f7f9))
        .foreground(color!(0x111827))
        .primary(color!(0x4f46e5))
        .accent(color!(0xeef0fb))
        .border(color!(0xe3e6ec))
        .build()
}

/// Studio's dark theme: a deep blue-black rather than grey, with the indigo lifted so it reads.
#[must_use]
pub fn dark() -> Theme {
    Config::dark()
        .name("icedwright studio dark")
        .background(color!(0x0e1118))
        .foreground(color!(0xe6e8ef))
        .primary(color!(0x8b93ff))
        .accent(color!(0x1c2130))
        .build()
}

/// What a step or a test came to, which decides its colour and icon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    /// Passed.
    Success,
    /// Failed or panicked.
    Danger,
    /// Waiting on a person, or worth a look.
    Warning,
    /// Running, or plain information.
    Info,
    /// Nothing to report.
    Neutral,
}

impl Tone {
    /// The tone's colour in `theme`, dimmed a little in dark themes so it never glares.
    #[must_use]
    pub fn colour(self, theme: &Theme) -> Color {
        let tokens = Tokens::of(theme);
        let colour = match self {
            Tone::Success => tokens.success,
            Tone::Danger => tokens.destructive_text,
            Tone::Warning => tokens.warning,
            Tone::Info => tokens.primary,
            Tone::Neutral => tokens.muted_foreground,
        };
        if tokens.is_dark {
            mix(colour, tokens.foreground, 0.12)
        } else {
            colour
        }
    }

    /// A faint wash of the tone, for row and banner backgrounds.
    #[must_use]
    pub fn wash(self, theme: &Theme) -> Color {
        let tokens = Tokens::of(theme);
        let amount = if tokens.is_dark { 0.18 } else { 0.10 };
        mix(tokens.background, self.colour(theme), amount)
    }
}

/// Muted secondary text.
pub fn muted(theme: &Theme) -> text::Style {
    text::Style {
        color: Some(Tokens::of(theme).muted_foreground),
    }
}

/// Text in a tone's colour.
pub fn toned(tone: Tone) -> impl Fn(&Theme) -> text::Style {
    move |theme| text::Style {
        color: Some(tone.colour(theme)),
    }
}

/// The window behind every page.
pub fn app(theme: &Theme) -> container::Style {
    let tokens = Tokens::of(theme);
    container::Style {
        background: Some(Background::Color(tokens.background)),
        text_color: Some(tokens.foreground),
        ..container::Style::default()
    }
}

/// A raised panel: lighter than the page in dark themes, white with a soft shadow on the
/// tinted page in light ones.
pub fn panel(theme: &Theme) -> container::Style {
    let tokens = Tokens::of(theme);
    let background = surface(&tokens);
    container::Style {
        background: Some(Background::Color(background)),
        text_color: Some(tokens.foreground),
        border: Border {
            color: hairline(&tokens),
            width: 1.0,
            radius: iced_cube::theme::radius::LG.into(),
        },
        shadow: Shadow {
            color: Color {
                a: if tokens.is_dark { 0.0 } else { 0.05 },
                ..Color::BLACK
            },
            offset: Vector::new(0.0, 1.0),
            blur_radius: 3.0,
        },
        ..container::Style::default()
    }
}

/// A recessed area, such as the frame's backdrop or a code block.
pub fn well(theme: &Theme) -> container::Style {
    let tokens = Tokens::of(theme);
    container::Style {
        background: Some(Background::Color(mix(
            tokens.background,
            tokens.muted,
            if tokens.is_dark { 0.6 } else { 0.8 },
        ))),
        text_color: Some(tokens.foreground),
        border: Border {
            color: hairline(&tokens),
            width: 1.0,
            radius: iced_cube::theme::radius::MD.into(),
        },
        ..container::Style::default()
    }
}

/// The bar across the top of a page.
pub fn header(theme: &Theme) -> container::Style {
    let tokens = Tokens::of(theme);
    container::Style {
        background: Some(Background::Color(surface(&tokens))),
        text_color: Some(tokens.foreground),
        border: Border {
            color: hairline(&tokens),
            width: 0.0,
            radius: 0.0.into(),
        },
        ..container::Style::default()
    }
}

/// The status bar along the bottom.
pub fn status_bar(theme: &Theme) -> container::Style {
    let tokens = Tokens::of(theme);
    container::Style {
        background: Some(Background::Color(mix(tokens.background, tokens.muted, 0.7))),
        text_color: Some(tokens.muted_foreground),
        ..container::Style::default()
    }
}

/// A row in a list: the selected one carries the accent, a failing one a red wash.
pub fn row(selected: bool, hovered: bool, tone: Tone) -> impl Fn(&Theme) -> container::Style {
    move |theme| {
        let tokens = Tokens::of(theme);
        let background = match (selected, hovered, tone) {
            (true, _, _) => Some(mix(tokens.background, tokens.primary, 0.14)),
            (false, true, _) => Some(tokens.accent),
            (false, false, Tone::Danger) => Some(Tone::Danger.wash(theme)),
            _ => None,
        };
        container::Style {
            background: background.map(Background::Color),
            text_color: Some(tokens.foreground),
            border: Border {
                color: if selected {
                    tokens.primary
                } else {
                    Color::TRANSPARENT
                },
                width: if selected { 1.0 } else { 0.0 },
                radius: iced_cube::theme::radius::MD.into(),
            },
            ..container::Style::default()
        }
    }
}

/// A banner across a pane, washed in its tone with a stronger edge.
pub fn banner(tone: Tone) -> impl Fn(&Theme) -> container::Style {
    move |theme| container::Style {
        background: Some(Background::Color(tone.wash(theme))),
        text_color: Some(Tokens::of(theme).foreground),
        border: Border {
            color: mix(tone.wash(theme), tone.colour(theme), 0.5),
            width: 1.0,
            radius: iced_cube::theme::radius::MD.into(),
        },
        ..container::Style::default()
    }
}

/// A keyboard hint chip.
pub fn kbd(theme: &Theme) -> container::Style {
    let tokens = Tokens::of(theme);
    container::Style {
        background: Some(Background::Color(mix(tokens.background, tokens.muted, 0.9))),
        text_color: Some(tokens.muted_foreground),
        border: Border {
            color: hairline(&tokens),
            width: 1.0,
            radius: iced_cube::theme::radius::SM.into(),
        },
        ..container::Style::default()
    }
}

/// The underline of the selected tab, or nothing.
pub fn tab_indicator(selected: bool) -> impl Fn(&Theme) -> container::Style {
    move |theme| {
        let tokens = Tokens::of(theme);
        container::Style {
            background: selected.then_some(Background::Color(tokens.primary)),
            ..container::Style::default()
        }
    }
}

/// A one-pixel rule.
pub fn rule(theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(hairline(&Tokens::of(theme)))),
        ..container::Style::default()
    }
}

/// The colour of raised surfaces: panels, the header and the sidebar.
fn surface(tokens: &Tokens) -> Color {
    if tokens.is_dark {
        mix(tokens.background, tokens.foreground, 0.04)
    } else {
        Color::WHITE
    }
}

/// Borders that stay quiet in dark themes, as a low-opacity line rather than a bright one.
fn hairline(tokens: &Tokens) -> Color {
    if tokens.is_dark {
        Color {
            a: 0.10,
            ..tokens.foreground
        }
    } else {
        tokens.border
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spacing_sits_on_the_four_pixel_grid() {
        for gap in [space::XS, space::SM, space::MD, space::LG, space::XL] {
            assert_eq!(gap % 4.0, 0.0, "{gap}");
        }
        for metric in [metric::HEADER, metric::STATUS, metric::ROW] {
            assert_eq!(metric % 4.0, 0.0, "{metric}");
        }
    }

    #[test]
    fn outcome_colours_read_on_both_themes() {
        for theme in [light(), dark()] {
            let background = Tokens::of(&theme).background;
            for tone in [Tone::Success, Tone::Danger, Tone::Info] {
                let contrast = iced_cube::theme::contrast(tone.colour(&theme), background);
                assert!(contrast >= 3.0, "{tone:?} is {contrast} on {theme:?}");
            }
        }
    }
}
