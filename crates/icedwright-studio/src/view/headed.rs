//! The headed view: the tests that connected, the controls Playwright's inspector has (resume
//! or pause, step over, step into, run to end), the live frame with the next step's target,
//! and the same step viewer as a trace, so every step stays reviewable once it has passed.

use iced::widget::{Space, column, container, row, scrollable, text};
use iced::{Alignment, Element, Length};
use iced_cube::lucide;
use iced_cube::primitives::button::Variant;
use icedwright_probe::{role, semantic};

use super::steps::{Live, Steps};
use super::{Page, parts};
use crate::export::duration;
use crate::headed::ConnectionId;
use crate::keys::{Control, hint};
use crate::studio::{HeadedStatus, HeadedTest, Message, Studio};
use crate::style::{self, MONO, Tone, metric, size, space};

impl Studio {
    pub(crate) fn headed_page(&self, width: f32) -> Page<'_> {
        let headed = &self.headed;
        let Some(test) = headed.shown() else {
            return self.headed_empty();
        };
        let status = test.status();
        let mut badges = vec![parts::tone_badge(status.label(), status.tone())];
        if let Some(hold) = test.hold() {
            badges.push(parts::tone_badge(
                format!("Slow motion {} ms", hold.as_millis()),
                Tone::Neutral,
            ));
        }
        let narrow = width < metric::NARROW;
        let several = headed.tests.len() > 1;
        let list_width = 216.0;
        let viewer_width = if narrow || !several {
            width
        } else {
            width - list_width - space::MD
        };
        let toolbar = semantic(
            row(self.controls(test))
                .spacing(space::SM)
                .align_y(Alignment::Center)
                .wrap(),
        )
        .role(role::Toolbar)
        .name("Test controls");
        let main = column![toolbar, banner(test), self.headed_viewer(viewer_width)]
            .spacing(space::SM)
            .height(Length::Fill);
        let body: Element<'_, Message> = match (several, narrow) {
            (false, _) => main.into(),
            (true, true) => {
                let tests = container(self.tests_list()).height(Length::Fixed(140.0));
                column![tests, main].spacing(space::SM).into()
            }
            (true, false) => row![
                container(self.tests_list()).width(Length::Fixed(list_width)),
                main
            ]
            .spacing(space::MD)
            .into(),
        };
        let selected = headed.viewer.selected;
        let status_line = (!test.steps.is_empty()).then(|| {
            format!(
                "Step {} of {}{}",
                selected + 1,
                test.steps.len(),
                if headed.follow {
                    ", following"
                } else {
                    ", reviewing"
                }
            )
        });
        let (module, name) = super::trace::split_test(&test.test);
        let tests = headed.tests.len();
        let subtitle = match tests {
            1 => format!("{module}headed test"),
            n => format!("{module}headed test, one of {n} connected"),
        };
        Page {
            badges,
            status: status_line,
            ..Page::new(name, body).subtitle(subtitle)
        }
    }

    fn headed_viewer(&self, width: f32) -> Element<'_, Message> {
        let headed = &self.headed;
        let Some(test) = headed.shown() else {
            return Space::new().into();
        };
        let live = headed.follow.then(|| Live {
            frame: test.live_frame(),
            tree: test.live_tree(),
            target: test.paused.as_ref().and_then(|p| p.target),
            caption: match &test.paused {
                Some(paused) => format!("Live: {}", paused.describe()),
                None => format!("Live: after step {}", test.steps.len()),
            },
        });
        Steps {
            viewer: &headed.viewer,
            steps: &test.steps,
            attachments: &[],
            on: Message::HeadedViewer,
            live,
            width,
        }
        .view()
    }

    fn controls<'a>(&self, test: &'a HeadedTest) -> Vec<Element<'a, Message>> {
        let ended = test.finished.is_some();
        let paused = test.paused.is_some();
        let control = |control| (!ended).then_some(Message::Control(control));
        let (resume_label, resume_icon) = if paused {
            ("Resume", lucide!(Play))
        } else {
            ("Pause", lucide!(Pause))
        };
        let mut actions = vec![
            parts::hinted(
                resume_label,
                Some(resume_icon),
                Variant::Primary,
                hint("Resume or pause"),
                control(Control::ResumeOrPause),
            ),
            parts::hinted(
                "Step over",
                Some(lucide!(StepForward)),
                Variant::Outline,
                hint("Step over"),
                control(Control::StepOver),
            ),
            parts::hinted(
                "Step into",
                Some(lucide!(ArrowDownToLine)),
                Variant::Outline,
                hint("Step into"),
                control(Control::StepInto),
            ),
            parts::hinted(
                "Run to end",
                Some(lucide!(SkipForward)),
                Variant::Outline,
                hint("Run to end"),
                control(Control::RunToEnd),
            ),
        ];
        if !self.headed.follow {
            actions.push(parts::action(
                "Back to live",
                Some(lucide!(Radio)),
                Variant::Secondary,
                Some(Message::Follow),
            ));
        }
        actions
    }

    fn tests_list(&self) -> Element<'_, Message> {
        let headed = &self.headed;
        let items: Vec<Element<'_, Message>> = headed
            .tests
            .iter()
            .map(|(connection, test)| {
                test_row(*connection, test, headed.active == Some(*connection))
            })
            .collect();
        let mut body = column![].spacing(space::SM);
        if let Some(error) = &headed.error {
            body = body.push(parts::error(error));
        }
        body = body.push(
            scrollable(
                semantic(column(items).spacing(space::XXS).width(Length::Fill))
                    .role(role::List)
                    .name("Tests"),
            )
            .height(Length::Fill),
        );
        parts::section("Tests", None, body)
    }

    fn headed_empty(&self) -> Page<'_> {
        let mut body = column![].spacing(space::MD).height(Length::Fill);
        if let Some(error) = &self.headed.error {
            body = body.push(parts::error(error));
        }
        let how = column![
            text("Run a test with").size(size::BODY).style(style::muted),
            container(
                text("ICEDWRIGHT_HEADED=step cargo test")
                    .size(size::CODE)
                    .font(MONO)
            )
            .padding([space::XS, space::SM])
            .style(style::well),
            text("to pause before every step, or ICEDWRIGHT_HEADED=1 to watch, and ICEDWRIGHT_SLOW_MO=400ms to slow it down.")
                .size(size::CAPTION)
                .style(style::muted),
        ]
        .spacing(space::XS)
        .align_x(Alignment::Center);
        body = body.push(parts::empty(
            lucide!(MonitorPlay),
            "Waiting for headed tests",
            "Tests that run headed connect here and stream every step as it happens.",
            Some(how.into()),
        ));
        Page::new("Headed", body).subtitle("Watch, pause and step running tests")
    }
}

/// What the shown test is doing, across the top of the viewer.
fn banner(test: &HeadedTest) -> Element<'_, Message> {
    let status = test.status();
    let (glyph, line, detail): (_, String, Option<String>) = match (&test.finished, &test.paused) {
        (Some(None), _) => (
            lucide!(CircleCheck),
            format!("Passed after {} steps", test.steps.len()),
            None,
        ),
        (Some(Some(failure)), _) => (
            lucide!(CircleX),
            format!("Failed after {} steps", test.steps.len()),
            Some(failure.lines().next().unwrap_or_default().to_owned()),
        ),
        (None, Some(paused)) => (lucide!(Pause), paused.describe(), paused.locator.clone()),
        (None, None) => (
            lucide!(Play),
            match test.steps.last() {
                Some(step) => format!(
                    "Running: step {} {} at {}",
                    test.steps.len(),
                    step.label,
                    duration(step.step.virtual_end)
                ),
                None => "Running: waiting for the first step".to_owned(),
            },
            None,
        ),
    };
    let mut words = column![
        semantic(
            text(line.clone())
                .size(size::BODY)
                .font(iced_cube::theme::semibold())
        )
        .role(role::Status)
        .name(line),
    ];
    if let Some(detail) = detail {
        words = words.push(text(detail).size(size::CODE).font(MONO).style(style::muted));
    }
    container(
        row![
            parts::toned_icon(glyph, 18.0, status.tone()),
            container(words).width(Length::Fill).clip(true)
        ]
        .spacing(space::SM)
        .align_y(Alignment::Center),
    )
    .padding([space::SM, space::MD])
    .width(Length::Fill)
    .style(style::banner(status.tone()))
    .into()
}

fn test_row(connection: ConnectionId, test: &HeadedTest, active: bool) -> Element<'_, Message> {
    let status = test.status();
    let glyph = match status {
        HeadedStatus::Running => lucide!(Play),
        HeadedStatus::Paused => lucide!(Pause),
        HeadedStatus::Passed => lucide!(CircleCheck),
        HeadedStatus::Failed => lucide!(CircleX),
    };
    let short = test
        .test
        .rsplit("::")
        .next()
        .unwrap_or(&test.test)
        .to_owned();
    let line = row![
        parts::toned_icon(glyph, 14.0, status.tone()),
        column![
            text(short)
                .size(size::BODY)
                .wrapping(iced::widget::text::Wrapping::None),
            text(format!("{}, {} steps", status.label(), test.steps.len()))
                .size(size::CAPTION)
                .style(style::muted),
        ]
        .width(Length::Fill),
    ]
    .spacing(space::SM)
    .align_y(Alignment::Center);
    let face = container(line)
        .padding([space::XS + 2.0, space::SM])
        .width(Length::Fill)
        .clip(true)
        .style(style::row(active, false, Tone::Neutral));
    semantic(
        iced::widget::button(face)
            .padding(0)
            .style(iced::widget::button::text)
            .on_press(Message::HeadedTab(connection)),
    )
    .role(role::Tab)
    .name(test.test.as_str())
    .selected(active)
    .into()
}
