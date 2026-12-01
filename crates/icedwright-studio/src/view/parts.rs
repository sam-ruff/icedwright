//! The pieces every page is built from: headers, panels, tab strips, buttons with keyboard
//! hints, list rows, and the empty, loading and error states. Each control carries a role and
//! a name, so studio's own tests find it the way a person would.

use iced::widget::{Space, column, container, row, scrollable, text};
use iced::{Alignment, Element, Length};
use iced_cube::feedback::alert::{self, alert};
use iced_cube::feedback::badge::{self, badge};
use iced_cube::feedback::spinner::spinner;
use iced_cube::icon::{Glyph, themed};
use iced_cube::overlay::tooltip::Position;
use iced_cube::primitives::button::{self, Variant, button, icon_button};
use icedwright_probe::{role, semantic};

use crate::studio::Message;
use crate::style::{self, MONO, Tone, size, space};

/// An icon in the muted text colour.
pub fn icon<'a>(glyph: Glyph, size: f32) -> Element<'a, Message> {
    themed(glyph, size, 1.0, |theme| {
        style::muted_ink(&iced_cube::theme::Tokens::of(theme))
    })
    .into()
}

/// An icon in a tone's colour.
pub fn toned_icon<'a>(glyph: Glyph, size: f32, tone: Tone) -> Element<'a, Message> {
    themed(glyph, size, 1.0, move |theme| tone.colour(theme)).into()
}

/// The page heading.
pub fn heading<'a>(title: String) -> Element<'a, Message> {
    let name = title.clone();
    semantic(
        text(title)
            .size(size::HEADING)
            .font(iced_cube::theme::semibold())
            .line_height(1.2)
            .wrapping(iced::widget::text::Wrapping::None),
    )
    .role(role::Heading)
    .name(name)
    .level(1)
    .into()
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
    // A disabled filled button fades its fill into the page and reads as broken; drawn as
    // a secondary button it stays legible and still looks unavailable.
    let variant = match (disabled, variant) {
        (true, Variant::Primary | Variant::Destructive) => Variant::Secondary,
        (_, variant) => variant,
    };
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

/// [`action`] with the keys of its binding in its tooltip.
pub fn hinted<'a>(
    label: &'a str,
    glyph: Option<Glyph>,
    variant: Variant,
    keys: Option<&'static str>,
    message: Option<Message>,
) -> Element<'a, Message> {
    let control = action(label, glyph, variant, message);
    match keys {
        Some(keys) => tip(control, format!("{label}  {keys}")),
        None => control,
    }
}

/// `content` with `label` in a bubble beneath it while the pointer rests on it. It shows at
/// once rather than after a real-time delay, so a test sees the same window on every run.
pub fn tip<'a>(content: impl Into<Element<'a, Message>>, label: String) -> Element<'a, Message> {
    iced_cube::overlay::tooltip(content, label)
        .position(Position::Bottom)
        .into()
}

/// A square icon button named `label`, with the label and the keys of its binding in its
/// tooltip.
pub fn icon_action<'a>(
    label: &'a str,
    glyph: Glyph,
    keys: Option<&'static str>,
    message: Option<Message>,
) -> Element<'a, Message> {
    icon_control(label, glyph, keys, message, IconKind::Action)
}

/// [`icon_action`] as a toggle button, drawn pressed while `pressed`.
pub fn icon_toggle<'a>(
    label: &'a str,
    glyph: Glyph,
    keys: Option<&'static str>,
    message: Option<Message>,
    pressed: bool,
) -> Element<'a, Message> {
    icon_control(label, glyph, keys, message, IconKind::Toggle(pressed))
}

/// [`icon_action`] as the trigger of a menu, drawn held down while the menu is `open`.
pub fn icon_menu<'a>(
    label: &'a str,
    glyph: Glyph,
    message: Option<Message>,
    open: bool,
) -> Element<'a, Message> {
    icon_control(label, glyph, None, message, IconKind::Menu(open))
}

#[derive(Debug, Clone, Copy)]
enum IconKind {
    Action,
    Toggle(bool),
    Menu(bool),
}

fn icon_control<'a>(
    label: &'a str,
    glyph: Glyph,
    keys: Option<&'static str>,
    message: Option<Message>,
    kind: IconKind,
) -> Element<'a, Message> {
    let disabled = message.is_none();
    let control = icon_button(glyph)
        .size(button::Size::Sm)
        .tooltip(None)
        .on_press_maybe(message);
    let shown: Element<'a, Message> = match kind {
        IconKind::Toggle(pressed) => semantic(control.pressed(pressed))
            .role(role::ToggleButton)
            .name(label)
            .disabled(disabled)
            .pressed(pressed)
            .into(),
        IconKind::Menu(open) => semantic(control.expanded(open))
            .role(role::Button)
            .name(label)
            .disabled(disabled)
            .expanded(open)
            .into(),
        IconKind::Action => semantic(control)
            .role(role::Button)
            .name(label)
            .disabled(disabled)
            .into(),
    };
    let words = match keys {
        Some(keys) => format!("{label}  {keys}"),
        None => label.to_owned(),
    };
    tip(shown, words)
}

/// `content` cut to `chars` characters, ending in an ellipsis when it was longer.
#[must_use]
pub fn ellipsize(content: &str, chars: usize) -> String {
    if content.chars().count() <= chars {
        return content.to_owned();
    }
    let kept: String = content.chars().take(chars.saturating_sub(1)).collect();
    format!("{}\u{2026}", kept.trim_end())
}

/// How many characters of text `size` high fit in `width`, for [`ellipsize`]. JetBrains
/// Mono's characters are 0.6 of its size; Inter's average a little over half.
#[must_use]
pub fn chars_in(width: f32, size: f32, mono: bool) -> usize {
    if width <= 0.0 || size <= 0.0 {
        return 0;
    }
    let advance = if mono { 0.6 } else { 0.55 };
    (width / (size * advance)).floor() as usize
}

/// `content` cut to `chars` characters with the ellipsis in the middle, keeping both ends of
/// a path.
#[must_use]
pub fn ellipsize_middle(content: &str, chars: usize) -> String {
    let count = content.chars().count();
    if count <= chars || chars < 5 {
        return ellipsize(content, chars);
    }
    let tail = (chars - 1) / 2;
    let head = chars - 1 - tail;
    let start: String = content.chars().take(head).collect();
    let end: String = content.chars().skip(count - tail).collect();
    format!("{start}\u{2026}{end}")
}

/// `content` cut to `chars` characters with the ellipsis first, keeping the end, which is
/// the meaningful part of a directory.
#[must_use]
pub fn ellipsize_start(content: &str, chars: usize) -> String {
    let count = content.chars().count();
    if count <= chars {
        return content.to_owned();
    }
    let end: String = content
        .chars()
        .skip(count - chars.saturating_sub(1))
        .collect();
    format!("\u{2026}{end}")
}

/// One line of text in `width`, ending in an ellipsis with the whole text in a tooltip when
/// it does not fit.
pub fn clipped<'a>(
    content: &str,
    width: f32,
    size: f32,
    mono: bool,
    tone: Option<Tone>,
) -> Element<'a, Message> {
    let chars = chars_in(width, size, mono);
    let shown = ellipsize(content, chars.max(1));
    let cut = shown != content;
    let mut line = text(shown)
        .size(size)
        .wrapping(iced::widget::text::Wrapping::None);
    if mono {
        line = line.font(MONO);
    }
    let line = match tone {
        Some(Tone::Neutral) => line.style(style::muted),
        Some(tone) => line.style(style::toned(tone)),
        None => line,
    };
    let body = container(line).clip(true);
    if cut {
        tip(body, content.to_owned())
    } else {
        body.into()
    }
}

/// A command to type, in monospace with a button that copies it.
pub fn command<'a>(line: &str) -> Element<'a, Message> {
    semantic(
        container(
            row![
                container(
                    text(line.to_owned())
                        .size(size::CODE)
                        .font(MONO)
                        .wrapping(iced::widget::text::Wrapping::Glyph)
                )
                .width(Length::Fill),
                inline_icon(
                    "Copy command",
                    iced_cube::lucide!(Copy),
                    Message::CopyText(line.to_owned())
                ),
            ]
            .spacing(space::SM)
            .align_y(Alignment::Center),
        )
        .padding([space::XS, space::SM])
        .width(Length::Fill)
        .style(style::well),
    )
    .role(role::Text)
    .name(line.to_owned())
    .description("command")
    .into()
}

/// Source code with line numbers and Rust highlighting, the current line marked.
pub fn code_view<'a>(
    name: &'a str,
    numbered: Vec<(u32, String)>,
    current: Option<u32>,
    theme: &iced::Theme,
) -> Element<'a, Message> {
    let lines = numbered.into_iter().map(|(number, line)| {
        let is_current = current == Some(number);
        let spans: Vec<iced::widget::text::Span<'a, Message>> = crate::highlight::tokens(&line)
            .into_iter()
            .map(|(kind, token)| {
                iced::widget::span(token)
                    .font(MONO)
                    .size(size::CODE)
                    .color(crate::highlight::colour(kind, theme))
            })
            .collect();
        let words = row![
            text(format!("{number:>4}"))
                .size(size::CODE)
                .font(MONO)
                .style(style::muted)
                .wrapping(iced::widget::text::Wrapping::None),
            Space::new().width(space::MD),
            semantic(iced::widget::rich_text(spans).wrapping(iced::widget::text::Wrapping::None))
                .role(role::Text)
                .name(line.clone()),
        ];
        let body: Element<'a, Message> = container(words)
            .width(Length::Fill)
            .padding([1.0, space::XS])
            .style(style::row(is_current, false, Tone::Neutral))
            .into();
        if is_current {
            semantic(body)
                .role(role::Row)
                .name(line.trim().to_owned())
                .selected(true)
                .into()
        } else {
            body
        }
    });
    code(name, column(lines).into())
}

/// A small icon button inside a row of text, such as Copy beside a locator: it keeps the
/// row's height, where a toolbar's icon button would not.
pub fn inline_icon<'a>(label: &'a str, glyph: Glyph, message: Message) -> Element<'a, Message> {
    let face = iced::widget::button(icon(glyph, 14.0))
        .padding(space::XS)
        .style(|theme: &iced::Theme, status| {
            let tokens = iced_cube::theme::Tokens::of(theme);
            let hovered = matches!(
                status,
                iced::widget::button::Status::Hovered | iced::widget::button::Status::Pressed
            );
            iced::widget::button::Style {
                background: hovered.then_some(iced::Background::Color(tokens.accent)),
                border: iced::Border::default().rounded(iced_cube::theme::radius::SM),
                ..iced::widget::button::Style::default()
            }
        })
        .on_press(message);
    tip(
        semantic(face).role(role::Button).name(label),
        label.to_owned(),
    )
}

/// A strip across a pane's top holding its tabs and tools, like a browser's devtools.
pub fn strip<'a>(content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    container(content)
        .padding([0.0, space::SM])
        .height(Length::Fixed(style::metric::STRIP))
        .center_y(Length::Fixed(style::metric::STRIP))
        .width(Length::Fill)
        .style(style::strip)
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
                container(caption).padding([space::SM - 1.0, space::SM + 2.0]),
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
                            style::muted_ink(&tokens)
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
    semantic(row(tabs).spacing(0).align_y(Alignment::End))
        .role(role::TabList)
        .name(name)
        .into()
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

/// A region of the page holding `content`, on the one surface every page shares.
pub fn panel<'a>(content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    container(content)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(style::panel)
        .into()
}

/// A region with a title strip over its content, which is padded.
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
    let body = column![
        strip(container(head).padding([0.0, space::XS])),
        container(content).padding(space::SM).height(Length::Fill),
    ];
    semantic(panel(body)).role(role::Region).name(label).into()
}

/// A one-pixel vertical rule.
pub fn divider<'a>() -> Element<'a, Message> {
    container(Space::new().width(1.0))
        .height(Length::Fill)
        .style(style::rule)
        .into()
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
        icon(glyph, 24.0),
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
    .spacing(space::XS)
    .align_x(Alignment::Center)
    .max_width(440.0);
    if let Some(action) = action {
        stack = stack.push(Space::new().height(space::XS)).push(action);
    }
    semantic(
        container(stack)
            .center_x(Length::Fill)
            .center_y(Length::Fill)
            .padding(space::MD),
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
    // iced-cube reports the banner as an alert; the whole message is its description.
    semantic(banner).description(message.to_owned()).into()
}

/// A test's failure across the page: its headline, then why in one line (expected,
/// received and the closest node), with a button to the step that failed. Narrow, the lines
/// wrap and the button goes beneath them. The Call tab shows the whole report.
pub fn failure<'a>(message: &str, show: Option<Message>, narrow: bool) -> Element<'a, Message> {
    let summary = crate::model::FailureSummary::parse(message);
    let wrapping = if narrow {
        iced::widget::text::Wrapping::WordOrGlyph
    } else {
        iced::widget::text::Wrapping::None
    };
    let mut words = column![
        text(summary.headline.clone())
            .size(size::BODY)
            .font(iced_cube::theme::semibold())
            .wrapping(wrapping)
    ]
    .spacing(space::XXS);
    if let Some(reason) = summary.reason() {
        words = words.push(
            semantic(
                text(reason.clone())
                    .size(size::CODE)
                    .font(MONO)
                    .style(style::toned(Tone::Danger))
                    .wrapping(wrapping),
            )
            .role(role::Text)
            .name(reason),
        );
    }
    let lead = row![
        toned_icon(iced_cube::lucide!(CircleX), 16.0, Tone::Danger),
        container(words).width(Length::Fill).clip(!narrow),
    ]
    .spacing(space::SM)
    .align_y(Alignment::Start);
    let button = show.map(|show| {
        action(
            "Show failing step",
            Some(iced_cube::lucide!(ChevronRight)),
            Variant::Ghost,
            Some(show),
        )
    });
    let body: Element<'a, Message> = match (button, narrow) {
        (None, _) => lead.into(),
        (Some(button), true) => column![lead, button].spacing(space::XS).into(),
        (Some(button), false) => row![container(lead).width(Length::Fill), button]
            .spacing(space::SM)
            .align_y(Alignment::Center)
            .into(),
    };
    semantic(
        container(body)
            .padding([space::SM, space::MD])
            .width(Length::Fill)
            .style(style::banner(Tone::Danger)),
    )
    .role(role::Alert)
    .name(summary.headline)
    .description(message.to_owned())
    .into()
}

/// A softer notice across a pane, such as a hint about annotations. iced-cube reports it as an
/// alert named by its message.
pub fn hint<'a>(message: impl Into<String>) -> Element<'a, Message> {
    alert(message.into()).variant(alert::Variant::Info).into()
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
    property_in(label, value, mono, f32::INFINITY)
}

/// [`property`] with its value in `width`, ending in an ellipsis with the whole value in a
/// tooltip when it does not fit.
pub fn property_in<'a>(
    label: &'a str,
    value: impl Into<String>,
    mono: bool,
    width: f32,
) -> Element<'a, Message> {
    let value = value.into();
    let size = if mono { size::CODE } else { size::BODY };
    let shown = clipped(&value, width, size, mono, None);
    property_with(label, value, shown, None)
}

/// A property row with its own value element and an optional control at its end, such as a
/// copy button. Every row keeps the same height whether it has a control or not.
pub fn property_with<'a>(
    label: &'a str,
    value: String,
    shown: Element<'a, Message>,
    control: Option<Element<'a, Message>>,
) -> Element<'a, Message> {
    let mut line = row![
        container(text(label).size(size::BODY).style(style::muted)).width(Length::Fixed(96.0)),
        container(shown).width(Length::Fill),
    ]
    .spacing(space::SM)
    .align_y(Alignment::Center);
    if let Some(control) = control {
        line = line.push(control);
    }
    semantic(
        container(line)
            .height(Length::Fixed(style::metric::PROPERTY))
            .center_y(Length::Fixed(style::metric::PROPERTY)),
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
        semantic(
            column(items)
                .spacing(space::XXS)
                .width(Length::Fill)
                .padding(SCROLL_END),
        )
        .role(role::List)
        .name(name),
    )
    .height(Length::Fill)
    .into()
}

/// Room left after the last row of a scrolling list and beside its scrollbar, so the last
/// row is never half hidden under the edge.
pub const SCROLL_END: iced::Padding = iced::Padding {
    top: 0.0,
    right: space::MD,
    bottom: space::LG,
    left: 0.0,
};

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
