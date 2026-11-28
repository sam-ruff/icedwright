//! The step viewer the trace viewer and the headed view share, laid out like a browser's
//! trace viewer: a dense filmstrip across the top, the actions list down the left, the
//! snapshot filling the rest at its own shape, and a resizable dock of detail tabs beneath
//! it. Regions sit on one surface, told apart by hairlines. Narrower than
//! [`metric::STEPS_NARROW`] it shows one pane at a time behind a switcher.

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
use crate::export::{count, duration};
use crate::frame::FrameImage;
use crate::headed::PausedAt;
use crate::keys::hint;
use crate::model::{
    Attachment, Category, FailureSummary, StepModel, origin_label, task_change_label,
};
use crate::studio::Message;
use crate::style::{self, MONO, Tone, metric, size, space};
use crate::viewer::{DetailTab, NarrowPane, SnapshotTab, Viewer, ViewerMessage};
use crate::widgets::compare::{Mark, Outline, compare, mark_colour};
use crate::widgets::timeline::{Tick, ruler, thumb_width, thumbnails};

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
    /// The step a paused headed test waits before, listed after the steps that ran.
    pub next: Option<&'a PausedAt>,
    /// The width it is laid out in.
    pub width: f32,
    /// The window's theme, for code highlighting.
    pub theme: iced::Theme,
}

/// The widths of the actions list's fixed parts: padding, number, icon, duration, outcome
/// and the gaps between them.
const ROW_CHROME: f32 = 2.0 * space::MD + 20.0 + 16.0 + 56.0 + 14.0 + 4.0 * space::SM;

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

    /// Whether the dock and the list describe the paused test's next step.
    fn showing_next(&self) -> bool {
        self.next.is_some() && self.live.is_some()
    }

    fn wide(&self) -> Element<'a, Message> {
        let on = self.on;
        let right: Element<'a, Message> = if self.viewer.details_open {
            split_pane(&self.viewer.details, self.snapshot(), self.details())
                .axis(Axis::Vertical)
                .grip(false)
                .on_event(move |event| on(ViewerMessage::Details(event)))
                .into()
        } else {
            column![self.snapshot(), self.closed_dock()].into()
        };
        let main = split_pane(&self.viewer.panes, self.actions(), right)
            .grip(false)
            .on_event(move |event| on(ViewerMessage::Panes(event)));
        column![self.filmstrip(), parts::rule(), main]
            .height(Length::Fill)
            .into()
    }

    fn one_pane(&self) -> Element<'a, Message> {
        let on = self.on;
        let switcher = parts::strip(parts::tabs(
            "Panes",
            &NarrowPane::ALL,
            self.viewer.narrow,
            NarrowPane::label,
            move |pane| on(ViewerMessage::Narrow(pane)),
        ));
        let pane = match self.viewer.narrow {
            NarrowPane::Actions => self.actions(),
            NarrowPane::Snapshot => self.snapshot(),
            NarrowPane::Details => self.details(),
        };
        column![self.filmstrip(), parts::rule(), switcher, pane]
            .height(Length::Fill)
            .into()
    }

    fn filmstrip(&self) -> Element<'a, Message> {
        let on = self.on;
        let next = self.next.is_some();
        let mut ticks: Vec<Tick> = self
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
        let mut frames: Vec<_> = self.steps.iter().map(|s| s.frame_after.as_ref()).collect();
        if next {
            ticks.push(Tick::Next);
            frames.push(None);
        }
        let inset = thumb_width(&frames) / 2.0;
        let places = crate::viewer::positions(self.steps, next);
        let marks = crate::viewer::ruler_marks(self.steps, next);
        // The slider's value is where the selected step sits along the ruler, 0 to 1.
        let at = places
            .get(self.viewer.selected)
            .copied()
            .unwrap_or_default();
        let selected = (!self.steps.is_empty() && !self.showing_next())
            .then_some(self.viewer.selected)
            .or(self.showing_next().then_some(self.steps.len()));
        let select = move |i: usize| on(ViewerMessage::Select(i));
        let strip = thumbnails(frames, ticks.clone(), places.clone(), selected, select)
            .inset(inset)
            .hovered(self.viewer.preview)
            .on_hover(move |i| on(ViewerMessage::Preview(i)));
        let track = semantic(
            ruler(ticks, places, marks, selected, select)
                .hovered(self.viewer.preview)
                .on_hover(move |i| on(ViewerMessage::Preview(i))),
        )
        .role(role::Slider)
        .name("Timeline")
        .range(f64::from(at), 0.0..=1.0);
        column![strip, container(track).padding([0.0, inset])].into()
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
        let width = self.actions_width();
        let mut items: Vec<Element<'a, Message>> = visible
            .iter()
            .filter_map(|index| self.steps.get(*index).map(|step| (*index, step)))
            .map(|(index, step)| self.action_row(index, step, width))
            .collect();
        if let Some(next) = self.next {
            items.push(self.next_row(next, width));
        }
        let none: Element<'a, Message> = if self.steps.is_empty() {
            container(parts::quiet("No steps yet"))
                .padding([space::SM, space::MD])
                .into()
        } else {
            container(parts::quiet(format!(
                "No step matches \"{}\"",
                self.viewer.filter.trim()
            )))
            .padding([space::SM, space::MD])
            .into()
        };
        let pending = usize::from(self.next.is_some());
        let total = format!(
            "{} of {}",
            visible.len() + pending,
            self.steps.len() + pending
        );
        let head = parts::strip(
            row![
                parts::title("Actions"),
                Space::new().width(Length::Fill),
                text(total)
                    .size(size::CAPTION)
                    .font(MONO)
                    .style(style::muted),
            ]
            .padding([0.0, space::XS])
            .align_y(Alignment::Center),
        );
        let list = if items.is_empty() {
            none
        } else {
            scrollable(
                semantic(
                    column(items)
                        .width(Length::Fill)
                        .padding(iced::Padding::default().bottom(space::LG)),
                )
                .role(role::List)
                .name("Steps"),
            )
            .height(Length::Fill)
            .into()
        };
        semantic(parts::panel(column![
            head,
            container(filter).padding(space::SM),
            list
        ]))
        .role(role::Region)
        .name("Actions")
        .into()
    }

    /// The room a property's value has in the details dock, after its label and padding.
    fn property_room(&self) -> f32 {
        self.snapshot_width() - 2.0 * space::MD - 96.0 - 2.0 * space::SM - space::MD
    }

    /// The snapshot's and the details dock's width.
    fn snapshot_width(&self) -> f32 {
        if self.narrow() {
            self.width
        } else {
            self.width * (1.0 - self.viewer.panes.ratio())
        }
    }

    /// The actions list's width.
    fn actions_width(&self) -> f32 {
        if self.narrow() {
            self.width
        } else {
            self.width * self.viewer.panes.ratio()
        }
    }

    fn action_row(&self, index: usize, step: &'a StepModel, width: f32) -> Element<'a, Message> {
        let on = self.on;
        let selected = index == self.viewer.selected && !self.showing_next();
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
        // The verb and assertion stay whole; the selector gives way first.
        let timed = timed(self.steps);
        let chrome = if timed { ROW_CHROME } else { ROW_CHROME - 56.0 };
        let room = (width - chrome).max(40.0);
        let verb_chars = parts::chars_in(room, size::BODY, false);
        let verb_width = verb.chars().count().min(verb_chars) as f32 * size::BODY * 0.55;
        let rest_chars = parts::chars_in(room - verb_width - space::SM, size::CODE, true);
        let rest = if rest_chars < 4 {
            String::new()
        } else {
            parts::ellipsize(&rest, rest_chars)
        };
        let mut line = row![
            text(format!("{}", index + 1))
                .size(size::CAPTION)
                .font(MONO)
                .style(style::muted)
                .width(Length::Fixed(20.0)),
            parts::toned_icon(glyph, 14.0, tone),
            text(parts::ellipsize(&verb, verb_chars.max(4)))
                .size(size::BODY)
                .font(iced_cube::theme::semibold())
                .wrapping(Wrapping::None),
            container(
                text(rest)
                    .size(size::CODE)
                    .font(MONO)
                    .style(style::toned(Tone::Info))
                    .wrapping(Wrapping::None),
            )
            .width(Length::Fill)
            .clip(true),
        ]
        .spacing(space::SM)
        .align_y(Alignment::Center);
        if timed {
            line = line.push(
                text(duration(step.duration()))
                    .size(size::CAPTION)
                    .font(MONO)
                    .style(style::muted)
                    .width(Length::Fixed(56.0))
                    .align_x(Alignment::End),
            );
        }
        line = line.push(if failed {
            parts::toned_icon(lucide!(CircleX), 14.0, Tone::Danger)
        } else {
            Space::new().width(14.0).into()
        });
        let face = container(line)
            .padding([0.0, space::MD])
            .height(Length::Fixed(metric::ROW))
            .center_y(Length::Fixed(metric::ROW))
            .width(Length::Fill)
            .style(style::row(selected, false, tone));
        let pressable = iced::widget::button(face)
            .padding(0)
            .style(|_: &iced::Theme, _| iced::widget::button::Style::default())
            .on_press(on(ViewerMessage::Select(index)));
        // Hovering a row previews its step in the snapshot, whose caption gives the whole
        // call, as Playwright's action list does.
        let hover = mouse_area(pressable)
            .on_enter(on(ViewerMessage::Preview(Some(index))))
            .on_exit(on(ViewerMessage::Preview(None)));
        let mut item = semantic(hover)
            .role(role::ListItem)
            .name(format!("{} {}", index + 1, step.label))
            .selected(selected);
        if failed {
            item = item.description("failed");
        }
        item.into()
    }

    /// The step a paused test waits before, after the steps that ran.
    fn next_row(&self, next: &'a PausedAt, width: f32) -> Element<'a, Message> {
        let label = next.label.clone().unwrap_or_else(|| "next step".to_owned());
        let chars = parts::chars_in((width - ROW_CHROME + 56.0).max(40.0), size::BODY, false);
        let line = row![
            text(format!("{}", self.steps.len() + 1))
                .size(size::CAPTION)
                .font(MONO)
                .style(style::muted)
                .width(Length::Fixed(20.0)),
            parts::toned_icon(lucide!(Pause), 14.0, Tone::Warning),
            container(
                text(parts::ellipsize(&label, chars))
                    .size(size::BODY)
                    .font(iced_cube::theme::semibold())
                    .wrapping(Wrapping::None),
            )
            .width(Length::Fill)
            .clip(true),
            text("next")
                .size(size::CAPTION)
                .style(style::toned(Tone::Warning)),
        ]
        .spacing(space::SM)
        .align_y(Alignment::Center);
        let face = container(line)
            .padding([0.0, space::MD])
            .height(Length::Fixed(metric::ROW))
            .center_y(Length::Fixed(metric::ROW))
            .width(Length::Fill)
            .style(style::row(self.showing_next(), false, Tone::Warning));
        let on = self.on;
        let pressable = iced::widget::button(face)
            .padding(0)
            .style(|_: &iced::Theme, _| iced::widget::button::Style::default())
            .on_press(on(ViewerMessage::Select(self.steps.len())));
        semantic(pressable)
            .role(role::ListItem)
            .name(format!("Next: {label}"))
            .selected(self.showing_next())
            .description("paused before this step")
            .into()
    }

    fn snapshot(&self) -> Element<'a, Message> {
        let on = self.on;
        let tabs = parts::tabs(
            "Snapshot",
            &SnapshotTab::ALL,
            self.viewer.snapshot,
            SnapshotTab::label,
            move |tab| on(ViewerMessage::Snapshot(tab)),
        );
        let picking = self.viewer.picking;
        let fitted = self.viewer.zoom.is_none();
        let has_frame = !self.steps.is_empty() || self.live.is_some();
        let tools = row![
            parts::icon_toggle(
                "Pick locator",
                lucide!(Crosshair),
                hint("Pick a locator"),
                Some(on(ViewerMessage::TogglePicking)),
                picking,
            ),
            parts::icon_toggle(
                "Fit to pane",
                lucide!(Maximize),
                hint("Fit the snapshot"),
                Some(on(ViewerMessage::Zoom(None))),
                fitted,
            ),
            parts::icon_toggle(
                "Actual size",
                lucide!(ZoomIn),
                hint("Show the snapshot at actual size"),
                Some(on(ViewerMessage::Zoom(Some(1.0)))),
                self.viewer.zoom == Some(1.0),
            ),
            parts::icon_action(
                "Save PNG",
                lucide!(Download),
                hint("Save snapshot as PNG"),
                has_frame.then_some(Message::SaveFrame),
            ),
        ]
        .spacing(space::XXS)
        .align_y(Alignment::Center);
        let meaning_room = self.snapshot_width() - 300.0 - 4.0 * 36.0;
        let meaning: Element<'a, Message> = if self.live.is_some() || meaning_room < 120.0 {
            Space::new().width(Length::Fill).into()
        } else {
            container(parts::clipped(
                self.viewer.snapshot.meaning(),
                meaning_room,
                size::CAPTION,
                false,
                Some(Tone::Neutral),
            ))
            .width(Length::Fill)
            .into()
        };
        let toolbar = parts::strip(
            row![tabs, meaning, tools]
                .spacing(space::SM)
                .align_y(Alignment::Center),
        );
        let zoom = self.viewer.zoom;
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
                    .zoom(zoom)
                    .on_zoom(move |z| on(ViewerMessage::Zoom(z)))
                    .on_hover(move |p| on(ViewerMessage::FrameHovered(p)))
                    .on_press(move |p| on(ViewerMessage::FramePressed(p)));
                (view.into(), live.caption.clone())
            }
            _ => {
                let shown = self.viewer.shown(self.steps);
                let view = compare(shown.before, shown.after, self.viewer.divider)
                    .outlines(self.viewer.outlines(self.steps))
                    .point(shown.point)
                    .cursor(shown.cursor)
                    .badge(shown.badge)
                    .zoom(zoom)
                    .on_zoom(move |z| on(ViewerMessage::Zoom(z)))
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
                .style(style::canvas),
        )
        .role(role::Image)
        .name("Snapshot")
        .description(caption.clone());
        let shown_label = match &self.live {
            Some(_) => None,
            None => self
                .steps
                .get(self.viewer.shown_index())
                .map(|s| s.label.clone()),
        };
        let line = match shown_label {
            Some(label) => format!("{caption}  ·  {label}"),
            None => caption,
        };
        let marks = self.marks();
        let pane_width = self.snapshot_width() - 2.0 * space::MD - 90.0 * marks.len() as f32;
        let footer = container(
            row![
                container(parts::clipped(
                    &line,
                    pane_width,
                    size::CAPTION,
                    false,
                    Some(Tone::Neutral)
                ))
                .width(Length::Fill),
                legend(marks),
            ]
            .spacing(space::SM)
            .align_y(Alignment::Center),
        )
        .padding([space::XS, space::MD])
        .width(Length::Fill);
        let mut pane = column![toolbar];
        if picking {
            pane = pane.push(self.picker_bar());
        }
        pane = pane.push(stage).push(parts::rule()).push(footer);
        parts::panel(pane)
    }

    /// The marks the shown snapshot draws, for its legend.
    fn marks(&self) -> Vec<Mark> {
        let mut marks: Vec<Mark> = match &self.live {
            Some(live) => {
                let mut marks: Vec<Mark> = live.target.map(|_| Mark::Target).into_iter().collect();
                marks.extend(self.picker_outlines(live.tree).iter().map(|o| o.mark));
                marks
            }
            None => self
                .viewer
                .outlines(self.steps)
                .iter()
                .map(|o| o.mark)
                .collect(),
        };
        marks.sort_by_key(|m| *m as u8);
        marks.dedup();
        marks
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
            Some(code) => semantic(
                text(code.clone())
                    .size(size::CODE)
                    .font(MONO)
                    .wrapping(Wrapping::None),
            )
            .role(role::Text)
            .name(code)
            .into(),
            None => text("Hover the snapshot to see a locator, click to pick it. Esc stops.")
                .size(size::BODY)
                .style(style::muted)
                .into(),
        };
        container(
            row![
                parts::toned_icon(lucide!(Crosshair), 14.0, Tone::Info),
                container(line).width(Length::Fill).clip(true),
            ]
            .spacing(space::SM)
            .align_y(Alignment::Center),
        )
        .padding([space::XS + 2.0, space::MD])
        .width(Length::Fill)
        .style(style::banner(Tone::Info))
        .into()
    }

    /// The tab strip over the details, with the button that folds the dock away.
    fn details_strip(&self) -> Element<'a, Message> {
        let on = self.on;
        let (shown, more) = tabs_that_fit(self.snapshot_width(), self.viewer.tab);
        let strip = parts::tabs(
            "Details",
            &shown,
            self.viewer.tab,
            DetailTab::label,
            move |tab| on(ViewerMessage::Tab(tab)),
        );
        let mut bar = row![container(strip).width(Length::Fill).clip(true)]
            .spacing(space::SM)
            .align_y(Alignment::Center);
        if !more.is_empty() {
            let open = self.viewer.more_tabs;
            let menu = column(more.iter().map(|tab| {
                let tab = *tab;
                semantic(
                    iced::widget::button(text(tab.label()).size(size::BODY))
                        .width(Length::Fill)
                        .padding([space::XS, space::SM])
                        .style(iced::widget::button::text)
                        .on_press(on(ViewerMessage::Tab(tab))),
                )
                .role(role::MenuItem)
                .name(tab.label())
                .into()
            }))
            .spacing(space::XXS);
            let trigger = parts::icon_toggle(
                "More tabs",
                lucide!(ChevronDown),
                None,
                Some(on(ViewerMessage::MoreTabs(!open))),
                open,
            );
            bar = bar.push(
                iced_cube::overlay::popover(trigger, menu)
                    .open(open)
                    .on_dismiss(on(ViewerMessage::MoreTabs(false)))
                    .width(Length::Fixed(160.0))
                    .padding(space::XS),
            );
        }
        parts::strip(bar.push(parts::icon_action(
            "Hide details",
            lucide!(PanelBottomClose),
            hint("Show or hide the details"),
            Some(on(ViewerMessage::ToggleDetails)),
        )))
    }

    /// The folded dock: one strip that opens it again.
    fn closed_dock(&self) -> Element<'a, Message> {
        let on = self.on;
        column![
            parts::rule(),
            parts::strip(
                row![
                    text("Details").size(size::BODY).style(style::muted),
                    Space::new().width(Length::Fill),
                    parts::icon_action(
                        "Show details",
                        lucide!(PanelBottomOpen),
                        hint("Show or hide the details"),
                        Some(on(ViewerMessage::ToggleDetails)),
                    ),
                ]
                .padding([0.0, space::XS])
                .align_y(Alignment::Center),
            )
        ]
        .into()
    }

    fn details(&self) -> Element<'a, Message> {
        let step = self.steps.get(self.viewer.selected);
        let content: Element<'a, Message> = match (self.viewer.tab, step, self.next) {
            (DetailTab::Locator, _, _) => self.locator_tab(),
            (DetailTab::Attachments, _, _) => self.attachments_tab(),
            (DetailTab::Call, _, Some(next)) if self.showing_next() => next_call(next),
            (_, None, _) => parts::empty(
                lucide!(ListChecks),
                "No step selected",
                "Steps appear here as the test runs.",
                None,
            ),
            (DetailTab::Call, Some(step), _) => call_tab(step, self.property_room()),
            (DetailTab::Log, Some(step), _) => log_tab(step),
            (DetailTab::Tasks, Some(step), _) => tasks_tab(step),
            (DetailTab::Messages, Some(step), _) => messages_tab(step),
            (DetailTab::State, Some(step), _) => state_tab(step),
            (DetailTab::Tree, Some(step), _) => self.tree_tab(step),
            (DetailTab::Source, Some(step), _) => source_tab(step, &self.theme),
        };
        let panel = semantic(
            container(content)
                .padding([space::SM, space::MD])
                .width(Length::Fill)
                .height(Length::Fill),
        )
        .role(role::TabPanel)
        .name(self.viewer.tab.label());
        parts::panel(column![self.details_strip(), panel])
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
                        let n = query.matches.len();
                        let tone = match n {
                            0 => Tone::Danger,
                            1 => Tone::Success,
                            _ => Tone::Warning,
                        };
                        parts::tone_badge(count(n, "match"), tone)
                    }
                }
            }
        };
        let picked: Element<'a, Message> = match &self.viewer.picked {
            None => row![
                parts::hinted(
                    "Pick locator",
                    Some(lucide!(Crosshair)),
                    Variant::Primary,
                    hint("Pick a locator"),
                    Some(on(ViewerMessage::TogglePicking)),
                ),
                parts::quiet("then click the snapshot for the best locator there."),
            ]
            .spacing(space::SM)
            .align_y(Alignment::Center)
            .wrap()
            .into(),
            Some(picked) => super::others::locators(picked),
        };
        scrollable(
            // A picked node comes first, so its locators show without scrolling; until then
            // the field for typing one does.
            if self.viewer.picked.is_some() {
                column![
                    parts::eyebrow("Picked node"),
                    picked,
                    parts::rule(),
                    parts::eyebrow("Try a locator"),
                    field,
                    matches,
                ]
            } else {
                column![
                    parts::eyebrow("Try a locator"),
                    field,
                    matches,
                    parts::rule(),
                    parts::eyebrow("Picked node"),
                    picked,
                ]
            }
            .spacing(space::SM)
            .padding(parts::SCROLL_END),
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
                            container(compare(None, Some(image), 0.0).top())
                                .height(Length::Fixed(200.0))
                                .width(Length::Fill)
                                .style(style::canvas)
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
                        14.0
                    ),
                    text(attachment.name.as_str()).size(size::CODE).font(MONO),
                    text(attachment.size_label())
                        .size(size::CAPTION)
                        .style(style::muted),
                    Space::new().width(Length::Fill),
                    parts::action(
                        "Save",
                        Some(lucide!(Download)),
                        Variant::Ghost,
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
                .padding([2.0, space::XS])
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

/// Whether virtual time moved during the steps, so their durations say something; when every
/// step took no virtual time the duration column is left out rather than reading `0 ms`.
#[must_use]
pub(crate) fn timed(steps: &[StepModel]) -> bool {
    steps.iter().any(|s| s.duration().as_millis() > 0)
}

/// How many of the detail tabs fit in a strip `width` wide beside its two buttons; the rest
/// go in the overflow menu. The selected tab always shows, in the last place if need be.
#[must_use]
pub(crate) fn tabs_that_fit(width: f32, selected: DetailTab) -> (Vec<DetailTab>, Vec<DetailTab>) {
    let tab_width = |tab: DetailTab| tab.label().chars().count() as f32 * size::BODY * 0.6 + 20.0;
    let mut room = width - 2.0 * 36.0 - 2.0 * space::SM;
    let mut shown = Vec::new();
    let mut more = Vec::new();
    for tab in DetailTab::ALL {
        let needed = tab_width(tab);
        if more.is_empty() && needed <= room {
            room -= needed;
            shown.push(tab);
        } else {
            more.push(tab);
        }
    }
    if more.contains(&selected) {
        more.retain(|t| *t != selected);
        if let Some(last) = shown.pop() {
            more.insert(0, last);
        }
        shown.push(selected);
    }
    (shown, more)
}

/// What the outline colours mean, for the marks the snapshot draws.
fn legend<'a>(marks: Vec<Mark>) -> Element<'a, Message> {
    let swatch = |mark: Mark| {
        let label = match mark {
            Mark::Target => "Target",
            Mark::Hovered => "Hovered",
            Mark::Picked => "Picked",
            Mark::Match => "Matches",
            Mark::Closest => "Closest",
        };
        row![
            container(Space::new().width(8.0).height(8.0)).style(move |theme: &iced::Theme| {
                container::Style {
                    background: Some(iced::Background::Color(mark_colour(
                        &iced_cube::theme::Tokens::of(theme),
                        mark,
                    ))),
                    border: iced::Border::default().rounded(2.0),
                    ..container::Style::default()
                }
            }),
            text(label).size(size::CAPTION).style(style::muted),
        ]
        .spacing(space::XS)
        .align_y(Alignment::Center)
        .into()
    };
    row(marks.into_iter().map(swatch)).spacing(space::MD).into()
}

/// The full failure report, first in the Call tab: monospace, so its tree lines up.
fn failure_block(failure: &str) -> Element<'_, Message> {
    semantic(
        container(
            column![
                row![
                    parts::toned_icon(lucide!(CircleX), 14.0, Tone::Danger),
                    text(FailureSummary::parse(failure).headline)
                        .size(size::BODY)
                        .font(iced_cube::theme::semibold())
                        .style(style::toned(Tone::Danger)),
                ]
                .spacing(space::SM)
                .align_y(Alignment::Center),
                text(failure.lines().skip(1).collect::<Vec<_>>().join("\n"))
                    .size(size::CODE)
                    .font(MONO)
                    .wrapping(Wrapping::WordOrGlyph),
            ]
            .spacing(space::XS),
        )
        .padding(space::SM)
        .width(Length::Fill)
        .style(style::banner(Tone::Danger)),
    )
    .role(role::Alert)
    .name(FailureSummary::parse(failure).headline)
    .description(failure.to_owned())
    .into()
}

fn call_tab(step: &StepModel, room: f32) -> Element<'_, Message> {
    let location = step.location();
    let mut page = column![].spacing(space::MD);
    if let Some(failure) = step.failure() {
        page = page.push(failure_block(failure));
    }
    let mut lines = column![
        parts::property_in("Call", step.label.clone(), true, room),
        parts::property(
            "Result",
            if step.failed() { "Failed" } else { "Passed" },
            false
        ),
        parts::property("Started at", duration(step.step.virtual_start), true),
        parts::property("Took", duration(step.duration()), true),
        parts::property_in(
            "Source",
            format!("{}:{}", location.file, location.line),
            true,
            room
        ),
    ];
    if let Some(locator) = step.locator() {
        lines = lines.push(parts::property_with(
            "Locator",
            locator.to_owned(),
            parts::clipped(locator, room - 32.0, size::CODE, true, None),
            Some(parts::inline_icon(
                "Copy locator",
                lucide!(Copy),
                Message::CopyText(crate::viewer::sel_code(locator)),
            )),
        ));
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
            "{}, {}, {}",
            count(step.step.messages.len(), "message"),
            count(step.step.tasks.len(), "task change"),
            count(step.step.log.len() + step.step.attempts.len(), "log line")
        ),
        false,
    ));
    page = page.push(lines);
    scrollable(page.padding(parts::SCROLL_END))
        .height(Length::Fill)
        .into()
}

/// The Call tab while a headed test waits: the step it will run next.
fn next_call(next: &PausedAt) -> Element<'_, Message> {
    let mut lines = column![parts::property(
        "Next",
        next.label.clone().unwrap_or_else(|| "next step".to_owned()),
        true
    )]
    .spacing(0);
    lines = lines.push(parts::property("State", "Paused before it runs", false));
    if let Some(at) = &next.next {
        lines = lines.push(parts::property("Source", at.clone(), true));
    }
    if let Some(locator) = &next.locator {
        lines = lines.push(parts::property_with(
            "Locator",
            locator.clone(),
            container(
                text(locator.clone())
                    .size(size::CODE)
                    .font(MONO)
                    .wrapping(Wrapping::None),
            )
            .clip(true)
            .into(),
            Some(parts::inline_icon(
                "Copy locator",
                lucide!(Copy),
                Message::CopyText(crate::viewer::sel_code(locator)),
            )),
        ));
    }
    lines = lines.push(parts::property(
        "Resolves to",
        if next.target.is_some() {
            "the node outlined on the live frame"
        } else {
            "nothing on screen yet"
        },
        false,
    ));
    if next.depth > 0 {
        lines = lines.push(parts::property(
            "Depth",
            format!("inside a step, {} deep", next.depth),
            false,
        ));
    }
    scrollable(lines.padding(parts::SCROLL_END))
        .height(Length::Fill)
        .into()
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
                    text(line).size(size::CODE).font(MONO),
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

fn source_tab<'a>(step: &'a StepModel, theme: &iced::Theme) -> Element<'a, Message> {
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
    let lines: Vec<(u32, String)> = source
        .around(6, 6)
        .into_iter()
        .map(|(number, line)| (number, line.to_owned()))
        .collect();
    column![
        text(place)
            .size(size::CAPTION)
            .font(MONO)
            .style(style::muted),
        parts::code_view("Source", lines, Some(source.line), theme),
    ]
    .spacing(space::XS)
    .into()
}
