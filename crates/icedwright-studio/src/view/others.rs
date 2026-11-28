//! The inspector, recorder, review and coverage pages.

use iced::widget::{Space, column, container, row, scrollable, span, text};
use iced::{Alignment, Element, Length};
use iced_cube::lucide;
use iced_cube::primitives::button::Variant;
use iced_cube::primitives::input::input;
use iced_cube::selectable_text::selectable_text;
use icedwright_probe::{role, semantic};

use super::{Page, parts};
use crate::frame::FrameImage;
use crate::inspect::{self, Picked};
use crate::recorder::CodeStyle;
use crate::review::ReviewEntry;
use crate::studio::{Message, Studio};
use crate::style::{self, MONO, Tone, metric, size, space};
use crate::widgets::compare::{Mark, Outline, compare};

/// Every locator that finds exactly the picked node, best first, each with a Copy button.
pub(crate) fn locators(picked: &Picked) -> Element<'_, Message> {
    if picked.candidates.is_empty() {
        return parts::error("No locator finds exactly this node; give it a test id.");
    }
    let mut items: Vec<Element<'_, Message>> = vec![
        text(picked.path.as_str())
            .size(size::CAPTION)
            .font(MONO)
            .style(style::muted)
            .into(),
    ];
    for (index, candidate) in picked.candidates.iter().enumerate() {
        let code = candidate.suggestion.locator.to_rust_string("");
        let label = if index == 0 {
            "Recommended"
        } else {
            "Alternative"
        };
        let head = row![
            text(label)
                .size(size::CAPTION)
                .font(iced_cube::theme::semibold()),
            text(format!("matches {}", candidate.matches))
                .size(size::CAPTION)
                .style(style::muted),
            Space::new().width(Length::Fill),
            parts::icon_action(
                if index == 0 {
                    "Copy"
                } else {
                    "Copy alternative"
                },
                lucide!(Copy),
                None,
                Some(Message::CopyText(code.clone())),
            ),
        ]
        .spacing(space::SM)
        .align_y(Alignment::Center);
        let mut words = column![
            head,
            semantic(
                text(code.clone())
                    .size(size::CODE)
                    .font(MONO)
                    .wrapping(iced::widget::text::Wrapping::Glyph)
            )
            .role(role::Text)
            .name(code.clone()),
        ]
        .spacing(space::XXS);
        if let Some(warning) = &candidate.suggestion.warning {
            words = words.push(
                text(format!("Warning: {warning}"))
                    .size(size::CAPTION)
                    .style(style::toned(Tone::Warning)),
            );
        }
        let entry = container(words)
            .padding([space::XS, space::SM])
            .width(Length::Fill)
            .style(if index == 0 {
                style::well
            } else {
                style::panel
            });
        items.push(entry.into());
    }
    semantic(column(items).spacing(space::XS))
        .role(role::List)
        .name("Locators")
        .into()
}

impl Studio {
    pub(crate) fn inspector_page(&self, width: f32) -> Page<'_> {
        let inspector = &self.inspector;
        let busy = inspector.busy;
        let narrow = width < metric::NARROW;
        let socket = semantic(
            input(
                if narrow {
                    "Socket path"
                } else {
                    "Socket, or empty for the only app"
                },
                &inspector.socket,
            )
            .on_input(Message::SocketChanged)
            .on_submit(Message::Connect),
        )
        .role(role::TextBox)
        .name("Socket")
        .value(inspector.socket.as_str());
        let actions = vec![
            container(socket)
                .width(if narrow {
                    Length::Fixed((width - 200.0).clamp(120.0, 260.0))
                } else {
                    Length::Fixed(260.0)
                })
                .into(),
            parts::action(
                if inspector.live.is_some() {
                    "Reattach"
                } else {
                    "Attach"
                },
                Some(lucide!(Plug)),
                Variant::Primary,
                (!busy).then_some(Message::Connect),
            ),
            parts::action(
                "Refresh",
                Some(lucide!(Redo)),
                Variant::Outline,
                (inspector.live.is_some() && !busy).then_some(Message::Refresh),
            ),
        ];
        let subtitle = "Find locators in a running app";
        if inspector.inspection.is_none() {
            let mut body = column![].spacing(space::MD).height(Length::Fill);
            if let Some(error) = &inspector.error {
                body = body.push(parts::error(error));
            }
            let state = if busy {
                parts::loading("Attaching to the app")
            } else {
                parts::empty(
                    lucide!(Plug),
                    "Attach to a running app",
                    "Build the app with the probe's remote feature and run it, then attach. Hover its frame to see locators and click to pick one.",
                    Some(parts::action(
                        "Attach",
                        Some(lucide!(Plug)),
                        Variant::Primary,
                        (!busy).then_some(Message::Connect),
                    )),
                )
            };
            return Page::new("Inspector", body.push(state))
                .subtitle(subtitle)
                .actions(actions);
        }
        let body = self.inspection(narrow);
        let attached = inspector.live.is_some();
        let picked = inspector
            .picked
            .as_ref()
            .and_then(Picked::recommended)
            .map_or_else(
                || "Nothing picked".to_owned(),
                |code| format!("Picked {code}"),
            );
        Page::new("Inspector", body)
            .subtitle(subtitle)
            .actions(actions)
            .status(picked)
            .flush()
            .badges(vec![parts::tone_badge(
                if attached { "Attached" } else { "Detached" },
                if attached {
                    Tone::Success
                } else {
                    Tone::Neutral
                },
            )])
    }

    fn inspection(&self, narrow: bool) -> Element<'_, Message> {
        let inspector = &self.inspector;
        let Some(inspection) = &inspector.inspection else {
            return Space::new().into();
        };
        let query = inspect::query(&inspection.tree, &inspector.query);
        let mut outlines: Vec<Outline> = query
            .matches
            .iter()
            .map(|rect| Outline::new(*rect, Mark::Match))
            .collect();
        outlines.extend(
            inspector
                .hovered
                .iter()
                .map(|p| Outline::new(p.bounds, Mark::Hovered)),
        );
        outlines.extend(
            inspector
                .picked
                .iter()
                .map(|p| Outline::new(p.bounds, Mark::Picked)),
        );
        let frame = semantic(
            container(
                compare(None, inspection.frame.as_ref(), 0.0)
                    .outlines(outlines)
                    .on_hover(Message::LiveHovered)
                    .on_press(Message::LivePressed),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .style(style::canvas),
        )
        .role(role::Image)
        .name("Live frame");
        let locator = semantic(
            input("role=button[name=\"Save\"]", &inspector.query).on_input(Message::QueryChanged),
        )
        .role(role::TextBox)
        .name("Locator")
        .value(inspector.query.as_str());
        let count: Element<'_, Message> = match (&query.error, inspector.query.trim().is_empty()) {
            (Some(error), _) => parts::error(error),
            (None, true) => parts::quiet("Type a locator to outline what it matches."),
            (None, false) => {
                let n = query.matches.len();
                parts::tone_badge(
                    if n == 1 {
                        "1 match".to_owned()
                    } else {
                        format!("{n} matches")
                    },
                    match n {
                        0 => Tone::Danger,
                        1 => Tone::Success,
                        _ => Tone::Warning,
                    },
                )
            }
        };
        let hovered: Element<'_, Message> = match &inspector.hovered {
            Some(picked) => locators(picked),
            None => {
                parts::quiet("Hover the frame to see the locators for what is under the pointer.")
            }
        };
        let picked: Element<'_, Message> = match &inspector.picked {
            Some(picked) => locators(picked),
            None => parts::quiet("Click the frame to pick a node."),
        };
        let mut side = column![
            parts::eyebrow("Try a locator"),
            locator,
            count,
            parts::rule(),
            parts::eyebrow("Under the pointer"),
            hovered,
            parts::rule(),
            parts::eyebrow("Picked"),
            picked,
        ]
        .spacing(space::SM);
        let missing_annotations = inspection
            .tree
            .iter()
            .all(|n| !n.sources.annotation && !n.sources.component);
        if missing_annotations {
            side = side.push(parts::hint(
                "This app has no annotations, so suggestions come from inferred roles and text. The Annotating your app guide shows how to add them.",
            ));
        }
        let side = parts::panel(
            scrollable(side.padding(iced::Padding::from(space::MD).right(space::LG)))
                .height(Length::Fill),
        );
        let mut body = column![].height(Length::Fill);
        if let Some(error) = &inspector.error {
            body = body.push(container(parts::error(error)).padding(space::SM));
        }
        let main: Element<'_, Message> = if narrow {
            column![
                container(frame).height(Length::FillPortion(3)),
                parts::rule(),
                container(side).height(Length::FillPortion(2))
            ]
            .into()
        } else {
            row![
                container(frame).width(Length::Fill),
                parts::divider(),
                container(side).width(Length::Fixed(380.0))
            ]
            .into()
        };
        body.push(main).into()
    }

    pub(crate) fn recorder_page(&self) -> Page<'_> {
        let recorder = &self.recorder;
        let attached = self.inspector.live.is_some();
        let picked = self.inspector.picked.is_some();
        let record = if recorder.recording {
            parts::action(
                "Stop recording",
                Some(lucide!(Square)),
                Variant::Destructive,
                Some(Message::StopRecording),
            )
        } else {
            parts::action(
                "Start recording",
                Some(lucide!(CircleDot)),
                Variant::Primary,
                attached.then_some(Message::StartRecording),
            )
        };
        let actions = vec![
            record,
            parts::action(
                "Copy test",
                Some(lucide!(Copy)),
                Variant::Ghost,
                Some(Message::CopyCode),
            ),
        ];
        let style_switch = parts::segmented(
            "Code style",
            &[CodeStyle::Builder, CodeStyle::Selectors],
            recorder.options.style,
            |style| match style {
                CodeStyle::Builder => "Builder calls",
                CodeStyle::Selectors => "sel! literals",
            },
            Message::Style,
        );
        let assertions = row![
            parts::action(
                "Expect visible",
                Some(lucide!(Eye)),
                Variant::Outline,
                picked.then_some(Message::ExpectVisible)
            ),
            parts::action(
                "Expect text",
                Some(lucide!(FileText)),
                Variant::Outline,
                picked.then_some(Message::ExpectText)
            ),
        ]
        .spacing(space::SM);
        let toolbar = row![style_switch, Space::new().width(Length::Fill), assertions]
            .spacing(space::SM)
            .align_y(Alignment::Center)
            .wrap();
        let mut body = column![toolbar].spacing(space::MD).height(Length::Fill);
        let banner: Option<Element<'_, Message>> = match (recorder.recording, attached) {
            (true, _) => Some(
                container(
                    row![
                        container(Space::new().width(10.0).height(10.0)).style(
                            |theme: &iced::Theme| container::Style {
                                background: Some(iced::Background::Color(
                                    iced_cube::theme::Tokens::of(theme).destructive
                                )),
                                border: iced::Border::default().rounded(5.0),
                                ..container::Style::default()
                            }
                        ),
                        parts::status("Recording".to_owned()),
                        text(format!(
                            "{} so far. Use the app; each click and key becomes a line below.",
                            crate::export::count(recorder.recorder.gestures().len(), "gesture")
                        ))
                        .size(size::CAPTION)
                        .style(style::muted),
                    ]
                    .spacing(space::SM)
                    .align_y(Alignment::Center),
                )
                .padding([space::SM, space::MD])
                .width(Length::Fill)
                .style(style::banner(Tone::Danger))
                .into(),
            ),
            (false, false) => Some(parts::hint(
                "Attach to an app in the inspector, then start recording. Clicks and typing become test code as you go.",
            )),
            (false, true) => None,
        };
        if let Some(banner) = banner {
            body = body.push(banner);
        }
        if let Some(error) = &recorder.error {
            body = body.push(parts::error(error));
        }
        let code = selectable_text::<String, Message>(vec![span(recorder.code.as_str())])
            .font(MONO)
            .size(size::CODE);
        body = body.push(parts::code("Emitted test", code.into()));
        let mut page = Page {
            actions,
            ..Page::new("Recorder", body).subtitle("Record a session as a test")
        };
        if recorder.recording {
            page.badges
                .push(parts::tone_badge("Recording", Tone::Danger));
        }
        page
    }

    pub(crate) fn review_page(&self, width: f32) -> Page<'_> {
        let review = &self.review;
        let busy = review.loading || review.deciding;
        let out_dir = semantic(
            input("target/icedwright", &review.out_dir)
                .on_input(Message::OutDirChanged)
                .on_submit(Message::LoadPending),
        )
        .role(role::TextBox)
        .name("Output directory")
        .value(review.out_dir.as_str());
        let actions = vec![
            container(out_dir).width(Length::Fixed(260.0)).into(),
            parts::action(
                "Refresh",
                Some(lucide!(Redo)),
                Variant::Outline,
                (!busy).then_some(Message::LoadPending),
            ),
        ];
        let mut body = column![].spacing(space::MD).height(Length::Fill);
        if let Some(status) = &review.status {
            body = body.push(parts::status(status.clone()));
        }
        if let Some(error) = &review.error {
            body = body.push(parts::error(error));
        }
        let Some(pending) = &review.pending else {
            let state = if review.loading {
                parts::loading("Reading pending snapshots")
            } else {
                parts::empty(
                    lucide!(Columns2),
                    "Nothing read yet",
                    "Refresh to list the snapshots that failed or had no baseline.",
                    None,
                )
            };
            return review_shell(body.push(state).into(), Vec::new(), actions);
        };
        let count = pending.visual.len();
        let badges = vec![parts::tone_badge(
            format!("{count} pending"),
            if count == 0 {
                Tone::Success
            } else {
                Tone::Warning
            },
        )];
        body = body.push(parts::status(format!(
            "{count} pending visual snapshot{} in {}",
            if count == 1 { "" } else { "s" },
            pending.out_dir.join("snapshots-failed").display()
        )));
        let insta = match pending.semantic {
            0 => None,
            1 => Some("1 semantic snapshot waits for cargo insta review".to_owned()),
            n => Some(format!(
                "{n} semantic snapshots wait for cargo insta review"
            )),
        };
        if let Some(insta) = insta {
            body = body.push(parts::hint(insta));
        }
        if pending.visual.is_empty() {
            body = body.push(parts::empty(
                lucide!(CircleCheck),
                "All snapshots match",
                "No visual snapshot is waiting for a decision.",
                None,
            ));
            return review_shell(body.into(), badges, actions);
        }
        let items: Vec<Element<'_, Message>> = pending
            .visual
            .iter()
            .enumerate()
            .map(|(index, entry)| {
                let selected = index == review.selected;
                let label = entry.label();
                let new = entry.snapshot.record.kind == "new";
                let record = &entry.snapshot.record;
                let words = column![
                    text(record.snapshot.as_str())
                        .size(size::BODY)
                        .font(iced_cube::theme::semibold())
                        .wrapping(iced::widget::text::Wrapping::None),
                    text(record.test.as_str())
                        .size(size::CAPTION)
                        .font(MONO)
                        .style(style::muted)
                        .wrapping(iced::widget::text::Wrapping::None),
                ];
                let line = row![
                    container(words).width(Length::Fill).clip(true),
                    parts::tone_badge(
                        entry.snapshot.record.kind.clone(),
                        if new { Tone::Info } else { Tone::Danger }
                    ),
                ]
                .spacing(space::SM)
                .align_y(Alignment::Center);
                semantic(
                    iced::widget::button(
                        container(line)
                            .padding([space::XS + 2.0, space::SM])
                            .width(Length::Fill)
                            .style(style::row(selected, false, Tone::Neutral)),
                    )
                    .padding(0)
                    .style(iced::widget::button::text)
                    .on_press(Message::SelectPending(index)),
                )
                .role(role::ListItem)
                .name(label)
                .selected(selected)
                .into()
            })
            .collect();
        let list = parts::section(
            "Pending",
            None,
            scrollable(
                semantic(column(items).spacing(space::XXS).width(Length::Fill))
                    .role(role::List)
                    .name("Pending snapshots"),
            )
            .height(Length::Fill),
        );
        let narrow = width < metric::NARROW;
        let detail = match review.chosen() {
            Some(entry) => self.pending_detail(entry, narrow || width < 860.0),
            None => parts::quiet("Choose a snapshot."),
        };
        let split: Element<'_, Message> = if narrow {
            column![container(list).height(Length::Fixed(160.0)), detail]
                .spacing(space::SM)
                .height(Length::Fill)
                .into()
        } else {
            row![container(list).width(Length::Fixed(280.0)), detail]
                .spacing(space::MD)
                .height(Length::Fill)
                .into()
        };
        body = body.push(split);
        review_shell(body.into(), badges, actions)
    }

    fn pending_detail<'a>(&self, entry: &'a ReviewEntry, narrow: bool) -> Element<'a, Message> {
        let busy = self.review.loading || self.review.deciding;
        let record = &entry.snapshot.record;
        let summary = format!("{}, {}", record.kind, entry.score());
        let controls = row![
            column![
                text(record.snapshot.as_str())
                    .size(size::TITLE)
                    .font(iced_cube::theme::semibold()),
                parts::status(summary),
            ]
            .width(Length::Fill),
            parts::icon_toggle(
                "Show the diff over the actual image",
                lucide!(Layers),
                None,
                entry.diff.is_some().then_some(Message::ToggleDiff),
                self.review.show_diff && entry.diff.is_some(),
            ),
            parts::action(
                "Reject",
                Some(lucide!(X)),
                Variant::Outline,
                (!busy).then_some(Message::Reject)
            ),
            parts::action(
                "Accept",
                Some(lucide!(Check)),
                Variant::Primary,
                (!busy).then_some(Message::Accept)
            ),
        ]
        .spacing(space::SM)
        .align_y(Alignment::Center);
        let overlay = entry.diff.as_ref().filter(|_| self.review.show_diff);
        let panes = [
            image_pane("Baseline", entry.baseline.as_ref(), None, "No baseline yet"),
            image_pane("Actual", entry.actual.as_ref(), overlay, "No actual render"),
        ];
        let images: Element<'a, Message> = if narrow {
            column(panes).spacing(space::SM).height(Length::Fill).into()
        } else {
            row(panes).spacing(space::SM).height(Length::Fill).into()
        };
        parts::panel(
            column![
                controls,
                text(format!("Baseline file {}", record.baseline.display()))
                    .size(size::CAPTION)
                    .font(MONO)
                    .style(style::muted),
                images,
            ]
            .spacing(space::SM),
        )
    }

    pub(crate) fn coverage_page(&self, width: f32) -> Page<'_> {
        let coverage = &self.coverage;
        let path = semantic(
            input("target/icedwright/coverage-merged.json", &coverage.path)
                .on_input(Message::CoveragePathChanged)
                .on_submit(Message::OpenCoverage),
        )
        .role(role::TextBox)
        .name("Coverage file")
        .value(coverage.path.as_str());
        let actions = vec![
            container(path).width(Length::Fixed(300.0)).into(),
            parts::action(
                "Open",
                Some(lucide!(FolderOpen)),
                Variant::Primary,
                (!coverage.loading).then_some(Message::OpenCoverage),
            ),
        ];
        let mut body = column![].spacing(space::MD).height(Length::Fill);
        if let Some(error) = &coverage.error {
            body = body.push(parts::error(error));
        }
        let Some(report) = &coverage.report else {
            let state = if coverage.loading {
                parts::loading("Reading the coverage file")
            } else {
                parts::empty(
                    lucide!(ChartNoAxesColumn),
                    "Open a coverage file",
                    "A test's coverage file, or the report cargo icedwright coverage merge writes, shows which message variants and interactive nodes the tests reached.",
                    None,
                )
            };
            return Page::new("Coverage", body.push(state))
                .subtitle("What the tests reached")
                .actions(actions);
        };
        let left = parts::section(
            "Message variants",
            None,
            scrollable(variants_for(report)).height(Length::Fill),
        );
        let right = parts::section(
            "Semantic nodes",
            None,
            scrollable(nodes_for(report)).height(Length::Fill),
        );
        let sections: Element<'_, Message> = if width < metric::NARROW {
            column![left, right].spacing(space::MD).into()
        } else {
            row![
                container(left).width(Length::FillPortion(1)),
                container(right).width(Length::FillPortion(2))
            ]
            .spacing(space::MD)
            .into()
        };
        body = body.push(sections);
        Page::new(format!("Coverage of {}", report.test), body)
            .subtitle("What the tests reached")
            .actions(actions)
    }
}

fn review_shell<'a>(
    body: Element<'a, Message>,
    badges: Vec<Element<'a, Message>>,
    actions: Vec<Element<'a, Message>>,
) -> Page<'a> {
    Page::new("Review", body)
        .subtitle("Accept or reject changed snapshots")
        .badges(badges)
        .actions(actions)
}

fn variants_for(report: &crate::coverage::CoverageReport) -> Element<'_, Message> {
    match &report.produced {
        Some(produced) => {
            let known = produced.len() + report.unproduced.len();
            column![
                meter(produced.len(), known, "message variants produced"),
                parts::eyebrow("Produced"),
                name_list(
                    "Variants produced",
                    produced
                        .iter()
                        .map(|v| format!("{} x{}", v.name, v.count))
                        .collect(),
                    "No test produced a message.",
                ),
                parts::eyebrow("Not produced"),
                name_list(
                    "Variants not produced",
                    report.unproduced.clone(),
                    "Every variant was produced.",
                ),
            ]
            .spacing(space::SM)
            .into()
        }
        None => parts::hint(
            "This file has no message section; derive Messages on the message type to count variants.",
        ),
    }
}

fn nodes_for(report: &crate::coverage::CoverageReport) -> Element<'_, Message> {
    let interactive = report.acted.len() + report.untouched.len();
    let acted = interactive - report.untouched.len();
    column![
        meter(acted, interactive, "interactive nodes acted on"),
        text(format!("{} nodes seen in all", report.seen))
            .size(size::CAPTION)
            .style(style::muted),
        parts::eyebrow("Acted on"),
        name_list(
            "Nodes acted on",
            report.acted.iter().map(|n| n.label()).collect(),
            "No test acted on a node.",
        ),
        parts::eyebrow("Interactive, not acted on"),
        name_list(
            "Nodes not acted on",
            report.untouched.iter().map(|n| n.label()).collect(),
            "Every interactive node was acted on.",
        ),
    ]
    .spacing(space::SM)
    .into()
}

/// `part` of `whole` as a bar and a sentence.
fn meter<'a>(part: usize, whole: usize, what: &str) -> Element<'a, Message> {
    let ratio = if whole == 0 {
        0.0
    } else {
        part as f32 / whole as f32
    };
    let tone = match ratio {
        r if r >= 0.8 => Tone::Success,
        r if r >= 0.5 => Tone::Warning,
        _ => Tone::Danger,
    };
    let line = format!("{part} of {whole} {what}");
    let bar = iced::widget::progress_bar(0.0..=1.0, ratio)
        .girth(6.0)
        .style(
            move |theme: &iced::Theme| iced::widget::progress_bar::Style {
                background: iced::Background::Color(iced_cube::theme::Tokens::of(theme).muted),
                bar: iced::Background::Color(tone.colour(theme)),
                border: iced::Border::default().rounded(3.0),
            },
        );
    column![
        row![
            text(format!("{:.0}%", ratio * 100.0))
                .size(size::HEADING)
                .font(iced_cube::theme::semibold()),
            semantic(text(line.clone()).size(size::BODY).style(style::muted))
                .role(role::Status)
                .name(line.clone()),
        ]
        .spacing(space::SM)
        .align_y(Alignment::Center),
        semantic(bar).role(role::ProgressIndicator).name(line),
    ]
    .spacing(space::XS)
    .into()
}

fn name_list<'a>(name: &'static str, names: Vec<String>, none: &'a str) -> Element<'a, Message> {
    if names.is_empty() {
        return parts::quiet(none);
    }
    let items: Vec<Element<'a, Message>> = names
        .into_iter()
        .map(|entry| {
            semantic(
                container(text(entry.clone()).size(size::CODE).font(MONO))
                    .padding([space::XXS, space::SM]),
            )
            .role(role::ListItem)
            .name(entry)
            .into()
        })
        .collect();
    semantic(column(items).spacing(space::XXS).width(Length::Fill))
        .role(role::List)
        .name(name)
        .into()
}

/// One of review's images, against the top and as wide as its pane, with its caption and
/// what is missing when it is absent. `overlay` is drawn over it, such as the diff.
fn image_pane<'a>(
    name: &'static str,
    frame: Option<&'a FrameImage>,
    overlay: Option<&'a FrameImage>,
    missing: &'static str,
) -> Element<'a, Message> {
    let description = match (frame.is_some(), overlay.is_some()) {
        (true, true) => "Actual, with the diff over it",
        (true, false) => name,
        (false, _) => missing,
    };
    let image: Element<'a, Message> = match frame {
        Some(frame) => compare(None, Some(frame), 0.0)
            .overlay(overlay)
            .top()
            .into(),
        None => container(text(missing).size(size::BODY).style(style::muted))
            .center_x(Length::Fill)
            .center_y(Length::Fill)
            .into(),
    };
    column![
        parts::eyebrow(name),
        semantic(
            container(image)
                .width(Length::Fill)
                .height(Length::Fill)
                .style(style::canvas)
        )
        .role(role::Image)
        .name(name)
        .description(description),
    ]
    .spacing(space::XS)
    .width(Length::FillPortion(1))
    .height(Length::Fill)
    .into()
}
