//! Studio's window: a sidebar of modes beside the mode's page. Every control is annotated
//! with a role and a name, so studio's own tests find it the way a person would.

use iced::widget::{Space, column, container, mouse_area, row, scrollable, span, text};
use iced::{Element, Font, Length};
use iced_cube::feedback::badge::{self, badge};
use iced_cube::layout::split_pane::split_pane;
use iced_cube::navigation::sidebar;
use iced_cube::primitives::button::{Variant, button};
use iced_cube::primitives::input::input;
use iced_cube::selectable_text::selectable_text;
use icedwright_probe::{role, semantic};
use icedwright_semantics::{NodeId, SemanticTree};
use icedwright_trace::StepOutcome;
use icedwright_types::{Rect, Role};

use crate::frame::FrameImage;
use crate::inspect::{self, Picked};
use crate::model::{StepModel, TraceModel, origin_label, step_label, task_change_label};
use crate::recorder::CodeStyle;
use crate::review::ReviewEntry;
use crate::studio::{DetailTab, Message, Mode, Studio};
use crate::widgets::compare::{compare, frame_view};
use crate::widgets::timeline::{Tick, timeline};

const GAP: f32 = 8.0;
const PAD: f32 = 12.0;

/// The monospace face the harness bundles, for code and tree rows.
const MONO: Font = Font::with_name("JetBrains Mono");

fn action<'a>(label: &'a str, message: Option<Message>) -> Element<'a, Message> {
    let disabled = message.is_none();
    semantic(
        button(label)
            .variant(Variant::Secondary)
            .on_press_maybe(message),
    )
    .role(role::Button)
    .name(label)
    .disabled(disabled)
    .into()
}

fn heading<'a>(label: String) -> Element<'a, Message> {
    let shown = label.clone();
    semantic(text(shown).size(18).font(iced_cube::theme::semibold()))
        .role(role::Heading)
        .name(label)
        .level(1)
        .into()
}

/// The first line of `message`, with the whole of it as the alert's description.
fn alert<'a>(message: &str) -> Element<'a, Message> {
    let first = message.lines().next().unwrap_or_default().to_owned();
    semantic(text(first.clone()))
        .role(role::Alert)
        .name(first)
        .description(message.to_owned())
        .into()
}

fn hint<'a>(message: &'a str) -> Element<'a, Message> {
    text(message).into()
}

fn list<'a>(name: &'static str, rows: Vec<String>, empty: &'a str) -> Element<'a, Message> {
    if rows.is_empty() {
        return hint(empty);
    }
    let items: Vec<Element<'a, Message>> = rows
        .into_iter()
        .map(|row| {
            let shown = row.clone();
            semantic(text(shown).font(MONO).size(13))
                .role(role::ListItem)
                .name(row)
                .into()
        })
        .collect();
    let rows = column(items).spacing(4).width(Length::Fill);
    scrollable(semantic(rows).role(role::List).name(name))
        .height(Length::Fill)
        .into()
}

impl Studio {
    /// The window.
    pub fn view(&self) -> Element<'_, Message> {
        let nav = semantic(
            sidebar::sidebar(&self.nav)
                .breakpoint(0.0)
                .on_event(Message::Nav),
        )
        .role(role::Navigation)
        .name("Modes");
        let page = match self.mode {
            Mode::Trace => self.trace_page(),
            Mode::Inspector => self.inspector_page(),
            Mode::Recorder => self.recorder_page(),
            Mode::Headed => self.headed_page(),
            Mode::Review => self.review_page(),
            Mode::Coverage => self.coverage_page(),
        };
        row![nav, container(page).padding(PAD).width(Length::Fill)].into()
    }

    fn trace_page(&self) -> Element<'_, Message> {
        let Some(model) = &self.trace.model else {
            let note: Element<'_, Message> =
                match (&self.trace.error, self.trace.loading, &self.trace.path) {
                    (Some(error), _, _) => alert(error),
                    (None, true, Some(path)) => text(format!("Opening {}", path.display())).into(),
                    _ => hint("Open a trace with: icedwright-studio trace path/to/test.iwtrace"),
                };
            return column![heading("Trace".to_owned()), note]
                .spacing(GAP)
                .into();
        };
        let Some(step) = model.steps.get(self.trace.selected) else {
            return column![
                heading(model.meta.test.clone()),
                hint("The trace has no steps.")
            ]
            .spacing(GAP)
            .into();
        };
        let failed = model.steps.iter().any(StepModel::failed);
        let outcome = if failed {
            badge("failed").variant(badge::Variant::Destructive)
        } else {
            badge("passed").variant(badge::Variant::Success)
        };
        let mut header: Vec<Element<'_, Message>> = vec![
            heading(model.meta.test.clone()),
            outcome.into(),
            text(format!("{} steps", model.steps.len())).into(),
            text(format!("written by icedwright {}", model.written_by)).into(),
        ];
        if model.frames_dropped > 0 {
            header.push(
                text(format!(
                    "{} frames dropped to fit the size cap",
                    model.frames_dropped
                ))
                .into(),
            );
        }
        let header = row(header)
            .spacing(GAP)
            .align_y(iced::Alignment::Center)
            .wrap();
        let mut page = column![header].spacing(GAP);
        if let Some(failure) = &model.meta.failure {
            page = page.push(alert(failure));
        }
        page = page.push(self.timeline(model));
        let main = split_pane(
            &self.details,
            self.frame_pane(step),
            self.details_pane(step),
        )
        .stack_below(900.0)
        .on_event(Message::Details);
        let body = split_pane(&self.panes, self.step_list(model), main)
            .stack_below(700.0)
            .on_event(Message::Panes);
        page.push(body).into()
    }

    fn timeline<'a>(&self, model: &'a TraceModel) -> Element<'a, Message> {
        let ticks = model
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
        let last = model.steps.len().saturating_sub(1);
        semantic(timeline(ticks, self.trace.selected, Message::SelectStep))
            .role(role::Slider)
            .name("Timeline")
            .range(self.trace.selected as f64, 0.0..=last as f64)
            .into()
    }

    fn step_list<'a>(&self, model: &'a TraceModel) -> Element<'a, Message> {
        let rows: Vec<Element<'a, Message>> = model
            .steps
            .iter()
            .enumerate()
            .map(|(index, step)| {
                let selected = index == self.trace.selected;
                let label = format!("{} {}", index + 1, step.label);
                let item = button(label.clone())
                    .variant(if selected {
                        Variant::Secondary
                    } else {
                        Variant::Ghost
                    })
                    .align_x(iced::Alignment::Start)
                    .width(Length::Fill)
                    .on_press(Message::SelectStep(index));
                let mut line = row![item].spacing(4).align_y(iced::Alignment::Center);
                if step.failed() {
                    line = line.push(badge("failed").variant(badge::Variant::Destructive));
                }
                semantic(line)
                    .role(role::ListItem)
                    .name(label)
                    .selected(selected)
                    .into()
            })
            .collect();
        scrollable(
            semantic(column(rows).spacing(2).width(Length::Fill))
                .role(role::List)
                .name("Steps"),
        )
        .height(Length::Fill)
        .into()
    }

    fn outlines(&self, step: &StepModel, tree: &SemanticTree) -> Vec<Rect> {
        let mut outlines: Vec<Rect> = step.acted_on().into_iter().collect();
        let hovered = self
            .trace
            .hovered
            .and_then(|id| tree.get(id))
            .map(|n| n.bounds);
        let picked = self.trace.picked.as_ref().map(|p| p.bounds);
        outlines.extend(hovered.into_iter().chain(picked));
        outlines.retain(|r| r.width > 0.0 && r.height > 0.0);
        outlines
    }

    fn frame_pane<'a>(&self, step: &'a StepModel) -> Element<'a, Message> {
        let number = self.trace.selected + 1;
        let description = match (&step.frame_before, &step.frame_after) {
            (Some(_), Some(_)) => format!("before and after step {number}"),
            (None, Some(_)) => format!("after step {number}"),
            (Some(_), None) => format!("before step {number}"),
            (None, None) => format!("no frame was kept for step {number}"),
        };
        let view = compare(
            step.frame_before.as_ref(),
            step.frame_after.as_ref(),
            self.trace.divider,
        )
        .outlines(self.outlines(step, &step.tree_after))
        .on_divider(Message::Divider)
        .on_hover(Message::FrameHovered)
        .on_press(Message::FramePressed);
        let frame = semantic(view)
            .role(role::Image)
            .name("Frame")
            .description(description.clone());
        let caption = text(
            if step.frame_before.is_some() && step.frame_after.is_some() {
                "Before is left of the divider, after is right of it".to_owned()
            } else {
                description
            },
        )
        .size(12);
        column![caption, frame].spacing(4).into()
    }

    fn details_pane<'a>(&'a self, step: &'a StepModel) -> Element<'a, Message> {
        let tabs: Vec<Element<'a, Message>> = DetailTab::ALL
            .iter()
            .map(|tab| {
                let active = *tab == self.trace.tab;
                semantic(
                    button(tab.label())
                        .variant(if active {
                            Variant::Secondary
                        } else {
                            Variant::Ghost
                        })
                        .on_press(Message::Tab(*tab)),
                )
                .role(role::Tab)
                .name(tab.label())
                .selected(active)
                .into()
            })
            .collect();
        let strip = semantic(row(tabs).spacing(2).wrap())
            .role(role::TabList)
            .name("Details");
        let content = match self.trace.tab {
            DetailTab::Tree => self.tree_pane(step),
            DetailTab::Messages => list(
                "Messages",
                step.step
                    .messages
                    .iter()
                    .map(|m| format!("{} {} from {}", m.at, m.debug, origin_label(&m.origin)))
                    .collect(),
                "No messages in this step.",
            ),
            DetailTab::Tasks => list(
                "Tasks",
                step.step
                    .tasks
                    .iter()
                    .map(|t| {
                        let name = t.name.as_deref().unwrap_or("unnamed");
                        format!("{} {} {name} {}", t.at, t.id, task_change_label(&t.change))
                    })
                    .collect(),
                "No task changes in this step.",
            ),
            DetailTab::State => match &step.step.state_diff {
                Some(diff) => scrollable(
                    selectable_text::<String, Message>(vec![span(diff.as_str())])
                        .font(MONO)
                        .size(13),
                )
                .into(),
                None => {
                    hint("No state diff; call trace_state() on the harness builder to record one.")
                }
            },
            DetailTab::Attempts => list(
                "Attempts",
                step.step
                    .attempts
                    .iter()
                    .map(|a| format!("{} matched {}: {}", a.at, a.matched, a.detail))
                    .collect(),
                "This step is not an expect.",
            ),
            DetailTab::Source => {
                let location = &step.step.location;
                let place = format!("{}:{}:{}", location.file, location.line, location.column);
                let line: Element<'a, Message> = match &step.source_line {
                    Some(line) => semantic(text(line.as_str()).font(MONO))
                        .role(role::Text)
                        .name(line.as_str())
                        .into(),
                    None => hint("The trace does not carry this file."),
                };
                column![text(place), line].spacing(GAP).into()
            }
            DetailTab::Locators => locators(self.trace.picked.as_ref()),
        };
        let panel = semantic(container(content).height(Length::Fill))
            .role(role::TabPanel)
            .name(self.trace.tab.label());
        column![strip, panel].spacing(GAP).into()
    }

    fn tree_pane<'a>(&self, step: &'a StepModel) -> Element<'a, Message> {
        let tree = &step.tree_after;
        let mut rows: Vec<Element<'a, Message>> = Vec::new();
        for root in tree.roots() {
            self.tree_rows(step, tree, *root, 0, &mut rows);
        }
        for removed in &step.diff.removed {
            let label = removed.to_string();
            rows.push(
                semantic(text(format!("- {label}")).font(MONO).size(13))
                    .role(role::TreeItem)
                    .name(label)
                    .description("removed")
                    .into(),
            );
        }
        if rows.is_empty() {
            return hint("The tree is empty.");
        }
        scrollable(
            semantic(column(rows).spacing(1).width(Length::Fill))
                .role(role::Tree)
                .name("Semantic tree"),
        )
        .height(Length::Fill)
        .into()
    }

    fn tree_rows<'a>(
        &self,
        step: &'a StepModel,
        tree: &'a SemanticTree,
        id: NodeId,
        depth: u16,
        rows: &mut Vec<Element<'a, Message>>,
    ) {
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
                Some("added".to_owned())
            } else {
                step.diff
                    .changed
                    .iter()
                    .find(|c| c.path == node.path)
                    .map(|c| format!("changed: {}", c.fields.join(", ")))
            };
            let mark = match &change {
                Some(c) if c == "added" => "+ ",
                Some(_) => "~ ",
                None => "  ",
            };
            let indent = "  ".repeat(usize::from(depth));
            let line = match &change {
                Some(change) if change != "added" => format!("{indent}{mark}{label}  ({change})"),
                _ => format!("{indent}{mark}{label}"),
            };
            let picked = self.trace.picked.as_ref().is_some_and(|p| p.node == id);
            let hovered = self.trace.hovered == Some(id);
            let body = container(text(line).font(MONO).size(13))
                .width(Length::Fill)
                .style(move |theme: &iced::Theme| {
                    let tokens = iced_cube::theme::Tokens::of(theme);
                    let background = (picked || hovered).then_some(tokens.accent);
                    container::Style {
                        background: background.map(iced::Background::Color),
                        ..container::Style::default()
                    }
                });
            let row = mouse_area(body)
                .on_enter(Message::TreeHovered(Some(id)))
                .on_exit(Message::TreeHovered(None))
                .on_press(Message::TreePicked(id));
            let mut item = semantic(row)
                .role(role::TreeItem)
                .name(label)
                .level(depth + 1)
                .selected(picked);
            if let Some(change) = change {
                item = item.description(change);
            }
            rows.push(item.into());
        }
        for child in &node.children {
            self.tree_rows(step, tree, *child, next, rows);
        }
    }

    fn inspector_page(&self) -> Element<'_, Message> {
        let inspector = &self.inspector;
        let socket = semantic(
            input("Socket (empty for the only running app)", &inspector.socket)
                .on_input(Message::SocketChanged),
        )
        .role(role::TextBox)
        .name("Socket")
        .value(inspector.socket.as_str());
        let busy = inspector.busy;
        let controls = row![
            container(socket).width(Length::Fill),
            action("Attach", (!busy).then_some(Message::Connect)),
            action(
                "Refresh",
                (inspector.live.is_some() && !busy).then_some(Message::Refresh)
            ),
        ]
        .spacing(GAP)
        .align_y(iced::Alignment::Center);
        let mut page = column![heading("Inspector".to_owned()), controls].spacing(GAP);
        if let Some(error) = &inspector.error {
            page = page.push(alert(error));
        }
        let Some(inspection) = &inspector.inspection else {
            return page
                .push(hint(
                    "Attach to an app built with the probe's remote feature.",
                ))
                .into();
        };
        let query = inspect::query(&inspection.tree, &inspector.query);
        let mut outlines: Vec<Rect> = query.matches.clone();
        outlines.extend(
            inspector
                .hovered
                .iter()
                .chain(&inspector.picked)
                .map(|p| p.bounds),
        );
        let frame = semantic(
            frame_view(inspection.frame.as_ref())
                .outlines(outlines)
                .on_hover(Message::LiveHovered)
                .on_press(Message::LivePressed),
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
            (Some(error), _) => alert(error),
            (None, true) => hint("Type a locator to highlight what it matches."),
            (None, false) => {
                let label = format!("{} matches", query.matches.len());
                semantic(text(label.clone()))
                    .role(role::Status)
                    .name(label)
                    .into()
            }
        };
        let side = column![
            text("Under the pointer").font(iced_cube::theme::semibold()),
            locators(inspector.hovered.as_ref()),
            text("Picked").font(iced_cube::theme::semibold()),
            locators(inspector.picked.as_ref()),
            locator,
            count,
        ]
        .spacing(GAP)
        .width(Length::Fixed(360.0));
        let missing_annotations = inspection
            .tree
            .iter()
            .all(|n| !n.sources.annotation && !n.sources.component);
        if missing_annotations {
            page = page.push(hint(
                "This app has no annotations, so suggestions come from inferred roles and text; see the Annotating your app guide.",
            ));
        }
        page.push(row![container(frame).width(Length::Fill), side].spacing(GAP))
            .into()
    }

    fn recorder_page(&self) -> Element<'_, Message> {
        let recorder = &self.recorder;
        let attached = self.inspector.live.is_some();
        let picked = self.inspector.picked.is_some();
        let style = match recorder.options.style {
            CodeStyle::Builder => ("Use sel! literals", CodeStyle::Selectors),
            CodeStyle::Selectors => ("Use builder calls", CodeStyle::Builder),
        };
        let controls = row![
            action(
                "Start recording",
                (attached && !recorder.recording).then_some(Message::StartRecording)
            ),
            action("Stop", recorder.recording.then_some(Message::StopRecording)),
            action(style.0, Some(Message::Style(style.1))),
            action("Expect visible", picked.then_some(Message::ExpectVisible)),
            action("Expect text", picked.then_some(Message::ExpectText)),
            action("Copy", Some(Message::CopyCode)),
        ]
        .spacing(GAP)
        .wrap();
        let mut page = column![heading("Recorder".to_owned()), controls].spacing(GAP);
        if !attached {
            page = page.push(hint(
                "Attach to an app in the inspector, then start recording.",
            ));
        }
        if recorder.recording {
            let status = "Recording";
            page = page.push(semantic(text(status)).role(role::Status).name(status));
        }
        if let Some(error) = &recorder.error {
            page = page.push(alert(error));
        }
        let code = selectable_text::<String, Message>(vec![span(recorder.code.as_str())])
            .font(MONO)
            .size(13);
        page.push(
            semantic(scrollable(code).height(Length::Fill))
                .role(role::Region)
                .name("Emitted test"),
        )
        .into()
    }

    fn headed_page(&self) -> Element<'_, Message> {
        let headed = &self.headed;
        let mut page = column![heading("Headed tests".to_owned())].spacing(GAP);
        if let Some(error) = &headed.error {
            page = page.push(alert(error));
        }
        if headed.tests.is_empty() {
            return page
                .push(hint(
                    "Waiting for tests run with ICEDWRIGHT_HEADED=1 to connect.",
                ))
                .into();
        }
        let tabs: Vec<Element<'_, Message>> = headed
            .tests
            .iter()
            .map(|(connection, test)| {
                let active = headed.active == Some(*connection);
                semantic(
                    button(test.test.as_str())
                        .variant(if active {
                            Variant::Secondary
                        } else {
                            Variant::Ghost
                        })
                        .on_press(Message::HeadedTab(*connection)),
                )
                .role(role::Tab)
                .name(test.test.as_str())
                .selected(active)
                .into()
            })
            .collect();
        page = page.push(
            semantic(row(tabs).spacing(2).width(Length::Fill))
                .role(role::TabList)
                .name("Tests"),
        );
        let Some(test) = headed.active.and_then(|c| headed.tests.get(&c)) else {
            return page.into();
        };
        let status = match (&test.finished, &test.paused) {
            (Some(None), _) => "Passed".to_owned(),
            (Some(Some(failure)), _) => format!("Failed: {failure}"),
            (None, Some(Some(next))) => format!("Paused before {next}"),
            (None, Some(None)) => "Paused".to_owned(),
            (None, None) => "Running".to_owned(),
        };
        let paused = test.paused.is_some();
        let controls = row![
            semantic(text(status.clone()))
                .role(role::Status)
                .name(status),
            Space::new().width(Length::Fill),
            action("Continue", paused.then_some(Message::Continue)),
            action("Run", paused.then_some(Message::Run)),
        ]
        .spacing(GAP)
        .align_y(iced::Alignment::Center);
        let steps = list(
            "Steps",
            test.steps
                .iter()
                .enumerate()
                .map(|(i, step)| {
                    let failed = matches!(
                        step.outcome,
                        StepOutcome::Failed { .. } | StepOutcome::Panicked { .. }
                    );
                    let mark = if failed { " (failed)" } else { "" };
                    format!("{} {}{mark}", i + 1, step_label(&step.kind))
                })
                .collect(),
            "No steps yet.",
        );
        let frame = semantic(frame_view(test.frame.as_ref()))
            .role(role::Image)
            .name("Live frame");
        page.push(controls)
            .push(
                row![
                    container(steps).width(Length::FillPortion(1)),
                    container(frame).width(Length::FillPortion(3))
                ]
                .spacing(GAP),
            )
            .into()
    }

    fn review_page(&self) -> Element<'_, Message> {
        let review = &self.review;
        let busy = review.loading || review.deciding;
        let out_dir =
            semantic(input("target/icedwright", &review.out_dir).on_input(Message::OutDirChanged))
                .role(role::TextBox)
                .name("Output directory")
                .value(review.out_dir.as_str());
        let controls = row![
            container(out_dir).width(Length::Fill),
            action("Refresh", (!busy).then_some(Message::LoadPending)),
        ]
        .spacing(GAP)
        .align_y(iced::Alignment::Center);
        let mut page = column![heading("Review".to_owned()), controls].spacing(GAP);
        if let Some(status) = &review.status {
            page = page.push(status_line(status.clone()));
        }
        if let Some(error) = &review.error {
            page = page.push(alert(error));
        }
        let Some(pending) = &review.pending else {
            let note = if review.loading {
                "Reading pending snapshots."
            } else {
                "Refresh to list the snapshots that failed or had no baseline."
            };
            return page.push(hint(note)).into();
        };
        let count = pending.visual.len();
        let plural = if count == 1 { "" } else { "s" };
        page = page.push(status_line(format!(
            "{count} pending visual snapshot{plural} in {}",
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
            page = page.push(status_line(insta));
        }
        if pending.visual.is_empty() {
            return page.push(hint("No visual snapshots are pending.")).into();
        }
        let rows: Vec<Element<'_, Message>> = pending
            .visual
            .iter()
            .enumerate()
            .map(|(index, entry)| {
                let selected = index == review.selected;
                let label = entry.label();
                let item = button(label.clone())
                    .variant(if selected {
                        Variant::Secondary
                    } else {
                        Variant::Ghost
                    })
                    .align_x(iced::Alignment::Start)
                    .width(Length::Fill)
                    .on_press(Message::SelectPending(index));
                let kind = badge(entry.snapshot.record.kind.clone()).variant(
                    if entry.snapshot.record.kind == "new" {
                        badge::Variant::Secondary
                    } else {
                        badge::Variant::Destructive
                    },
                );
                semantic(row![item, kind].spacing(4).align_y(iced::Alignment::Center))
                    .role(role::ListItem)
                    .name(label)
                    .selected(selected)
                    .into()
            })
            .collect();
        let list =
            semantic(scrollable(column(rows).spacing(2).width(Length::Fill)).height(Length::Fill))
                .role(role::List)
                .name("Pending snapshots");
        let detail: Element<'_, Message> = match review.chosen() {
            Some(entry) => self.pending_detail(entry),
            None => hint("Choose a snapshot."),
        };
        page.push(
            row![container(list).width(Length::Fixed(320.0)), detail]
                .spacing(GAP)
                .height(Length::Fill),
        )
        .into()
    }

    fn pending_detail<'a>(&self, entry: &'a ReviewEntry) -> Element<'a, Message> {
        let busy = self.review.loading || self.review.deciding;
        let record = &entry.snapshot.record;
        let summary = format!("{}, {}", record.kind, entry.score());
        let controls = row![
            semantic(text(summary.clone()))
                .role(role::Status)
                .name(summary),
            Space::new().width(Length::Fill),
            action("Accept", (!busy).then_some(Message::Accept)),
            action("Reject", (!busy).then_some(Message::Reject)),
        ]
        .spacing(GAP)
        .align_y(iced::Alignment::Center);
        let images = row![
            image_pane("Baseline", entry.baseline.as_ref(), "no baseline"),
            image_pane("Actual", entry.actual.as_ref(), "no actual render"),
            image_pane("Diff", entry.diff.as_ref(), "no diff"),
        ]
        .spacing(GAP)
        .height(Length::Fill);
        column![
            text(record.snapshot.as_str()).font(iced_cube::theme::semibold()),
            text(format!("baseline {}", record.baseline.display())).size(12),
            controls,
            images,
        ]
        .spacing(GAP)
        .width(Length::Fill)
        .into()
    }

    fn coverage_page(&self) -> Element<'_, Message> {
        let coverage = &self.coverage;
        let path = semantic(
            input("target/icedwright/coverage-merged.json", &coverage.path)
                .on_input(Message::CoveragePathChanged)
                .on_submit(Message::OpenCoverage),
        )
        .role(role::TextBox)
        .name("Coverage file")
        .value(coverage.path.as_str());
        let controls = row![
            container(path).width(Length::Fill),
            action("Open", (!coverage.loading).then_some(Message::OpenCoverage)),
        ]
        .spacing(GAP)
        .align_y(iced::Alignment::Center);
        let mut page = column![heading("Coverage".to_owned()), controls].spacing(GAP);
        if let Some(error) = &coverage.error {
            page = page.push(alert(error));
        }
        let Some(report) = &coverage.report else {
            let note = if coverage.loading {
                "Reading the coverage file."
            } else {
                "Open a test's coverage file, or the report from cargo icedwright coverage merge."
            };
            return page.push(hint(note)).into();
        };
        let interactive = report.acted.len() + report.untouched.len();
        let nodes = format!(
            "{} of {interactive} interactive nodes acted on, {} nodes seen",
            interactive - report.untouched.len(),
            report.seen
        );
        let variants: Element<'_, Message> = match &report.produced {
            Some(produced) => {
                let known = produced.len() + report.unproduced.len();
                let line = format!("{} of {known} message variants produced", produced.len());
                column![
                    status_line(line),
                    text("Produced").font(iced_cube::theme::semibold()),
                    list(
                        "Variants produced",
                        produced
                            .iter()
                            .map(|v| format!("{} x{}", v.name, v.count))
                            .collect(),
                        "No test produced a message.",
                    ),
                    text("Not produced").font(iced_cube::theme::semibold()),
                    list(
                        "Variants not produced",
                        report.unproduced.clone(),
                        "Every variant was produced.",
                    ),
                ]
                .spacing(GAP)
                .into()
            }
            None => hint(
                "This file has no message section; derive Messages on the message type to count variants.",
            ),
        };
        let nodes = column![
            status_line(nodes),
            text("Acted on").font(iced_cube::theme::semibold()),
            list(
                "Nodes acted on",
                report.acted.iter().map(|n| n.label()).collect(),
                "No test acted on a node.",
            ),
            text("Interactive, not acted on").font(iced_cube::theme::semibold()),
            list(
                "Nodes not acted on",
                report.untouched.iter().map(|n| n.label()).collect(),
                "Every interactive node was acted on.",
            ),
        ]
        .spacing(GAP);
        page.push(text(format!("Coverage of {}", report.test)))
            .push(
                row![
                    semantic(container(variants).width(Length::FillPortion(1)))
                        .role(role::Region)
                        .name("Message variants"),
                    semantic(container(nodes).width(Length::FillPortion(2)))
                        .role(role::Region)
                        .name("Semantic nodes"),
                ]
                .spacing(GAP)
                .height(Length::Fill),
            )
            .into()
    }
}

fn status_line<'a>(message: String) -> Element<'a, Message> {
    semantic(text(message.clone()))
        .role(role::Status)
        .name(message)
        .into()
}

/// One of review's images, with a caption and what is missing when it is absent.
fn image_pane<'a>(
    name: &'static str,
    frame: Option<&'a FrameImage>,
    missing: &'static str,
) -> Element<'a, Message> {
    let description = if frame.is_some() { name } else { missing };
    column![
        text(name).size(12),
        semantic(frame_view(frame))
            .role(role::Image)
            .name(name)
            .description(description),
    ]
    .spacing(4)
    .width(Length::FillPortion(1))
    .into()
}

fn locators(picked: Option<&Picked>) -> Element<'_, Message> {
    let Some(picked) = picked else {
        return hint("Hover or press a node to see its locators.");
    };
    if picked.candidates.is_empty() {
        return alert("No locator finds exactly this node; give it a test id.");
    }
    let mut rows: Vec<Element<'_, Message>> = vec![text(picked.path.as_str()).size(12).into()];
    for (index, candidate) in picked.candidates.iter().enumerate() {
        let code = candidate.suggestion.locator.to_rust_string("");
        let label = if index == 0 {
            "Recommended"
        } else {
            "Alternative"
        };
        let matches = format!("{label}, matches {}", candidate.matches);
        let mut entry = column![
            text(matches).size(12),
            semantic(text(code.clone()).font(MONO).size(13))
                .role(role::Text)
                .name(code),
        ];
        if let Some(warning) = &candidate.suggestion.warning {
            entry = entry.push(text(format!("Warning: {warning}")).size(12));
        }
        rows.push(entry.into());
    }
    semantic(column(rows).spacing(6))
        .role(role::List)
        .name("Locators")
        .into()
}
