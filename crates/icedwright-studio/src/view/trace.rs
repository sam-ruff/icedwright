//! The trace viewer's page: the open, loading and error states with the traces found under
//! the output directory, and the step viewer over an opened trace.

use iced::widget::{Space, column, container, row, scrollable, text};
use iced::{Alignment, Element, Length};
use iced_cube::lucide;
use iced_cube::primitives::button::Variant;
use iced_cube::primitives::input::input;
use icedwright_probe::{role, semantic};

use super::steps::Steps;
use super::{Page, parts};
use crate::export::{count, duration};
use crate::keys::hint;
use crate::studio::{Message, Studio};
use crate::style::{self, Tone, metric, size, space};
use crate::viewer::ViewerMessage;

/// A test path's module, ending in a separator, and its name.
pub(crate) fn split_test(path: &str) -> (String, String) {
    match path.rsplit_once("::") {
        Some((module, name)) => (format!("{module}  ·  "), name.to_owned()),
        None => (String::new(), path.to_owned()),
    }
}

/// How long ago, for people: seconds, minutes, hours or days.
#[must_use]
pub(crate) fn age(ago: std::time::Duration) -> String {
    let secs = ago.as_secs();
    match secs {
        0..60 => "just now".to_owned(),
        60..3600 => format!("{} min ago", secs / 60),
        3600..86_400 => format!("{} h ago", secs / 3600),
        _ => format!("{} days ago", secs / 86_400),
    }
}

/// The step the status bar names: its number, the count and when it started.
pub(crate) fn step_status(selected: usize, steps: &[crate::model::StepModel]) -> Option<String> {
    let step = steps.get(selected)?;
    let place = format!("Step {} of {}", selected + 1, steps.len());
    if !super::steps::timed(steps) {
        return Some(place);
    }
    Some(format!(
        "{place}  ·  {} to {}",
        duration(step.step.virtual_start),
        duration(step.step.virtual_end)
    ))
}

impl Studio {
    pub(crate) fn trace_page(&self, width: f32) -> Page<'_> {
        let trace = &self.trace;
        let Some(model) = &trace.model else {
            return self.trace_empty(width);
        };
        let viewer = &trace.viewer;
        let steps = &model.steps;
        let narrow = width < metric::NARROW;
        let body = Steps {
            viewer,
            steps,
            attachments: &model.attachments,
            on: Message::Trace,
            live: None,
            next: None,
            width,
            theme: self.theme(),
        }
        .view();
        let failed = model.failed();
        let mut badges = vec![if failed {
            parts::tone_badge("Failed", Tone::Danger)
        } else {
            parts::tone_badge("Passed", Tone::Success)
        }];
        if model.frames_dropped > 0 {
            badges.push(parts::tone_badge(
                format!(
                    "{} dropped",
                    count(
                        usize::try_from(model.frames_dropped).unwrap_or(usize::MAX),
                        "frame"
                    )
                ),
                Tone::Warning,
            ));
        }
        let (module, name) = split_test(&model.meta.test);
        let subtitle = format!(
            "{module}{} over {} of virtual time",
            count(steps.len(), "step"),
            duration(model.duration()),
        );
        let mut body: Element<'_, Message> = body;
        if let Some(failure) = &model.meta.failure {
            let failing = model.first_failure();
            let show = failing.map(|index| Message::Trace(ViewerMessage::Select(index)));
            body = column![parts::failure(failure, show, narrow), parts::rule(), body]
                .height(Length::Fill)
                .into();
        }
        Page {
            badges,
            actions: trace_actions(),
            status: step_status(viewer.selected, steps),
            ..Page::new(name, body).subtitle(subtitle).flush()
        }
    }

    fn trace_empty(&self, width: f32) -> Page<'_> {
        let trace = &self.trace;
        let narrow = width < metric::NARROW;
        let field = semantic(
            input("path/to/test.iwtrace", &trace.path_field)
                .on_input(Message::TracePathChanged)
                .on_submit(Message::OpenTrace),
        )
        .role(role::TextBox)
        .name("Trace file")
        .value(trace.path_field.as_str());
        let open_path = parts::action(
            "Open",
            None,
            Variant::Outline,
            (!trace.loading).then_some(Message::OpenTrace),
        );
        let path_row: Element<'_, Message> = if narrow {
            column![field, open_path].spacing(space::SM).into()
        } else {
            row![container(field).width(Length::Fill), open_path]
                .spacing(space::SM)
                .align_y(Alignment::Center)
                .into()
        };
        let pick = parts::hinted(
            "Open a trace",
            Some(lucide!(FolderOpen)),
            Variant::Primary,
            hint("Open a trace"),
            (!trace.loading).then_some(Message::PickTrace),
        );
        if let Some(path) = trace.path.as_ref().filter(|_| trace.loading) {
            return Page::new(
                "Trace",
                parts::loading(format!("Opening {}", path.display())),
            )
            .subtitle("Step through a recorded test");
        }
        let column_width = (width - 2.0 * space::LG).clamp(240.0, 560.0);
        let mut page = column![]
            .spacing(space::LG)
            .width(Length::Fixed(column_width));
        if let Some(error) = &trace.error {
            page = page.push(parts::error(error));
        }
        page = page.push(
            column![
                parts::toned_icon(lucide!(Film), 28.0, Tone::Info),
                semantic(
                    text("Open a trace")
                        .size(size::HEADING)
                        .font(iced_cube::theme::semibold())
                )
                .role(role::Heading)
                .name("Open a trace")
                .level(2),
                text(
                    "A failing test leaves an .iwtrace file under target/icedwright/traces. \
                     Open one, or drop it on the window, to step through what the test did."
                )
                .size(size::BODY)
                .style(style::muted),
                row![pick].spacing(space::SM),
                path_row,
            ]
            .spacing(space::SM),
        );
        page = page.push(self.recent_traces(width));
        let body = scrollable(
            container(page)
                .center_x(Length::Fill)
                .padding([space::XL, 0.0]),
        )
        .height(Length::Fill);
        Page::new("Trace", body)
            .subtitle("Step through a recorded test")
            .actions(vec![parts::icon_action(
                "Look for traces again",
                lucide!(RefreshCw),
                None,
                Some(Message::FindTraces),
            )])
    }

    /// The traces found under the output directory, newest first.
    fn recent_traces(&self, width: f32) -> Element<'_, Message> {
        let recent = &self.trace.recent;
        let heading = row![
            parts::eyebrow("Recent traces"),
            Space::new().width(Length::Fill),
            text(count(recent.len(), "trace"))
                .size(size::CAPTION)
                .style(style::muted),
        ]
        .align_y(Alignment::Center);
        if recent.is_empty() {
            return column![
                heading,
                parts::quiet("No traces under target/icedwright/traces yet.")
            ]
            .spacing(space::SM)
            .into();
        }
        let items: Vec<Element<'_, Message>> = recent
            .iter()
            .take(12)
            .map(|found| {
                let path = &found.path;
                let name = path
                    .file_stem()
                    .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
                let place = path
                    .parent()
                    .and_then(|p| p.file_name())
                    .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
                let (glyph, tone, outcome) = match found.failed {
                    Some(true) => (lucide!(CircleX), Tone::Danger, "failed"),
                    Some(false) => (lucide!(CircleCheck), Tone::Success, "passed"),
                    None => (lucide!(Film), Tone::Neutral, "unread"),
                };
                let age = found.age.map(age).unwrap_or_default();
                let room = width.clamp(240.0, 560.0) - 160.0;
                let line = row![
                    parts::toned_icon(glyph, 14.0, tone),
                    container(parts::clipped(&name, room * 0.6, size::BODY, false, None)),
                    container(parts::clipped(
                        &place,
                        room * 0.4,
                        size::CAPTION,
                        true,
                        Some(Tone::Neutral)
                    ))
                    .width(Length::Fill),
                    text(age.clone())
                        .size(size::CAPTION)
                        .style(style::muted)
                        .wrapping(iced::widget::text::Wrapping::None),
                ]
                .spacing(space::SM)
                .align_y(Alignment::Center);
                let path = path.clone();
                let name = format!("{name} {outcome} {age}");
                let face = container(line)
                    .padding([0.0, space::SM])
                    .height(Length::Fixed(metric::ROW))
                    .center_y(Length::Fixed(metric::ROW))
                    .width(Length::Fill)
                    .style(style::row(false, false, Tone::Neutral));
                semantic(
                    iced::widget::button(face)
                        .padding(0)
                        .style(iced::widget::button::text)
                        .on_press(Message::OpenPath(path.clone())),
                )
                .role(role::ListItem)
                .name(name)
                .description(path.display().to_string())
                .into()
            })
            .collect();
        column![
            heading,
            semantic(column(items).width(Length::Fill))
                .role(role::List)
                .name("Recent traces"),
        ]
        .spacing(space::SM)
        .into()
    }
}

/// What the header offers over a trace: copying the locator and exporting the step list.
fn trace_actions<'a>() -> Vec<Element<'a, Message>> {
    vec![
        parts::icon_action(
            "Open a trace",
            lucide!(FolderOpen),
            hint("Open a trace"),
            Some(Message::PickTrace),
        ),
        parts::hinted(
            "Copy locator",
            Some(lucide!(Copy)),
            Variant::Ghost,
            hint("Copy locator"),
            Some(Message::Copy),
        ),
        parts::hinted(
            "Export steps",
            Some(lucide!(FileText)),
            Variant::Ghost,
            hint("Export the step list"),
            Some(Message::ExportSteps),
        ),
    ]
}

/// The header's actions over a run, shared with the headed view once a test ends.
pub(crate) fn run_actions<'a>() -> Vec<Element<'a, Message>> {
    trace_actions().into_iter().skip(1).collect()
}
