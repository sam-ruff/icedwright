//! The step viewer the trace viewer and the headed view share: the filmstrip across the top,
//! the actions list, the snapshot with its picker, and the detail tabs. Narrower than
//! [`metric::NARROW`] it shows one pane at a time behind a switcher.

use std::sync::Arc;

use iced::widget::text::Wrapping;
use iced::widget::{Space, column, container, mouse_area, row, scrollable, text};
use iced::{Alignment, Element, Length};
use iced_cube::layout::split_pane::{Axis, split_pane};
use iced_cube::lucide;
use iced_cube::primitives::button::Variant;
use iced_cube::primitives::input::input;
use icedwright_probe::{role, semantic};
use icedwright_semantics::{NodeId, SemanticTree};
use icedwright_types::{Rect, Role};

use super::parts;
use crate::export::duration;
use crate::frame::FrameImage;
use crate::keys::hint;
use crate::model::{Attachment, Category, StepModel, origin_label, task_change_label};
use crate::studio::Message;
use crate::style::{self, MONO, Tone, metric, size, space};
use crate::viewer::{DetailTab, NarrowPane, SnapshotTab, Viewer, ViewerMessage};
use crate::widgets::compare::{Mark, Outline, compare};
use crate::widgets::timeline::{Tick, thumb_width, thumbnails, timeline};

/// What the headed view shows in place of a step: the frame the test shows now and, while it
/// is paused, the node its next step names.
pub(crate) struct Live<'a> {
    pub frame: Option<&'a FrameImage>,
    pub tree: &'a Arc<SemanticTree>,
    pub target: Option<Rect>,
    pub caption: String,
}

/// One step viewer, over the steps of a trace or of a headed test.
pub(crate) struct Steps<'a> {
    pub viewer: &'a Viewer,
    pub steps: &'a [StepModel],
    pub attachments: &'a [Attachment],
    pub on: fn(ViewerMessage) -> Message,
    pub live: Option<Live<'a>>,
    /// The width it is laid out in.
    pub width: f32,
}

impl<'a> Steps<'a> {
    /// The viewer: its panes side by side, or one at a time when it is narrow.
    pub(crate) fn view(self) -> Element<'a, Message> {
        if self.narrow() {
            self.one_pane()
        } else {
            self.wide()
        }
    }

    fn narrow(&self) -> bool {
        self.width < metric::STEPS_NARROW
    }

    fn wide(&self) -> Element<'a, Message> {
        let on = self.on;
        let body = split_pane(&self.viewer.details, self.snapshot(), self.details())
            .axis(Axis::Vertical)
            .on_event(move |event| on(ViewerMessage::Details(event)));
        let main = split_pane(&self.viewer.panes, self.actions(), body)
            .on_event(move |event| on(ViewerMessage::Panes(event)));
        column![self.filmstrip(), main]
            .spacing(space::MD)
            .height(Length::Fill)
            .into()
    }

    fn one_pane(&self) -> Element<'a, Message> {
        let on = self.on;
        let switcher = parts::segmented(
            "Panes",
            &NarrowPane::ALL,
            self.viewer.narrow,
            NarrowPane::label,
            move |pane| on(ViewerMessage::Narrow(pane)),
        );
        let pane = match self.viewer.narrow {
            NarrowPane::Actions => self.actions(),
            NarrowPane::Snapshot => self.snapshot(),
            NarrowPane::Details => self.details(),
        };
        column![self.filmstrip(), switcher, pane]
            .spacing(space::SM)
            .height(Length::Fill)
            .into()
    }

    fn filmstrip(&self) -> Element<'a, Message> {
        let on = self.on;
        let ticks: Vec<Tick> = self
            .steps
            .iter()
            .map(|s| {
                if s.failed() {
                    Tick::Failed
                } else {
                    Tick::Passed
                }
            })
            .collect();
        let frames: Vec<_> = self.steps.iter().map(|s| s.frame_after.as_ref()).collect();
        let inset = thumb_width(&frames) / 2.0;
        let last = self.steps.len().saturating_sub(1);
        let selected = self.viewer.selected;
        let strip = thumbnails(frames, ticks.clone(), selected, move |i| {
            on(ViewerMessage::Select(i))
        })
        .hovered(self.viewer.preview)
        .on_hover(move |i| on(ViewerMessage::Preview(i)));
        let track = semantic(
            timeline(ticks, selected, move |i| on(ViewerMessage::Select(i)))
                .hovered(self.viewer.preview)
                .on_hover(move |i| on(ViewerMessage::Preview(i))),
        )
        .role(role::Slider)
        .name("Timeline")
        .range(selected as f64, 0.0..=last as f64);
        let end = self
            .steps
            .last()
            .map_or_else(String::new, |s| duration(s.step.virtual_end));
        let scale = row![
            text("0 ms").size(size::CAPTION).style(style::muted),
            Space::new().width(Length::Fill),
            text(end).size(size::CAPTION).style(style::muted),
        ];
        column![
            strip,
            container(track).padding([0.0, inset]),
            container(scale).padding([0.0, inset]),
        ]
        .into()
    }

    fn actions(&self) -> Element<'a, Message> {
        let on = self.on;
        let visible = self.viewer.visible(self.steps);
        let filter = semantic(
            input("Filter actions", &self.viewer.filter)
                .on_input(move |filter| on(ViewerMessage::Filter(filter))),
        )
        .role(role::SearchBox)
        .name("Filter actions")
        .value(self.viewer.filter.as_str());
        let items: Vec<Element<'a, Message>> = visible
            .iter()
            .filter_map(|index| self.steps.get(*index).map(|step| (*index, step)))
            .map(|(index, step)| self.action_row(index, step))
            .collect();
        let none: Element<'a, Message> = if self.steps.is_empty() {
            parts::quiet("No steps yet")
        } else {
            parts::quiet(format!("No step matches \"{}\"", self.viewer.filter.trim()))
        };
        let count = format!("{} of {}", visible.len(), self.steps.len());
        let list = parts::rows("Steps", items, none);
        parts::section(
            "Actions",
            Some(text(count).size(size::CAPTION).style(style::muted).into()),
            column![filter, list].spacing(space::SM),
        )
    }

    fn action_row(&self, index: usize, step: &'a StepModel) -> Element<'a, Message> {
        let on = self.on;
        let selected = index == self.viewer.selected;
        let failed = step.failed();
        let tone = if failed { Tone::Danger } else { Tone::Neutral };
        let glyph = match step.category {
            Category::Action => lucide!(MousePointerClick),
            Category::Expect => lucide!(Eye),
            Category::Advance => lucide!(Timer),
            Category::Task => lucide!(Workflow),
            Category::Window => lucide!(PanelLeft),
            Category::Other => lucide!(Activity),
        };
        let (verb, rest) = step.title();
        let words = column![
            text(verb)
                .size(size::BODY)
                .font(iced_cube::theme::semibold())
                .wrapping(Wrapping::None),
            text(rest)
                .size(size::CAPTION)
                .font(MONO)
                .style(style::muted)
                .wrapping(Wrapping::None),
        ]
        .spacing(0);
        let outcome = if failed {
            parts::toned_icon(lucide!(CircleX), 14.0, Tone::Danger)
        } else {
            parts::toned_icon(lucide!(CircleCheck), 14.0, Tone::Success)
        };
        let line = row![
            text(format!("{}", index + 1))
                .size(size::CAPTION)
                .font(MONO)
                .style(style::muted)
                .width(Length::Fixed(24.0)),
            parts::toned_icon(glyph, 16.0, tone),
            container(words).width(Length::Fill).clip(true),
            text(duration(step.duration()))
                .size(size::CAPTION)
                .font(MONO)
                .style(style::muted),
            outcome,
        ]
        .spacing(space::SM)
        .align_y(Alignment::Center);
        let face = container(line)
            .padding([space::XS + 2.0, space::SM])
            .width(Length::Fill)
            .style(style::row(selected, false, tone));
        let pressable = iced::widget::button(face)
            .padding(0)
            .style(iced::widget::button::text)
            .on_press(on(ViewerMessage::Select(index)));
        let mut item = semantic(pressable)
            .role(role::ListItem)
            .name(format!("{} {}", index + 1, step.label))
            .selected(selected);
        if failed {
            item = item.description("failed");
        }
        item.into()
    }

    fn snapshot(&self) -> Element<'a, Message> {
        let on = self.on;
        let tabs = parts::segmented(
            "Snapshot",
            &SnapshotTab::ALL,
            self.viewer.snapshot,
            SnapshotTab::label,
            move |tab| on(ViewerMessage::Snapshot(tab)),
        );
        let picking = self.viewer.picking;
        let tools = row![
            parts::hinted(
                if picking { "Picking" } else { "Pick locator" },
                Some(lucide!(Crosshair)),
                if picking {
                    Variant::Secondary
                } else {
                    Variant::Outline
                },
                hint("Pick a locator"),
                Some(on(ViewerMessage::TogglePicking)),
            ),
            parts::action(
                "Save PNG",
                Some(lucide!(Download)),
                Variant::Outline,
                (!self.steps.is_empty() || self.live.is_some()).then_some(Message::SaveFrame),
            ),
        ]
        .spacing(space::SM)
        .align_y(Alignment::Center);
        let pane = if self.narrow() {
            self.width
        } else {
            self.width * (1.0 - self.viewer.panes.ratio())
        };
        let toolbar: Element<'a, Message> = if pane < metric::NARROW_TOOLBAR {
            column![tabs, tools].spacing(space::SM).into()
        } else {
            row![tabs, Space::new().width(Length::Fill), tools]
                .spacing(space::SM)
                .align_y(Alignment::Center)
                .into()
        };

        let (frame, caption): (Element<'a, Message>, String) = match &self.live {
            Some(live) if live.frame.is_some() || self.steps.is_empty() => {
                let mut outlines: Vec<Outline> = live
                    .target
                    .map(|rect| Outline::new(rect, Mark::Target))
                    .into_iter()
                    .collect();
                outlines.extend(self.picker_outlines(live.tree));
                let view = compare(None, live.frame, 0.0)
                    .outlines(outlines)
                    .on_hover(move |p| on(ViewerMessage::FrameHovered(p)))
                    .on_press(move |p| on(ViewerMessage::FramePressed(p)));
                (view.into(), live.caption.clone())
            }
            _ => {
                let shown = self.viewer.shown(self.steps);
                let view = compare(shown.before, shown.after, self.viewer.divider)
                    .outlines(self.viewer.outlines(self.steps))
                    .point(shown.point)
                    .on_divider(move |d| on(ViewerMessage::Divider(d)))
                    .on_hover(move |p| on(ViewerMessage::FrameHovered(p)))
                    .on_press(move |p| on(ViewerMessage::FramePressed(p)));
                (view.into(), shown.caption)
            }
        };
        let stage = semantic(
            container(frame)
                .width(Length::Fill)
                .height(Length::Fill)
                .style(style::well),
        )
        .role(role::Image)
        .name("Snapshot")
        .description(caption.clone());
        let mut pane = column![toolbar].spacing(space::SM);
        if picking {
            pane = pane.push(self.picker_bar());
        }
        pane = pane.push(stage).push(
            row![
                text(caption).size(size::CAPTION).style(style::muted),
                Space::new().width(Length::Fill),
                legend(),
            ]
            .spacing(space::SM)
            .align_y(Alignment::Center),
        );
        parts::panel(pane)
    }

    fn picker_outlines(&self, tree: &SemanticTree) -> Vec<Outline> {
        let mut outlines: Vec<Outline> = self
            .viewer
            .query(tree)
            .matches
            .into_iter()
            .map(|rect| Outline::new(rect, Mark::Match))
            .collect();
        outlines.extend(
            self.viewer
                .hovered
                .and_then(|id| tree.get(id))
                .map(|n| Outline::new(n.bounds, Mark::Hovered)),
        );
        outlines.extend(
            self.viewer
                .picked
                .as_ref()
                .map(|p| Outline::new(p.bounds, Mark::Picked)),
        );
        outlines
    }

    /// The tree the snapshot shows, live or of the shown step.
    fn tree(&self) -> Option<&'a Arc<SemanticTree>> {
        match &self.live {
            Some(live) => Some(live.tree),
            None => self.viewer.shown(self.steps).tree,
        }
    }

    fn picker_bar(&self) -> Element<'a, Message> {
        let hovered = self
            .viewer
            .hovered
            .zip(self.tree())
            .and_then(|(id, tree)| crate::inspect::picked(tree, id))
            .and_then(|picked| picked.recommended());
        let line: Element<'a, Message> = match hovered {
            Some(code) => semantic(text(code.clone()).size(size::CODE).font(MONO))
                .role(role::Text)
                .name(code)
                .into(),
            None => text("Hover the snapshot to see a locator, click to pick it")
                .size(size::BODY)
                .style(style::muted)
                .into(),
        };
        container(
            row![
                parts::toned_icon(lucide!(Crosshair), 16.0, Tone::Info),
                container(line).width(Length::Fill).clip(true),
                parts::kbd("Esc"),
            ]
            .spacing(space::SM)
            .align_y(Alignment::Center),
        )
        .padding([space::XS, space::SM])
        .style(style::banner(Tone::Info))
        .into()
    }

    fn details(&self) -> Element<'a, Message> {
        let on = self.on;
        let strip = parts::tabs(
            "Details",
            &DetailTab::ALL,
            self.viewer.tab,
            DetailTab::label,
            move |tab| on(ViewerMessage::Tab(tab)),
        );
        let step = self.steps.get(self.viewer.selected);
        let content: Element<'a, Message> = match (self.viewer.tab, step) {
            (DetailTab::Locator, _) => self.locator_tab(),
            (DetailTab::Attachments, _) => self.attachments_tab(),
            (_, None) => parts::empty(
                lucide!(ListChecks),
                "No step selected",
                "Steps appear here as the test runs.",
                None,
            ),
            (DetailTab::Call, Some(step)) => call_tab(step),
            (DetailTab::Log, Some(step)) => log_tab(step),
            (DetailTab::Tasks, Some(step)) => tasks_tab(step),
            (DetailTab::Messages, Some(step)) => messages_tab(step),
            (DetailTab::State, Some(step)) => state_tab(step),
            (DetailTab::Tree, Some(step)) => self.tree_tab(step),
            (DetailTab::Source, Some(step)) => source_tab(step),
        };
        let panel = semantic(container(content).width(Length::Fill).height(Length::Fill))
            .role(role::TabPanel)
            .name(self.viewer.tab.label());
        parts::panel(column![strip, panel].spacing(space::SM))
    }

    fn locator_tab(&self) -> Element<'a, Message> {
        let on = self.on;
        let field = semantic(
            input("role=button[name=\"Save\"]", &self.viewer.locator)
                .on_input(move |l| on(ViewerMessage::LocatorChanged(l))),
        )
        .role(role::TextBox)
        .name("Locator")
        .value(self.viewer.locator.as_str());
        let matches: Element<'a, Message> = match (self.tree(), self.viewer.locator.trim()) {
            (_, "") => parts::quiet("Type a locator to outline what it matches in the snapshot."),
            (None, _) => parts::quiet("There is no snapshot to match against."),
            (Some(tree), _) => {
                let query = self.viewer.query(tree);
                match query.error {
                    Some(error) => parts::error(&error),
                    None => {
                        let count = query.matches.len();
                        let tone = match count {
                            0 => Tone::Danger,
                            1 => Tone::Success,
                            _ => Tone::Warning,
                        };
                        let label = match count {
                            1 => "1 match".to_owned(),
                            n => format!("{n} matches"),
                        };
                        parts::tone_badge(label, tone)
                    }
                }
            }
        };
        let picked: Element<'a, Message> = match &self.viewer.picked {
            None => parts::empty(
                lucide!(Crosshair),
                "Pick a node",
                "Press Pick locator, or P, then click the snapshot to get the best locator for what is there.",
                Some(parts::hinted(
                    "Pick locator",
                    Some(lucide!(Crosshair)),
                    Variant::Primary,
                    hint("Pick a locator"),
                    Some(on(ViewerMessage::TogglePicking)),
                )),
            ),
            Some(picked) => super::others::locators(picked),
        };
        scrollable(
            column![
                parts::eyebrow("Try a locator"),
                field,
                matches,
                parts::rule(),
                parts::eyebrow("Picked node"),
                picked,
            ]
            .spacing(space::SM),
        )
        .height(Length::Fill)
        .into()
    }

    fn attachments_tab(&self) -> Element<'a, Message> {
        if self.attachments.is_empty() {
            return parts::empty(
                lucide!(Paperclip),
                "No attachments",
                "Files a test attaches with Harness::attach, and the screenshot of a failed expect, show here.",
                None,
            );
        }
        let items: Vec<Element<'a, Message>> = self
            .attachments
            .iter()
            .map(|attachment| {
                let preview: Option<Element<'a, Message>> =
                    match (&attachment.image, &attachment.text) {
                        (Some(image), _) => Some(
                            container(compare(None, Some(image), 0.0))
                                .height(Length::Fixed(160.0))
                                .width(Length::Fill)
                                .style(style::well)
                                .into(),
                        ),
                        (None, Some(text_body)) => Some(
                            container(
                                text(text_body.lines().take(12).collect::<Vec<_>>().join("\n"))
                                    .size(size::CODE)
                                    .font(MONO),
                            )
                            .padding(space::SM)
                            .width(Length::Fill)
                            .style(style::well)
                            .into(),
                        ),
                        (None, None) => None,
                    };
                let head = row![
                    parts::icon(
                        if attachment.image.is_some() {
                            lucide!(Image)
                        } else {
                            lucide!(FileText)
                        },
                        16.0
                    ),
                    text(attachment.name.as_str()).size(size::BODY).font(MONO),
                    text(attachment.size_label())
                        .size(size::CAPTION)
                        .style(style::muted),
                    Space::new().width(Length::Fill),
                    parts::action(
                        "Save",
                        Some(lucide!(Download)),
                        Variant::Outline,
                        Some(Message::SaveAttachment(attachment.name.clone())),
                    ),
                ]
                .spacing(space::SM)
                .align_y(Alignment::Center);
                let mut body = column![head].spacing(space::XS);
                if let Some(preview) = preview {
                    body = body.push(preview);
                }
                semantic(container(body).padding([space::XS, 0.0]))
                    .role(role::ListItem)
                    .name(attachment.name.clone())
                    .into()
            })
            .collect();
        parts::rows("Attachments", items, parts::quiet("No attachments"))
    }

    fn tree_tab(&self, step: &'a StepModel) -> Element<'a, Message> {
        let tree = &step.tree_after;
        let mut items: Vec<Element<'a, Message>> = Vec::new();
        for root in tree.roots() {
            self.tree_rows(step, tree, *root, 0, &mut items);
        }
        for removed in &step.diff.removed {
            let label = removed.to_string();
            items.push(
                semantic(
                    text(format!("- {label}"))
                        .size(size::CODE)
                        .font(MONO)
                        .style(style::toned(Tone::Danger)),
                )
                .role(role::TreeItem)
                .name(label)
                .description("removed")
                .into(),
            );
        }
        if items.is_empty() {
            return parts::empty(
                lucide!(ListTree),
                "The tree is empty",
                "Nothing in this window reported a role.",
                None,
            );
        }
        let summary = format!(
            "{} added, {} changed, {} removed",
            step.diff.added.len(),
            step.diff.changed.len(),
            step.diff.removed.len()
        );
        column![
            text(summary).size(size::CAPTION).style(style::muted),
            scrollable(
                semantic(column(items).spacing(1).width(Length::Fill))
                    .role(role::Tree)
                    .name("Semantic tree"),
            )
            .height(Length::Fill),
        ]
        .spacing(space::XS)
        .into()
    }

    fn tree_rows(
        &self,
        step: &'a StepModel,
        tree: &'a SemanticTree,
        id: NodeId,
        depth: u16,
        rows: &mut Vec<Element<'a, Message>>,
    ) {
        let on = self.on;
        let Some(node) = tree.get(id) else {
            return;
        };
        let shown = !node.ignored && !(node.role == Role::Window && node.parent.is_none());
        let next = if shown { depth + 1 } else { depth };
        if shown {
            let label = match &node.name {
                Some(name) => format!("{} \"{name}\"", node.role.selector_name()),
                None => node.role.selector_name().to_owned(),
            };
            let change = if step.diff.added.contains(&node.path) {
                Some((Tone::Success, "added".to_owned()))
            } else {
                step.diff
                    .changed
                    .iter()
                    .find(|c| c.path == node.path)
                    .map(|c| (Tone::Warning, format!("changed: {}", c.fields.join(", "))))
            };
            let picked = self.viewer.picked.as_ref().is_some_and(|p| p.node == id);
            let hovered = self.viewer.hovered == Some(id);
            let mut line = row![
                Space::new().width(Length::Fixed(f32::from(depth) * 14.0)),
                text(label.clone()).size(size::CODE).font(MONO),
            ]
            .spacing(space::XS)
            .align_y(Alignment::Center);
            if let Some((tone, change)) = &change {
                line = line.push(
                    text(change.clone())
                        .size(size::CAPTION)
                        .style(style::toned(*tone)),
                );
            }
            let body = container(line)
                .padding([1.0, space::XS])
                .width(Length::Fill)
                .style(style::row(picked, hovered, Tone::Neutral));
            let area = mouse_area(body)
                .on_enter(on(ViewerMessage::TreeHovered(Some(id))))
                .on_exit(on(ViewerMessage::TreeHovered(None)))
                .on_press(on(ViewerMessage::TreePicked(id)));
            let mut item = semantic(area)
                .role(role::TreeItem)
                .name(label)
                .level(depth + 1)
                .selected(picked);
            if let Some((_, change)) = change {
                item = item.description(change);
            }
            rows.push(item.into());
        }
        for child in &node.children {
            self.tree_rows(step, tree, *child, next, rows);
        }
    }
}

/// What the outline colours mean.
fn legend<'a>() -> Element<'a, Message> {
    let swatch = |tone: Tone, label: &'a str| {
        row![
            container(Space::new().width(8.0).height(8.0)).style(move |theme: &iced::Theme| {
                container::Style {
                    background: Some(iced::Background::Color(tone.colour(theme))),
                    border: iced::Border::default().rounded(2.0),
                    ..container::Style::default()
                }
            }),
            text(label).size(size::CAPTION).style(style::muted),
        ]
        .spacing(space::XS)
        .align_y(Alignment::Center)
    };
    row![
        swatch(Tone::Danger, "Target"),
        swatch(Tone::Info, "Picked"),
        swatch(Tone::Warning, "Matches"),
    ]
    .spacing(space::MD)
    .into()
}

fn call_tab(step: &StepModel) -> Element<'_, Message> {
    let location = step.location();
    let mut lines = column![
        parts::property("Call", step.label.clone(), true),
        parts::property(
            "Result",
            if step.failed() { "Failed" } else { "Passed" },
            false
        ),
        parts::property("Started", duration(step.step.virtual_start), false),
        parts::property("Took", duration(step.duration()), false),
        parts::property(
            "Source",
            format!("{}:{}", location.file, location.line),
            true
        ),
    ]
    .spacing(space::XS);
    if let Some(locator) = step.locator() {
        lines = lines.push(
            row![
                container(parts::property("Locator", locator, true)).width(Length::Fill),
                parts::action(
                    "Copy locator",
                    Some(lucide!(Copy)),
                    Variant::Outline,
                    Some(Message::CopyText(crate::viewer::sel_code(locator))),
                ),
            ]
            .spacing(space::SM)
            .align_y(Alignment::Center),
        );
    }
    if let Some(point) = step.action_point() {
        lines = lines.push(parts::property(
            "Point",
            format!("{:.1}, {:.1}", point.x, point.y),
            true,
        ));
    }
    lines = lines.push(parts::property(
        "Activity",
        format!(
            "{} messages, {} task changes, {} log lines",
            step.step.messages.len(),
            step.step.tasks.len(),
            step.step.log.len() + step.step.attempts.len()
        ),
        false,
    ));
    let mut page = column![lines].spacing(space::MD);
    if let Some(failure) = step.failure() {
        page = page.push(parts::error(failure));
    }
    scrollable(page).height(Length::Fill).into()
}

fn log_tab(step: &StepModel) -> Element<'_, Message> {
    let mut entries: Vec<(
        icedwright_types::VirtualDuration,
        Element<'_, Message>,
        String,
    )> = step
        .step
        .log
        .iter()
        .map(|line| {
            (
                line.at,
                parts::toned_icon(lucide!(ChevronRight), 14.0, Tone::Neutral),
                line.text.clone(),
            )
        })
        .collect();
    entries.extend(step.step.attempts.iter().map(|attempt| {
        let tone = if attempt.matched == 1 {
            Tone::Success
        } else {
            Tone::Warning
        };
        (
            attempt.at,
            parts::toned_icon(lucide!(Hourglass), 14.0, tone),
            format!("{} ({} matched)", attempt.detail, attempt.matched),
        )
    }));
    entries.sort_by_key(|(at, _, _)| *at);
    let items = entries
        .into_iter()
        .map(|(at, glyph, line)| {
            parts::list_item(
                line.clone(),
                Some(glyph),
                row![
                    text(duration(at))
                        .size(size::CAPTION)
                        .font(MONO)
                        .style(style::muted)
                        .width(Length::Fixed(64.0)),
                    text(line).size(size::BODY),
                ]
                .spacing(space::SM)
                .into(),
                None,
            )
        })
        .collect();
    parts::rows(
        "Call log",
        items,
        parts::empty(
            lucide!(Logs),
            "Nothing logged",
            "Actions log how they waited and where they clicked, and expects log each attempt.",
            None,
        ),
    )
}

fn tasks_tab(step: &StepModel) -> Element<'_, Message> {
    let items = step
        .step
        .tasks
        .iter()
        .map(|task| {
            let name = task.name.as_deref().unwrap_or("unnamed task");
            let change = task_change_label(&task.change);
            let tone = match task.change {
                icedwright_trace::TraceTaskChange::Failed { .. }
                | icedwright_trace::TraceTaskChange::Aborted => Tone::Danger,
                icedwright_trace::TraceTaskChange::Held => Tone::Warning,
                icedwright_trace::TraceTaskChange::Finished
                | icedwright_trace::TraceTaskChange::Resolved => Tone::Success,
                _ => Tone::Info,
            };
            parts::list_item(
                format!("{} {name} {change}", task.id),
                Some(parts::toned_icon(lucide!(Workflow), 14.0, tone)),
                row![
                    text(duration(task.at))
                        .size(size::CAPTION)
                        .font(MONO)
                        .style(style::muted)
                        .width(Length::Fixed(64.0)),
                    text(format!("{} {name}", task.id))
                        .size(size::CODE)
                        .font(MONO),
                ]
                .spacing(space::SM)
                .into(),
                Some(parts::tone_badge(change, tone)),
            )
        })
        .collect();
    parts::rows(
        "Tasks",
        items,
        parts::empty(
            lucide!(Workflow),
            "No task activity",
            "Tasks the app started, held, released or finished during this step show here.",
            None,
        ),
    )
}

fn messages_tab(step: &StepModel) -> Element<'_, Message> {
    let items = step
        .step
        .messages
        .iter()
        .map(|message| {
            let origin = origin_label(&message.origin);
            parts::list_item(
                format!("{} {} from {origin}", message.at, message.debug),
                Some(parts::icon(lucide!(MessageSquare), 14.0)),
                column![
                    text(message.debug.as_str()).size(size::CODE).font(MONO),
                    text(format!("{} from {origin}", duration(message.at)))
                        .size(size::CAPTION)
                        .style(style::muted),
                ]
                .into(),
                None,
            )
        })
        .collect();
    parts::rows(
        "Messages",
        items,
        parts::empty(
            lucide!(MessageSquare),
            "No messages",
            "Messages the app's update received during this step show here, like a console.",
            None,
        ),
    )
}

fn state_tab(step: &StepModel) -> Element<'_, Message> {
    let Some(diff) = &step.step.state_diff else {
        return parts::empty(
            lucide!(Code),
            "No state recorded",
            "Call trace_state() on the harness builder to record the state before and after each step.",
            None,
        );
    };
    let lines = diff.lines().map(|line| {
        let tone = match line.chars().next() {
            Some('+') if !line.starts_with("+++") => Tone::Success,
            Some('-') if !line.starts_with("---") => Tone::Danger,
            _ => Tone::Neutral,
        };
        text(line.to_owned())
            .size(size::CODE)
            .font(MONO)
            .style(style::toned(tone))
            .into()
    });
    parts::code("State diff", column(lines).into())
}

fn source_tab(step: &StepModel) -> Element<'_, Message> {
    let location = step.location();
    let place = format!("{}:{}:{}", location.file, location.line, location.column);
    let Some(source) = &step.source else {
        return parts::empty(
            lucide!(Code),
            "Source not in the trace",
            format!("The step was called at {place}, but the trace does not carry that file."),
            None,
        );
    };
    let lines = source.around(6, 6).into_iter().map(|(number, line)| {
        let current = number == source.line;
        let body = row![
            text(format!("{number:>4}"))
                .size(size::CODE)
                .font(MONO)
                .style(style::muted),
            text(line.to_owned()).size(size::CODE).font(MONO),
        ]
        .spacing(space::MD);
        let line: Element<'_, Message> = container(body)
            .width(Length::Fill)
            .padding([0.0, space::XS])
            .style(style::row(current, false, Tone::Neutral))
            .into();
        if current {
            semantic(line)
                .role(role::Row)
                .name(source.current().unwrap_or_default().to_owned())
                .selected(true)
                .into()
        } else {
            line
        }
    });
    column![
        text(place)
            .size(size::CAPTION)
            .font(MONO)
            .style(style::muted),
        parts::code("Source", column(lines).into()),
    ]
    .spacing(space::XS)
    .into()
}
