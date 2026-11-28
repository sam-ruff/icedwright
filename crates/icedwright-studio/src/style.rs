//! Studio's design tokens on top of iced-cube's: one spacing scale on a 4 px grid, five type
//! sizes, the semantic colours for outcomes, and the surfaces every page is built from. Views
//! take every size and colour from here, so light and dark stay consistent.

use iced::widget::{container, text};
use iced::{Background, Border, Color, Font, Theme, color};
use iced_cube::theme::{Config, Tokens, mix};

/// Spacing on a 4 px grid.
pub mod space {
    /// No gap, for rows that sit flush, such as a list's.
    pub const XXS: f32 = 0.0;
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

/// Type sizes. Studio is a dense tool, like a browser's devtools, so headings stop at 16.
pub mod size {
    /// Captions, keyboard hints and badges.
    pub const CAPTION: f32 = 12.0;
    /// Code, locators and tree rows.
    pub const CODE: f32 = 12.0;
    /// Body text and controls.
    pub const BODY: f32 = 13.0;
    /// Panel titles.
    pub const TITLE: f32 = 14.0;
    /// Page headings.
    pub const HEADING: f32 = 16.0;
}

/// Fixed sizes of studio's parts.
pub mod metric {
    /// The page header's height.
    pub const HEADER: f32 = 52.0;
    /// The status bar's height.
    pub const STATUS: f32 = 24.0;
    /// A row in the actions list.
    pub const ROW: f32 = 32.0;
    /// A strip of tabs and tools across a pane's top.
    pub const STRIP: f32 = 36.0;
    /// A row in a property list.
    pub const PROPERTY: f32 = 24.0;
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
        .background(color!(0xf9fafb))
        .foreground(color!(0x030712))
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
    /// The tone's colour in `theme`, moved towards the text colour until it reads at WCAG AA
    /// on every surface studio draws text on.
    #[must_use]
    pub fn colour(self, theme: &Theme) -> Color {
        let tokens = Tokens::of(theme);
        let colour = match self {
            Tone::Success => tokens.success,
            Tone::Danger => tokens.destructive_text,
            Tone::Warning => tokens.warning,
            Tone::Info => tokens.primary,
            Tone::Neutral => return muted_ink(&tokens),
        };
        legible(colour, &tokens)
    }

    /// A faint wash of the tone, for row and banner backgrounds.
    #[must_use]
    pub fn wash(self, theme: &Theme) -> Color {
        let tokens = Tokens::of(theme);
        let amount = if tokens.is_dark { 0.14 } else { 0.08 };
        mix(tokens.background, self.colour(theme), amount)
    }
}

/// The contrast every piece of text keeps: WCAG AA for normal text, with a little room.
const LEGIBLE: f32 = 4.6;

/// The surfaces text can sit on that are furthest from the page: the darkest in a light
/// theme, the lightest in a dark one. A colour that reads on these and on the page reads on
/// every surface between.
fn extremes(tokens: &Tokens) -> [Color; 3] {
    let far = if tokens.is_dark {
        mix(tokens.background, tokens.foreground, 0.08)
    } else {
        mix(tokens.background, tokens.muted, 0.9)
    };
    [tokens.background, far, selection(tokens)]
}

/// A selected row's background: the surface washed with the primary colour.
fn selection(tokens: &Tokens) -> Color {
    mix(
        surface(tokens),
        tokens.primary,
        if tokens.is_dark { 0.16 } else { 0.12 },
    )
}

/// `colour` moved towards the text colour, a step at a time, until it reads on every surface.
fn legible(colour: Color, tokens: &Tokens) -> Color {
    let reads = |c: Color| {
        extremes(tokens)
            .iter()
            .all(|surface| iced_cube::theme::contrast(c, *surface) >= LEGIBLE)
    };
    (0..=20)
        .map(|step| mix(colour, tokens.foreground, step as f32 * 0.05))
        .find(|c| reads(*c))
        .unwrap_or(tokens.foreground)
}

/// Secondary text: quieter than the text colour but still at WCAG AA.
#[must_use]
pub fn muted_ink(tokens: &Tokens) -> Color {
    legible(mix(tokens.foreground, tokens.background, 0.45), tokens)
}

/// Muted secondary text.
pub fn muted(theme: &Theme) -> text::Style {
    text::Style {
        color: Some(muted_ink(&Tokens::of(theme))),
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
        background: Some(Background::Color(surface(&tokens))),
        text_color: Some(tokens.foreground),
        ..container::Style::default()
    }
}

/// A region of a page: the one surface every page is drawn on, with no edge of its own.
/// Regions are told apart by hairline dividers between them.
pub fn panel(theme: &Theme) -> container::Style {
    let tokens = Tokens::of(theme);
    container::Style {
        background: Some(Background::Color(surface(&tokens))),
        text_color: Some(tokens.foreground),
        ..container::Style::default()
    }
}

/// The strip across a pane's top that holds its tabs and tools, a shade off the surface with
/// a hairline beneath.
pub fn strip(theme: &Theme) -> container::Style {
    let tokens = Tokens::of(theme);
    container::Style {
        background: Some(Background::Color(mix(
            surface(&tokens),
            tokens.muted,
            if tokens.is_dark { 0.25 } else { 0.35 },
        ))),
        text_color: Some(tokens.foreground),
        border: Border {
            color: hairline(&tokens),
            width: 0.0,
            radius: 0.0.into(),
        },
        ..container::Style::default()
    }
}

/// What a snapshot sits on: a quiet shade so the frame's own edge reads.
pub fn canvas(theme: &Theme) -> container::Style {
    let tokens = Tokens::of(theme);
    container::Style {
        background: Some(Background::Color(mix(
            tokens.background,
            tokens.muted,
            if tokens.is_dark { 0.2 } else { 0.4 },
        ))),
        text_color: Some(tokens.foreground),
        ..container::Style::default()
    }
}

/// A code block or other inset text: a faint shade, no edge.
pub fn well(theme: &Theme) -> container::Style {
    let tokens = Tokens::of(theme);
    container::Style {
        background: Some(Background::Color(mix(
            surface(&tokens),
            tokens.muted,
            if tokens.is_dark { 0.3 } else { 0.4 },
        ))),
        text_color: Some(tokens.foreground),
        border: Border {
            color: Color::TRANSPARENT,
            width: 0.0,
            radius: iced_cube::theme::radius::SM.into(),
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
        text_color: Some(muted_ink(&tokens)),
        ..container::Style::default()
    }
}

/// A row in a list: the selected one carries the accent, a failing one a red wash.
pub fn row(selected: bool, hovered: bool, tone: Tone) -> impl Fn(&Theme) -> container::Style {
    move |theme| {
        let tokens = Tokens::of(theme);
        let base = surface(&tokens);
        let background = match (selected, hovered, tone) {
            (true, _, _) => Some(selection(&tokens)),
            (false, true, _) => Some(mix(base, tokens.muted, 0.6)),
            (false, false, Tone::Danger | Tone::Warning) => Some(tone.wash(theme)),
            _ => None,
        };
        container::Style {
            background: background.map(Background::Color),
            text_color: Some(tokens.foreground),
            ..container::Style::default()
        }
    }
}

/// A banner across a pane, washed in its tone with a stronger edge.
pub fn banner(tone: Tone) -> impl Fn(&Theme) -> container::Style {
    move |theme| container::Style {
        background: Some(Background::Color(tone.wash(theme))),
        text_color: Some(Tokens::of(theme).foreground),
        ..container::Style::default()
    }
}

/// A keyboard hint chip.
pub fn kbd(theme: &Theme) -> container::Style {
    let tokens = Tokens::of(theme);
    container::Style {
        background: Some(Background::Color(mix(tokens.background, tokens.muted, 0.9))),
        text_color: Some(muted_ink(&tokens)),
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
        for gap in [
            space::XXS,
            space::XS,
            space::SM,
            space::MD,
            space::LG,
            space::XL,
        ] {
            assert_eq!(gap % 4.0, 0.0, "{gap}");
        }
        for metric in [metric::HEADER, metric::STATUS, metric::ROW] {
            assert_eq!(metric % 4.0, 0.0, "{metric}");
        }
    }

    /// Every surface text sits on, by name.
    fn surfaces(theme: &Theme) -> Vec<(&'static str, Color)> {
        let tokens = Tokens::of(theme);
        let back = |style: container::Style| match style.background {
            Some(Background::Color(colour)) => colour,
            _ => tokens.background,
        };
        vec![
            ("page", tokens.background),
            ("panel", back(panel(theme))),
            ("well", back(well(theme))),
            ("strip", back(strip(theme))),
            ("canvas", back(canvas(theme))),
            ("selected row", back(row(true, false, Tone::Neutral)(theme))),
            ("status bar", back(status_bar(theme))),
            ("keyboard chip", back(kbd(theme))),
            ("sidebar", sidebar_surface(&tokens)),
        ]
    }

    /// The sidebar's background, as iced-cube draws it.
    fn sidebar_surface(tokens: &Tokens) -> Color {
        if tokens.is_dark {
            mix(tokens.background, tokens.foreground, 0.04)
        } else {
            mix(tokens.background, tokens.muted, 0.5)
        }
    }

    #[test]
    fn all_text_meets_wcag_aa_on_every_surface_in_both_themes() {
        for theme in [light(), dark()] {
            let tokens = Tokens::of(&theme);
            let name = if tokens.is_dark { "dark" } else { "light" };
            // iced-cube draws its own muted text, such as the sidebar's group labels and
            // placeholders, only on the page, panels and the sidebar.
            for (surface, background) in surfaces(&theme)
                .into_iter()
                .filter(|(s, _)| ["page", "panel", "sidebar"].contains(s))
            {
                let contrast = iced_cube::theme::contrast(tokens.muted_foreground, background);
                assert!(
                    contrast >= 4.5,
                    "iced-cube's muted text is {contrast:.2} on the {surface} in {name}"
                );
            }
            let mut inks = vec![
                ("text", tokens.foreground),
                ("muted text", muted_ink(&tokens)),
            ];
            for tone in [
                Tone::Success,
                Tone::Danger,
                Tone::Warning,
                Tone::Info,
                Tone::Neutral,
            ] {
                inks.push(("tone", tone.colour(&theme)));
            }
            for (surface, background) in surfaces(&theme) {
                for (ink, colour) in &inks {
                    let contrast = iced_cube::theme::contrast(*colour, background);
                    assert!(
                        contrast >= 4.5,
                        "{ink} {colour:?} is {contrast:.2} on the {surface} in {name}"
                    );
                }
            }
            for tone in [Tone::Success, Tone::Danger, Tone::Warning, Tone::Info] {
                let contrast = iced_cube::theme::contrast(tone.colour(&theme), tone.wash(&theme));
                assert!(contrast >= 4.5, "{tone:?} is {contrast:.2} on its wash");
                let text = iced_cube::theme::contrast(tokens.foreground, tone.wash(&theme));
                assert!(text >= 4.5, "text is {text:.2} on the {tone:?} wash");
            }
        }
    }
}
