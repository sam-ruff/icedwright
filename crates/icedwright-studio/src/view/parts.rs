//! The pieces every page is built from: headers, panels, tab strips, buttons with keyboard
//! hints, list rows, and the empty, loading and error states. Each control carries a role and
//! a name, so studio's own tests find it the way a person would.

use iced::widget::{Space, column, container, row, scrollable, text};
use iced::{Alignment, Element, Length};
use iced_cube::feedback::alert::{self, alert};
use iced_cube::feedback::badge::{self, badge};
use iced_cube::feedback::spinner::spinner;
use iced_cube::icon::{Glyph, themed};
use iced_cube::primitives::button::{self, Variant, button};
use icedwright_probe::{role, semantic};

use crate::studio::Message;
use crate::style::{self, MONO, Tone, size, space};

/// An icon in the muted text colour.
pub fn icon<'a>(glyph: Glyph, size: f32) -> Element<'a, Message> {
    themed(glyph, size, 1.0, |theme| {
        iced_cube::theme::Tokens::of(theme).muted_foreground
    })
    .into()
}

/// An icon in a tone's colour.
pub fn toned_icon<'a>(glyph: Glyph, size: f32, tone: Tone) -> Element<'a, Message> {
    themed(glyph, size, 1.0, move |theme| tone.colour(theme)).into()
}

/// The page heading, with what the page is for beneath it.
pub fn heading<'a>(title: String, subtitle: Option<String>) -> Element<'a, Message> {
    let name = title.clone();
    let title = semantic(
        text(title)
            .size(size::HEADING)
            .font(iced_cube::theme::semibold())
            .line_height(1.2),
    )
    .role(role::Heading)
    .name(name)
    .level(1);
    let mut stack = column![title].spacing(space::XXS);
    if let Some(subtitle) = subtitle {
        stack = stack.push(text(subtitle).size(size::CAPTION).style(style::muted));
    }
    stack.into()
}

/// A panel's title, a level below the page heading.
pub fn title<'a>(label: &'a str) -> Element<'a, Message> {
    semantic(
        text(label)
            .size(size::TITLE)
            .font(iced_cube::theme::semibold()),
    )
    .role(role::Heading)
    .name(label)
    .level(2)
    .into()
}

/// A small muted label over a group.
pub fn eyebrow<'a>(label: impl Into<String>) -> Element<'a, Message> {
    text(label.into().to_uppercase())
        .size(size::CAPTION)
        .font(iced_cube::theme::semibold())
        .style(style::muted)
        .into()
}

/// A keyboard hint chip.
pub fn kbd<'a>(keys: &'a str) -> Element<'a, Message> {
    container(text(keys).size(size::CAPTION - 1.0).font(MONO))
        .padding([1.0, space::XS + 1.0])
        .style(style::kbd)
        .into()
}

/// A labelled button with an icon. `hint` names the binding in [`crate::keys::BINDINGS`]
/// whose keys show beside the label; a button without a message is drawn disabled.
pub fn action<'a>(
    label: &'a str,
    glyph: Option<Glyph>,
    variant: Variant,
    message: Option<Message>,
) -> Element<'a, Message> {
    let disabled = message.is_none();
    let mut control = button(label)
        .variant(variant)
        .size(button::Size::Sm)
        .on_press_maybe(message);
    if let Some(glyph) = glyph {
        control = control.icon(glyph);
    }
    semantic(control)
        .role(role::Button)
        .name(label)
        .disabled(disabled)
        .into()
}

/// [`action`] with the keys of its binding shown after it.
pub fn hinted<'a>(
    label: &'a str,
    glyph: Option<Glyph>,
    variant: Variant,
    keys: Option<&'static str>,
    message: Option<Message>,
) -> Element<'a, Message> {
    let control = action(label, glyph, variant, message);
    let Some(keys) = keys else {
        return control;
    };
    row![control, kbd(keys)]
        .spacing(space::XS)
        .align_y(Alignment::Center)
        .into()
}

/// A tone's badge.
pub fn tone_badge<'a>(label: impl Into<String>, tone: Tone) -> Element<'a, Message> {
    let label = label.into();
    let variant = match tone {
        Tone::Success => badge::Variant::Success,
        Tone::Danger => badge::Variant::Destructive,
        Tone::Warning => badge::Variant::Warning,
        Tone::Info => badge::Variant::Default,
        Tone::Neutral => badge::Variant::Secondary,
    };
    semantic(badge(label.clone()).variant(variant))
        .role(role::Status)
        .name(label)
        .into()
}

/// A tab strip: each tab a button with an underline when selected.
pub fn tabs<'a, T: Copy + PartialEq + 'a>(
    name: &'a str,
    items: &[T],
    selected: T,
    label: impl Fn(T) -> &'static str,
    on_select: impl Fn(T) -> Message,
) -> Element<'a, Message> {
    let tabs: Vec<Element<'a, Message>> = items
        .iter()
        .map(|item| {
            let active = *item == selected;
            let label = label(*item);
            let caption = text(label).size(size::BODY).font(if active {
                iced_cube::theme::semibold()
            } else {
                iced_cube::theme::font()
            });
            let face = column![
                container(caption).padding([space::XS + 2.0, space::MD]),
                container(Space::new().height(2.0))
                    .width(Length::Fill)
                    .style(style::tab_indicator(active)),
            ]
            .width(Length::Shrink);
            let pressable = iced::widget::button(face)
                .padding(0)
                .style(move |theme: &iced::Theme, status| {
                    let tokens = iced_cube::theme::Tokens::of(theme);
                    let hovered = matches!(status, iced::widget::button::Status::Hovered);
                    iced::widget::button::Style {
                        background: (hovered && !active)
                            .then_some(iced::Background::Color(tokens.accent)),
                        text_color: if active {
                            tokens.foreground
                        } else {
                            tokens.muted_foreground
                        },
                        border: iced::Border::default().rounded(iced_cube::theme::radius::SM),
                        ..iced::widget::button::Style::default()
                    }
                })
                .on_press(on_select(*item));
            semantic(pressable)
                .role(role::Tab)
                .name(label)
                .selected(active)
                .into()
        })
        .collect();
    let strip = semantic(row(tabs).spacing(space::XXS).wrap())
        .role(role::TabList)
        .name(name);
    column![strip, rule()].into()
}

/// A segmented control: a row of small buttons, the chosen one filled.
pub fn segmented<'a, T: Copy + PartialEq + 'a>(
    name: &'a str,
    items: &[T],
    selected: T,
    label: impl Fn(T) -> &'static str,
    on_select: impl Fn(T) -> Message,
) -> Element<'a, Message> {
    let buttons: Vec<Element<'a, Message>> = items
        .iter()
        .map(|item| {
            let active = *item == selected;
            let label = label(*item);
            semantic(
                button(label)
                    .size(button::Size::Sm)
                    .variant(if active {
                        Variant::Secondary
                    } else {
                        Variant::Ghost
                    })
                    .on_press(on_select(*item)),
            )
            .role(role::Tab)
            .name(label)
            .selected(active)
            .into()
        })
        .collect();
    semantic(
        container(row(buttons).spacing(space::XXS))
            .padding(space::XXS)
            .style(style::well),
    )
    .role(role::TabList)
    .name(name)
    .into()
}

/// A one-pixel horizontal rule.
pub fn rule<'a>() -> Element<'a, Message> {
    container(Space::new().height(1.0))
        .width(Length::Fill)
        .style(style::rule)
        .into()
}

/// A raised panel holding `content`.
pub fn panel<'a>(content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    container(content)
        .padding(space::MD)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(style::panel)
        .into()
}

/// A panel with a title row over its content.
pub fn section<'a>(
    label: &'a str,
    trailing: Option<Element<'a, Message>>,
    content: impl Into<Element<'a, Message>>,
) -> Element<'a, Message> {
    let mut head = row![title(label), Space::new().width(Length::Fill)]
        .spacing(space::SM)
        .align_y(Alignment::Center);
    if let Some(trailing) = trailing {
        head = head.push(trailing);
    }
    let body = column![head, content.into()].spacing(space::SM);
    semantic(panel(body)).role(role::Region).name(label).into()
}

/// What a page or pane shows before it has anything: an icon, a line saying what goes here,
/// a line saying how to get it there, and the action that does it.
pub fn empty<'a>(
    glyph: Glyph,
    headline: &'a str,
    detail: impl Into<String>,
    action: Option<Element<'a, Message>>,
) -> Element<'a, Message> {
    let detail = detail.into();
    let mut stack = column![
        container(icon(glyph, 32.0))
            .padding(space::MD)
            .style(style::well),
        semantic(
            text(headline)
                .size(size::TITLE)
                .font(iced_cube::theme::semibold())
        )
        .role(role::Heading)
        .name(headline)
        .level(2),
        text(detail.clone())
            .size(size::BODY)
            .style(style::muted)
            .align_x(Alignment::Center),
    ]
    .spacing(space::SM)
    .align_x(Alignment::Center)
    .max_width(440.0);
    if let Some(action) = action {
        stack = stack.push(Space::new().height(space::XS)).push(action);
    }
    semantic(
        container(stack)
            .center_x(Length::Fill)
            .center_y(Length::Fill)
            .padding(space::XL),
    )
    .role(role::Region)
    .name(headline)
    .description(detail)
    .into()
}

/// A pane waiting on something: a spinner and what it waits for.
pub fn loading<'a>(what: impl Into<String>) -> Element<'a, Message> {
    let what = what.into();
    semantic(
        container(
            row![
                spinner(0.25),
                text(what.clone()).size(size::BODY).style(style::muted)
            ]
            .spacing(space::SM)
            .align_y(Alignment::Center),
        )
        .center_x(Length::Fill)
        .center_y(Length::Fill),
    )
    .role(role::Status)
    .name(what)
    .into()
}

/// An error across a pane: the first line as its title, the rest beneath it.
pub fn error<'a>(message: &str) -> Element<'a, Message> {
    let first = message.lines().next().unwrap_or_default().to_owned();
    let rest: Vec<&str> = message.lines().skip(1).collect();
    let mut banner = alert(first.clone()).variant(alert::Variant::Destructive);
    if !rest.is_empty() {
        banner = banner.description(rest.join("\n"));
    }
    semantic(banner)
        .role(role::Alert)
        .name(first)
        .description(message.to_owned())
        .into()
}

/// A test's failure in one line across the page, with a button to the step that failed. The
/// whole message is the alert's description, and the Call tab shows it in full.
pub fn failure<'a>(message: &str, show: Option<Message>) -> Element<'a, Message> {
    let first = message.lines().next().unwrap_or_default().to_owned();
    let mut line = row![
        toned_icon(iced_cube::lucide!(CircleX), 16.0, Tone::Danger),
        container(
            text(first.clone())
                .size(size::BODY)
                .font(iced_cube::theme::semibold())
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .width(Length::Fill)
        .clip(true),
    ]
    .spacing(space::SM)
    .align_y(Alignment::Center);
    if show.is_some() {
        line = line.push(action(
            "Show failing step",
            Some(iced_cube::lucide!(ChevronRight)),
            Variant::Ghost,
            show,
        ));
    }
    semantic(
        container(line)
            .padding([space::XS, space::MD])
            .width(Length::Fill)
            .style(style::banner(Tone::Danger)),
    )
    .role(role::Alert)
    .name(first)
    .description(message.to_owned())
    .into()
}

/// A softer notice across a pane, such as a hint about annotations.
pub fn hint<'a>(message: impl Into<String>) -> Element<'a, Message> {
    let message = message.into();
    semantic(alert(message.clone()).variant(alert::Variant::Info))
        .role(role::Status)
        .name(message)
        .into()
}

/// A short line in muted text.
pub fn quiet<'a>(message: impl Into<String>) -> Element<'a, Message> {
    let message = message.into();
    semantic(text(message.clone()).size(size::BODY).style(style::muted))
        .role(role::Text)
        .name(message)
        .into()
}

/// A status line others can read.
pub fn status<'a>(message: String) -> Element<'a, Message> {
    semantic(text(message.clone()).size(size::BODY))
        .role(role::Status)
        .name(message)
        .into()
}

/// A label and its value on one line, for property lists.
pub fn property<'a>(label: &'a str, value: impl Into<String>, mono: bool) -> Element<'a, Message> {
    let value = value.into();
    let shown = text(value.clone()).size(if mono { size::CODE } else { size::BODY });
    let shown = if mono { shown.font(MONO) } else { shown };
    semantic(
        row![
            container(text(label).size(size::BODY).style(style::muted)).width(Length::Fixed(112.0)),
            container(shown).width(Length::Fill),
        ]
        .spacing(space::SM)
        .align_y(Alignment::Start),
    )
    .role(role::Text)
    .name(format!("{label}: {value}"))
    .into()
}

/// Lines of code in a recessed block, scrolling when long.
pub fn code<'a>(name: &'a str, body: Element<'a, Message>) -> Element<'a, Message> {
    semantic(
        container(scrollable(container(body).padding(space::MD)).height(Length::Fill))
            .width(Length::Fill)
            .height(Length::Fill)
            .style(style::well),
    )
    .role(role::Region)
    .name(name)
    .into()
}

/// A list of plain rows, or what is shown when there are none.
pub fn rows<'a>(
    name: &'static str,
    items: Vec<Element<'a, Message>>,
    none: Element<'a, Message>,
) -> Element<'a, Message> {
    if items.is_empty() {
        return none;
    }
    scrollable(
        semantic(column(items).spacing(space::XXS).width(Length::Fill))
            .role(role::List)
            .name(name),
    )
    .height(Length::Fill)
    .into()
}

/// One row of a list: a leading icon, a main line, a muted second line and trailing text.
pub fn list_item<'a>(
    name: String,
    leading: Option<Element<'a, Message>>,
    main: Element<'a, Message>,
    trailing: Option<Element<'a, Message>>,
) -> Element<'a, Message> {
    let mut line = row![].spacing(space::SM).align_y(Alignment::Center);
    if let Some(leading) = leading {
        line = line.push(leading);
    }
    line = line.push(container(main).width(Length::Fill));
    if let Some(trailing) = trailing {
        line = line.push(trailing);
    }
    semantic(container(line).padding([space::XS, space::SM]))
        .role(role::ListItem)
        .name(name)
        .into()
}
