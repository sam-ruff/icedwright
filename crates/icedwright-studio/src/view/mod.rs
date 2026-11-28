//! Studio's window: iced-cube's sidebar of modes beside the mode's page, which has a header,
//! a body and a status bar. Below the sidebar's breakpoint the sidebar becomes a drawer, and
//! pages that show steps switch to a narrow layout.

mod headed;
mod others;
mod parts;
mod steps;
mod trace;

use iced::widget::{
    Space, center, column, container, mouse_area, opaque, responsive, row, stack, text,
};
use iced::{Alignment, Element, Length};
use iced_cube::lucide;
use iced_cube::navigation::sidebar;
use iced_cube::primitives::button::Variant;
use icedwright_probe::{role, semantic};

use crate::keys::{BINDINGS, Scope};
use crate::studio::{Appearance, Message, Mode, Studio};
use crate::style::{self, MONO, metric, size, space};

/// What a page puts in the shell.
pub(crate) struct Page<'a> {
    /// The heading.
    pub title: String,
    /// The line beneath it.
    pub subtitle: Option<String>,
    /// Badges beside the heading.
    pub badges: Vec<Element<'a, Message>>,
    /// Controls at the right of the header.
    pub actions: Vec<Element<'a, Message>>,
    /// The page.
    pub body: Element<'a, Message>,
    /// What the status bar says at its right: the page's live state, such as the selected
    /// step.
    pub status: Option<String>,
    /// Whether the body runs to the window's edges, for pages split into regions.
    pub flush: bool,
}

impl<'a> Page<'a> {
    pub(crate) fn new(title: impl Into<String>, body: impl Into<Element<'a, Message>>) -> Self {
        Self {
            title: title.into(),
            subtitle: None,
            badges: Vec::new(),
            actions: Vec::new(),
            body: body.into(),
            status: None,
            flush: false,
        }
    }

    pub(crate) fn status(mut self, status: impl Into<String>) -> Self {
        self.status = Some(status.into());
        self
    }

    pub(crate) fn flush(mut self) -> Self {
        self.flush = true;
        self
    }

    pub(crate) fn subtitle(mut self, subtitle: impl Into<String>) -> Self {
        self.subtitle = Some(subtitle.into());
        self
    }

    pub(crate) fn actions(mut self, actions: Vec<Element<'a, Message>>) -> Self {
        self.actions = actions;
        self
    }

    pub(crate) fn badges(mut self, badges: Vec<Element<'a, Message>>) -> Self {
        self.badges = badges;
        self
    }
}

impl Studio {
    /// The window.
    pub fn view(&self) -> Element<'_, Message> {
        let content = responsive(move |size| self.content(size.width));
        let nav = sidebar::sidebar(&self.nav)
            .header(brand())
            .footer(self.sidebar_footer())
            .content(content)
            .trigger(false)
            .breakpoint(metric::NARROW)
            .on_event(Message::Nav);
        let window = semantic(container(nav).style(style::app))
            .role(role::Navigation)
            .name("Modes");
        if !self.shortcuts {
            return window.into();
        }
        stack![window, self.shortcuts_panel()].into()
    }

    /// The page beside the sidebar, laid out for a content area `width` wide.
    fn content(&self, width: f32) -> Element<'_, Message> {
        let narrow = width < metric::NARROW;
        let inner = width - 2.0 * if narrow { space::MD } else { space::LG };
        let page = match self.mode {
            Mode::Trace => self.trace_page(inner),
            Mode::Headed => self.headed_page(inner),
            Mode::Inspector => self.inspector_page(inner),
            Mode::Recorder => self.recorder_page(),
            Mode::Review => self.review_page(inner),
            Mode::Coverage => self.coverage_page(inner),
        };
        let Page {
            title,
            subtitle,
            badges,
            actions,
            body,
            status,
            flush,
        } = page;
        let gutter = if narrow { space::MD } else { space::LG };
        let padding = if flush {
            iced::Padding::ZERO
        } else {
            iced::Padding::from([space::MD, gutter])
        };
        column![
            header(title, subtitle, badges, actions, narrow, width),
            parts::rule(),
            container(body)
                .padding(padding)
                .width(Length::Fill)
                .height(Length::Fill),
            parts::rule(),
            self.status_bar(status, narrow, width),
        ]
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    }

    fn status_bar(&self, status: Option<String>, narrow: bool, width: f32) -> Element<'_, Message> {
        let link = |label: &'static str, message: Message| {
            semantic(
                iced::widget::button(text(label).size(size::CAPTION))
                    .padding([0.0, space::XS])
                    .style(iced::widget::button::text)
                    .on_press(message),
            )
            .role(role::Button)
            .name(label)
        };
        let left: Element<'_, Message> = match &self.notice {
            Some(notice) => {
                let tone = notice.tone;
                let mut line = row![
                    container(
                        semantic(
                            text(notice.text.clone())
                                .size(size::CAPTION)
                                .style(style::toned(tone))
                                .wrapping(iced::widget::text::Wrapping::None)
                        )
                        .role(role::Status)
                        .name(notice.text.clone())
                    )
                    .clip(true),
                ]
                .spacing(space::XS)
                .align_y(Alignment::Center);
                if let Some(path) = &notice.path {
                    let folder = path.parent().map_or_else(|| path.clone(), Into::into);
                    line = line
                        .push(link("Open folder", Message::OpenFolder(folder)))
                        .push(link(
                            "Copy path",
                            Message::CopyText(path.display().to_string()),
                        ));
                }
                line.push(link("Dismiss", Message::Dismiss)).into()
            }
            None => Space::new().into(),
        };
        let mut right = row![].spacing(space::MD).align_y(Alignment::Center);
        if let Some(status) = status {
            let room = width * if narrow { 0.55 } else { 0.45 };
            let shown =
                parts::ellipsize_middle(&status, parts::chars_in(room, size::CAPTION, true));
            right = right.push(
                semantic(
                    text(shown)
                        .size(size::CAPTION)
                        .font(MONO)
                        .wrapping(iced::widget::text::Wrapping::None),
                )
                .role(role::Status)
                .name(status),
            );
        }
        right = right.push(
            semantic(
                iced::widget::button(
                    row![parts::kbd("?"), text("Shortcuts").size(size::CAPTION)]
                        .spacing(space::XS)
                        .align_y(Alignment::Center),
                )
                .padding(0)
                .style(iced::widget::button::text)
                .on_press(Message::ToggleShortcuts),
            )
            .role(role::Button)
            .name("Show shortcuts"),
        );
        container(
            row![container(left).width(Length::Fill).clip(true), right]
                .spacing(space::MD)
                .align_y(Alignment::Center),
        )
        .padding([0.0, if narrow { space::MD } else { space::LG }])
        .height(Length::Fixed(metric::STATUS))
        .center_y(Length::Fixed(metric::STATUS))
        .width(Length::Fill)
        .style(style::status_bar)
        .into()
    }

    fn sidebar_footer(&self) -> Element<'_, Message> {
        let (glyph, label) = match self.appearance {
            Appearance::Light => (lucide!(Moon), "Dark theme"),
            Appearance::Dark => (lucide!(Sun), "Light theme"),
        };
        parts::hinted(
            label,
            Some(glyph),
            Variant::Ghost,
            crate::keys::hint("Switch light and dark"),
            Some(Message::ToggleTheme),
        )
    }

    fn shortcuts_panel(&self) -> Element<'_, Message> {
        let mut groups = column![].spacing(space::LG);
        for scope in [Scope::Global, Scope::Steps, Scope::Headed] {
            let mut lines = column![parts::eyebrow(scope.label())].spacing(space::XS);
            for binding in BINDINGS.iter().filter(|b| b.scope == scope) {
                lines = lines.push(
                    semantic(
                        row![
                            container(text(binding.action).size(size::BODY)).width(Length::Fill),
                            parts::kbd(binding.keys),
                        ]
                        .spacing(space::MD)
                        .align_y(Alignment::Center),
                    )
                    .role(role::ListItem)
                    .name(format!("{}: {}", binding.action, binding.keys)),
                );
            }
            groups = groups.push(lines);
        }
        let card = container(
            column![
                row![
                    parts::title("Keyboard shortcuts"),
                    Space::new().width(Length::Fill),
                    parts::action(
                        "Close",
                        Some(lucide!(X)),
                        Variant::Ghost,
                        Some(Message::ToggleShortcuts)
                    ),
                ]
                .align_y(Alignment::Center),
                iced::widget::scrollable(groups).height(Length::Shrink),
            ]
            .spacing(space::MD),
        )
        .padding(space::LG)
        .max_width(460.0)
        .style(style::panel);
        let dialog = semantic(card).role(role::Dialog).name("Keyboard shortcuts");
        let scrim = mouse_area(
            container(Space::new())
                .width(Length::Fill)
                .height(Length::Fill)
                .style(|theme: &iced::Theme| container::Style {
                    background: Some(iced::Background::Color(iced::Color {
                        a: if iced_cube::theme::Tokens::of(theme).is_dark {
                            0.6
                        } else {
                            0.35
                        },
                        ..iced::Color::BLACK
                    })),
                    ..container::Style::default()
                }),
        )
        .on_press(Message::ToggleShortcuts);
        stack![scrim, center(opaque(dialog)).padding(space::LG)].into()
    }
}

/// The page header: the heading and its badges at the left, the page's controls at the right,
/// wrapping under the heading when the window is narrow.
fn header<'a>(
    title: String,
    subtitle: Option<String>,
    badges: Vec<Element<'a, Message>>,
    actions: Vec<Element<'a, Message>>,
    narrow: bool,
    width: f32,
) -> Element<'a, Message> {
    let title_room = if narrow { width - 140.0 } else { width * 0.5 };
    let title = parts::ellipsize(&title, parts::chars_in(title_room, size::HEADING, false));
    let mut first = row![parts::heading(title)]
        .spacing(space::SM)
        .align_y(Alignment::Center);
    for badge in badges {
        first = first.push(badge);
    }
    let mut lead = column![first.wrap()].spacing(0);
    if let Some(subtitle) = subtitle {
        lead = lead.push(
            text(subtitle)
                .size(size::CAPTION)
                .style(style::muted)
                .wrapping(iced::widget::text::Wrapping::None),
        );
    }
    let controls = semantic(
        row(actions)
            .spacing(space::SM)
            .align_y(Alignment::Center)
            .wrap(),
    )
    .role(role::Toolbar)
    .name("Page actions");
    let body: Element<'a, Message> = if narrow {
        // Narrow, the sidebar is a drawer and its button sits in the header beside the title,
        // so the title stays in the top bar.
        let trigger = sidebar::trigger(Some(Message::Nav(sidebar::Event::Toggle)));
        let top = row![
            semantic(trigger).role(role::Button).name("Toggle sidebar"),
            container(lead).width(Length::Fill).clip(true)
        ]
        .spacing(space::SM)
        .align_y(Alignment::Center);
        column![top, controls].spacing(space::SM).into()
    } else {
        row![container(lead).width(Length::Fill).clip(true), controls]
            .spacing(space::MD)
            .align_y(Alignment::Center)
            .into()
    };
    container(body)
        .padding([space::SM, if narrow { space::MD } else { space::LG }])
        .width(Length::Fill)
        .height(if narrow {
            Length::Shrink
        } else {
            Length::Fixed(metric::HEADER)
        })
        .center_y(if narrow {
            Length::Shrink
        } else {
            Length::Fixed(metric::HEADER)
        })
        .style(style::header)
        .into()
}

fn brand<'a>() -> Element<'a, Message> {
    row![
        parts::toned_icon(lucide!(Film), 20.0, style::Tone::Info),
        column![
            text("icedwright")
                .size(size::BODY)
                .font(iced_cube::theme::semibold()),
            text("studio").size(size::CAPTION).style(style::muted),
        ],
    ]
    .spacing(space::SM)
    .align_y(Alignment::Center)
    .padding([space::XS, space::XS])
    .into()
}
