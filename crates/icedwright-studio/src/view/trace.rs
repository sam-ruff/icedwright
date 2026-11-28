//! The trace viewer's page: the open, loading and error states, and the step viewer over an
//! opened trace.

use iced::widget::{column, row};
use iced::{Alignment, Element, Length};
use iced_cube::lucide;
use iced_cube::primitives::button::Variant;
use iced_cube::primitives::input::input;
use icedwright_probe::{role, semantic};

use super::steps::Steps;
use super::{Page, parts};
use crate::export::duration;
use crate::keys::hint;
use crate::studio::{Message, Studio};
use crate::style::{Tone, space};
use crate::viewer::ViewerMessage;

/// A test path's module, ending in a separator, and its name.
pub(crate) fn split_test(path: &str) -> (String, String) {
    match path.rsplit_once("::") {
        Some((module, name)) => (format!("{module}  ·  "), name.to_owned()),
        None => (String::new(), path.to_owned()),
    }
}

impl Studio {
    pub(crate) fn trace_page(&self, width: f32) -> Page<'_> {
        let trace = &self.trace;
        let Some(model) = &trace.model else {
            return self.trace_empty(width);
        };
        let viewer = &trace.viewer;
        let steps = &model.steps;
        let body = Steps {
            viewer,
            steps,
            attachments: &model.attachments,
            on: Message::Trace,
            live: None,
            width,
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
                format!("{} frames dropped", model.frames_dropped),
                Tone::Warning,
            ));
        }
        let (module, name) = split_test(&model.meta.test);
        let subtitle = format!(
            "{module}{} steps over {} of virtual time, icedwright {}",
            steps.len(),
            duration(model.duration()),
            model.written_by
        );
        let mut body: Element<'_, Message> = body;
        if let Some(failure) = &model.meta.failure {
            let failing = model.first_failure();
            let show = failing.map(|index| Message::Trace(ViewerMessage::Select(index)));
            body = column![parts::failure(failure, show), body]
                .spacing(space::SM)
                .height(Length::Fill)
                .into();
        }
        let status = steps.get(viewer.selected).map(|step| {
            format!(
                "Step {} of {}  {}",
                viewer.selected + 1,
                steps.len(),
                duration(step.step.virtual_start)
            )
        });
        Page {
            badges,
            actions: vec![
                parts::hinted(
                    "Copy locator",
                    Some(lucide!(Copy)),
                    Variant::Outline,
                    hint("Copy locator"),
                    Some(Message::Copy),
                ),
                parts::hinted(
                    "Export steps",
                    Some(lucide!(FileText)),
                    Variant::Outline,
                    hint("Export the step list"),
                    Some(Message::ExportSteps),
                ),
            ],
            status,
            ..Page::new(name, body).subtitle(subtitle)
        }
    }

    fn trace_empty(&self, width: f32) -> Page<'_> {
        let trace = &self.trace;
        let field = semantic(
            input(
                "target/icedwright/traces/my_crate/my_test.iwtrace",
                &trace.path_field,
            )
            .on_input(Message::TracePathChanged)
            .on_submit(Message::OpenTrace),
        )
        .role(role::TextBox)
        .name("Trace file")
        .value(trace.path_field.as_str());
        let open = row![
            iced::widget::container(field).width(Length::Fill),
            parts::action(
                "Open",
                Some(lucide!(FolderOpen)),
                Variant::Primary,
                (!trace.loading).then_some(Message::OpenTrace)
            ),
        ]
        .spacing(space::SM)
        .align_y(Alignment::Center)
        .width(Length::Fixed(width.clamp(240.0, 520.0)));
        let body: Element<'_, Message> = match (&trace.error, trace.loading, &trace.path) {
            (_, true, Some(path)) => parts::loading(format!("Opening {}", path.display())),
            (Some(error), _, _) => column![
                parts::error(error),
                parts::empty(
                    lucide!(Bug),
                    "That trace could not be opened",
                    "Check the path, or open a trace written by this version of icedwright.",
                    Some(open.into()),
                ),
            ]
            .spacing(space::MD)
            .into(),
            _ => parts::empty(
                lucide!(Film),
                "Open a trace",
                "A failing test leaves an .iwtrace file under target/icedwright/traces. Open one to step through what the test did, frame by frame.",
                Some(open.into()),
            ),
        };
        Page::new("Trace", body).subtitle("Step through a recorded test")
    }
}
