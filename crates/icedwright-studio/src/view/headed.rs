//! The headed view, like Playwright's UI mode: the workspace's tests down the left, to list,
//! filter and run headed from studio, beside the shown test with the controls Playwright's
//! inspector has (resume or pause, step over, step into, run to end), the live frame with the
//! next step's target, and the same step viewer as a trace, so every step stays reviewable
//! once it has passed.

use iced::widget::{Space, column, container, row, scrollable, text};
use iced::{Alignment, Element, Length};
use iced_cube::feedback::spinner::spinner;
use iced_cube::lucide;
use iced_cube::primitives::button::Variant;
use iced_cube::primitives::input::input;
use icedwright_probe::{role, semantic};

use super::steps::{Live, Steps};
use super::{Page, parts};
use crate::export::{count, duration};
use crate::headed::ConnectionId;
use crate::keys::{Control, hint};
use crate::runner::{TestCase, list_args};
use crate::studio::{HeadedStatus, HeadedTest, Listener, Message, Studio, TestResult};
use crate::style::{self, MONO, Tone, metric, size, space};

/// The tests list's width beside the viewer.
const LIST_WIDTH: f32 = 248.0;

impl Studio {
    pub(crate) fn headed_page(&self, width: f32) -> Page<'_> {
        let headed = &self.headed;
        let narrow = width < metric::NARROW;
        let viewer_width = if narrow {
            width
        } else {
            width - LIST_WIDTH - 1.0
        };
        let main: Element<'_, Message> = match headed.shown() {
            Some(test) => column![
                self.controls(test),
                parts::rule(),
                banner(test),
                parts::rule(),
                self.headed_viewer(viewer_width)
            ]
            .height(Length::Fill)
            .into(),
            None => self.listener_state(),
        };
        let body: Element<'_, Message> = if narrow {
            column![
                container(self.tests_panel()).height(Length::Fixed(220.0)),
                parts::rule(),
                main
            ]
            .into()
        } else {
            row![
                container(self.tests_panel()).width(Length::Fixed(LIST_WIDTH)),
                parts::divider(),
                main
            ]
            .height(Length::Fill)
            .into()
        };
        let Some(test) = headed.shown() else {
            return Page::new("Headed", body)
                .subtitle("Watch, pause and step running tests")
                .status(self.listener_status())
                .flush();
        };
        let status = test.status();
        let mut badges = vec![parts::tone_badge(status.label(), status.tone())];
        if let Some(hold) = test.hold() {
            badges.push(parts::tone_badge(
                format!("Slow motion {} ms", hold.as_millis()),
                Tone::Neutral,
            ));
        }
        let selected = headed.viewer.selected;
        let status_line = if test.steps.is_empty() {
            self.listener_status()
        } else {
            format!(
                "Step {} of {}  ·  {}",
                selected + 1,
                test.steps.len(),
                if headed.follow {
                    "following"
                } else {
                    "reviewing"
                }
            )
        };
        let (module, name) = super::trace::split_test(&test.test);
        let subtitle = match headed.tests.len() {
            1 => format!("{module}headed test"),
            n => format!("{module}headed test, one of {n} connected"),
        };
        let mut actions = Vec::new();
        if test.finished.is_some() {
            actions.extend(super::trace::run_actions());
            actions.push(parts::action(
                "Open as trace",
                Some(lucide!(Film)),
                Variant::Outline,
                Some(Message::OpenAsTrace),
            ));
        }
        Page {
            badges,
            actions,
            status: Some(status_line),
            ..Page::new(name, body).subtitle(subtitle).flush()
        }
    }

    /// Where the listener is, for the status bar.
    fn listener_status(&self) -> String {
        match &self.headed.listener {
            Listener::Off | Listener::Starting => "Opening the headed socket".to_owned(),
            Listener::Listening(path) => format!("Listening on {}", path.display()),
            Listener::Failed(_) => "Not listening".to_owned(),
        }
    }

    /// The right of the page before a test connects: the listener's state.
    fn listener_state(&self) -> Element<'_, Message> {
        let mut body = column![].spacing(space::MD).height(Length::Fill);
        if let Some(error) = &self.headed.error {
            body = body.push(parts::error(error));
        }
        let state = match &self.headed.listener {
            Listener::Off | Listener::Starting => parts::loading("Opening the headed socket"),
            Listener::Failed(reason) => parts::empty(
                lucide!(Unplug),
                "Headed tests cannot connect",
                reason.clone(),
                Some(parts::action(
                    "Retry",
                    Some(lucide!(RefreshCw)),
                    Variant::Primary,
                    Some(Message::Listen),
                )),
            ),
            Listener::Listening(path) => {
                let how = column![
                    text("Run a test from the list, or from a terminal with")
                        .size(size::BODY)
                        .style(style::muted),
                    container(
                        text("ICEDWRIGHT_HEADED=step cargo test")
                            .size(size::CODE)
                            .font(MONO)
                    )
                    .padding([space::XS, space::SM])
                    .style(style::well),
                    text(format!(
                        "Tests connect to {}. ICEDWRIGHT_HEADED=1 watches without pausing, \
                         and ICEDWRIGHT_SLOW_MO=400ms slows each step down.",
                        path.display()
                    ))
                    .size(size::CAPTION)
                    .style(style::muted)
                    .align_x(Alignment::Center),
                ]
                .spacing(space::XS)
                .align_x(Alignment::Center);
                parts::empty(
                    lucide!(MonitorPlay),
                    "Waiting for headed tests",
                    "Tests that run headed connect here and stream every step as it happens.",
                    Some(how.into()),
                )
            }
        };
        container(body.push(state))
            .padding(space::LG)
            .height(Length::Fill)
            .into()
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
            next: test.paused.as_ref().filter(|_| headed.follow),
            width,
        }
        .view()
    }

    fn controls<'a>(&self, test: &'a HeadedTest) -> Element<'a, Message> {
        let ended = test.finished.is_some();
        let paused = test.paused.as_ref();
        let control = |control| (!ended).then_some(Message::Control(control));
        let (resume_label, resume_icon) = if paused.is_some() {
            ("Resume", lucide!(Play))
        } else {
            ("Pause", lucide!(Pause))
        };
        let nested = paused.is_some_and(|p| p.depth > 0);
        let step_into = parts::tip(
            parts::action(
                "Step into",
                Some(lucide!(ArrowDownToLine)),
                Variant::Ghost,
                nested.then(|| control(Control::StepInto)).flatten(),
            ),
            if nested {
                format!("Step into  {}", hint("Step into").unwrap_or_default())
            } else {
                "Step into works inside a step that runs other steps; the next step runs \
                 none, so Step over does the same"
                    .to_owned()
            },
        );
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
                Variant::Ghost,
                hint("Step over"),
                control(Control::StepOver),
            ),
            step_into,
            parts::hinted(
                "Run to end",
                Some(lucide!(SkipForward)),
                Variant::Ghost,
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
        container(
            semantic(
                row(actions)
                    .spacing(space::XS)
                    .align_y(Alignment::Center)
                    .wrap(),
            )
            .role(role::Toolbar)
            .name("Test controls"),
        )
        .padding([space::XS, space::SM])
        .width(Length::Fill)
        .style(style::strip)
        .into()
    }

    /// The workspace's tests, and the tests that connected from elsewhere.
    fn tests_panel(&self) -> Element<'_, Message> {
        let workspace = &self.headed.workspace;
        let running = workspace.running.is_some();
        let tools = row![
            parts::icon_toggle(
                "Pause before each test's first step",
                lucide!(Footprints),
                None,
                Some(Message::StepThrough(!workspace.step)),
                workspace.step,
            ),
            parts::icon_action(
                "List the tests again",
                lucide!(RefreshCw),
                None,
                (workspace.tests.is_some() && !workspace.listing).then_some(Message::ListTests),
            ),
            parts::icon_action(
                "Run all listed tests",
                lucide!(Play),
                None,
                (workspace.tests.is_some() && !running).then_some(Message::RunTests(None)),
            ),
        ]
        .spacing(space::XXS)
        .align_y(Alignment::Center);
        let head = parts::strip(
            row![
                parts::title("Tests"),
                Space::new().width(Length::Fill),
                tools
            ]
            .padding(iced::Padding::default().left(space::XS))
            .align_y(Alignment::Center),
        );
        let mut body = column![].spacing(space::SM).padding(space::SM);
        if let Some(error) = &workspace.error {
            body = body.push(parts::error(error));
        }
        if let Some(error) = self
            .headed
            .error
            .as_ref()
            .filter(|_| self.headed.shown().is_some())
        {
            body = body.push(parts::error(error));
        }
        body = match (&workspace.tests, workspace.listing) {
            (None, true) => body.push(parts::loading("Listing the workspace's tests")),
            (None, false) => body.push(
                column![
                    parts::quiet("List the workspace's tests to run them headed from here."),
                    parts::action(
                        "List tests",
                        Some(lucide!(ListTodo)),
                        Variant::Outline,
                        Some(Message::ListTests),
                    ),
                    command(&format!("cargo {}", list_args().join(" "))),
                ]
                .spacing(space::SM),
            ),
            (Some(_), _) => body.push(
                semantic(input("Filter tests", &workspace.filter).on_input(Message::TestFilter))
                    .role(role::SearchBox)
                    .name("Filter tests")
                    .value(workspace.filter.as_str()),
            ),
        };
        let mut items: Vec<Element<'_, Message>> = workspace
            .visible()
            .into_iter()
            .map(|case| self.workspace_row(case))
            .collect();
        let others: Vec<Element<'_, Message>> = self
            .headed
            .tests
            .iter()
            .filter(|(_, test)| {
                !workspace
                    .tests
                    .iter()
                    .flatten()
                    .any(|case| case.is(&test.test))
            })
            .map(|(connection, test)| {
                connected_row(*connection, test, self.headed.active == Some(*connection))
            })
            .collect();
        if !others.is_empty() {
            items.push(
                container(parts::eyebrow("Connected"))
                    .padding([space::SM, space::MD])
                    .into(),
            );
            items.extend(others);
        }
        let list = scrollable(
            semantic(column(items).width(Length::Fill))
                .role(role::List)
                .name("Tests"),
        )
        .height(Length::Fill);
        let mut panel = column![head, body, list];
        if let Some(last) = &workspace.last_command {
            panel = panel.push(parts::rule()).push(
                container(command(last))
                    .padding(space::SM)
                    .width(Length::Fill),
            );
        }
        semantic(parts::panel(panel))
            .role(role::Region)
            .name("Tests")
            .into()
    }

    fn workspace_row(&self, case: &TestCase) -> Element<'_, Message> {
        let workspace = &self.headed.workspace;
        let connection = self
            .headed
            .tests
            .iter()
            .rev()
            .find(|(_, test)| case.is(&test.test))
            .map(|(id, _)| *id);
        let active = connection.is_some() && connection == self.headed.active;
        let result = workspace.results.get(case).copied();
        let status: Element<'_, Message> = match result {
            Some(TestResult::Running) => spinner(0.25).into(),
            Some(TestResult::Passed) => {
                parts::toned_icon(lucide!(CircleCheck), 14.0, Tone::Success)
            }
            Some(TestResult::Failed) => parts::toned_icon(lucide!(CircleX), 14.0, Tone::Danger),
            None => parts::icon(lucide!(Circle), 14.0),
        };
        let name = case
            .name
            .rsplit("::")
            .next()
            .unwrap_or(&case.name)
            .to_owned();
        let words = column![
            text(name)
                .size(size::BODY)
                .wrapping(iced::widget::text::Wrapping::None),
            text(case.binary.clone())
                .size(size::CAPTION)
                .font(MONO)
                .style(style::muted)
                .wrapping(iced::widget::text::Wrapping::None),
        ];
        let run = parts::icon_action(
            "Run",
            lucide!(Play),
            None,
            workspace
                .running
                .is_none()
                .then(|| Message::RunTests(Some(case.clone()))),
        );
        let line = row![
            container(status).width(Length::Fixed(16.0)),
            container(words).width(Length::Fill).clip(true),
            run
        ]
        .spacing(space::SM)
        .align_y(Alignment::Center);
        let face = container(line)
            .padding([space::XS, space::SM])
            .width(Length::Fill)
            .style(style::row(active, false, Tone::Neutral));
        let label = match result {
            Some(TestResult::Running) => "running",
            Some(TestResult::Passed) => "passed",
            Some(TestResult::Failed) => "failed",
            None => "not run",
        };
        let item: Element<'_, Message> = match connection {
            Some(connection) => iced::widget::button(face)
                .padding(0)
                .style(iced::widget::button::text)
                .on_press(Message::HeadedTab(connection))
                .into(),
            None => face.into(),
        };
        semantic(item)
            .role(role::ListItem)
            .name(case.id())
            .description(label)
            .selected(active)
            .into()
    }
}

/// A command as it was or will be run, in small monospace that wraps anywhere.
fn command<'a>(line: &str) -> Element<'a, Message> {
    semantic(
        container(
            text(line.to_owned())
                .size(size::CAPTION)
                .font(MONO)
                .style(style::muted)
                .wrapping(iced::widget::text::Wrapping::Glyph),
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

/// What the shown test is doing, across the top of the viewer.
fn banner(test: &HeadedTest) -> Element<'_, Message> {
    let status = test.status();
    let (glyph, line, detail): (_, String, Option<String>) = match (&test.finished, &test.paused) {
        (Some(None), _) => (
            lucide!(CircleCheck),
            format!("Passed after {}", count(test.steps.len(), "step")),
            None,
        ),
        (Some(Some(failure)), _) => (
            lucide!(CircleX),
            format!("Failed after {}", count(test.steps.len(), "step")),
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
    let mut words = row![
        semantic(
            text(line.clone())
                .size(size::BODY)
                .font(iced_cube::theme::semibold())
                .wrapping(iced::widget::text::Wrapping::None)
        )
        .role(role::Status)
        .name(line),
    ]
    .spacing(space::SM)
    .align_y(Alignment::Center);
    if let Some(detail) = detail {
        words = words.push(
            text(detail)
                .size(size::CODE)
                .font(MONO)
                .style(style::muted)
                .wrapping(iced::widget::text::Wrapping::None),
        );
    }
    container(
        row![
            parts::toned_icon(glyph, 16.0, status.tone()),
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

fn connected_row(
    connection: ConnectionId,
    test: &HeadedTest,
    active: bool,
) -> Element<'_, Message> {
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
        container(parts::toned_icon(glyph, 14.0, status.tone())).width(Length::Fixed(16.0)),
        column![
            text(short)
                .size(size::BODY)
                .wrapping(iced::widget::text::Wrapping::None),
            text(format!(
                "{}, {}",
                status.label(),
                count(test.steps.len(), "step")
            ))
            .size(size::CAPTION)
            .style(style::muted),
        ]
        .width(Length::Fill),
    ]
    .spacing(space::SM)
    .align_y(Alignment::Center);
    let face = container(line)
        .padding([space::XS, space::SM])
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
