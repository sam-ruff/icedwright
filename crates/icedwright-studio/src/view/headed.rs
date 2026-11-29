//! The headed view, like Playwright's UI mode: the workspace's tests down the left, grouped by
//! binary, to list, filter, run, stop, rerun and watch headed from studio, beside the shown
//! test with the controls Playwright's inspector has (resume or pause, step over, step into,
//! run to end), the live frame with the next step's target, and the same step viewer as a
//! trace, so every step stays reviewable once it has passed. A run's output, compile errors
//! included, shows in place of the steps. Narrow, the tests list and the shown test take
//! turns behind a switcher.

use std::collections::BTreeMap;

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
const LIST_WIDTH: f32 = 260.0;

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
            Some(_) if headed.show_output => self.output_panel(viewer_width),
            Some(test) => column![
                self.controls(test),
                parts::rule(),
                banner(test, viewer_width),
                parts::rule(),
                self.headed_viewer(viewer_width)
            ]
            .height(Length::Fill)
            .into(),
            None if headed.show_output => self.output_panel(viewer_width),
            None => self.listener_state(),
        };
        let body: Element<'_, Message> = if narrow {
            let switcher = parts::strip(parts::tabs(
                "Headed panes",
                &[true, false],
                headed.narrow_tests,
                |tests| if tests { "Tests" } else { "Run" },
                Message::NarrowTests,
            ));
            let pane = if headed.narrow_tests {
                self.tests_panel(width)
            } else {
                main
            };
            column![switcher, pane].height(Length::Fill).into()
        } else {
            row![
                container(self.tests_panel(LIST_WIDTH)).width(Length::Fixed(LIST_WIDTH)),
                parts::divider(),
                main
            ]
            .height(Length::Fill)
            .into()
        };
        let Some(test) = headed.shown() else {
            return Page::new("Headed", body)
                .subtitle("Watch, pause and step running tests")
                .status(self.listener_status(width))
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
        let status_line = if test.steps.is_empty() && test.paused.is_none() {
            self.listener_status(width)
        } else {
            headed_step_status(
                headed.viewer.selected,
                test.steps.len(),
                test.paused.is_some(),
                headed.follow,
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
                "Save trace",
                Some(lucide!(Download)),
                Variant::Ghost,
                Some(Message::SaveTrace),
            ));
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

    /// Where the listener is, for the status bar, with a long socket path shortened in the
    /// middle so the bar stays one line.
    fn listener_status(&self, width: f32) -> String {
        match &self.headed.listener {
            Listener::Off | Listener::Starting => "Opening the headed socket".to_owned(),
            Listener::Listening(path) => {
                let room = parts::chars_in(width * 0.6, size::CAPTION, true);
                format!(
                    "Listening on {}",
                    parts::ellipsize_middle(&path.display().to_string(), room)
                )
            }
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
            Listener::Listening(_) => parts::empty(
                lucide!(MonitorPlay),
                "Waiting for headed tests",
                "Run a test from the list, or from a terminal:",
                Some(
                    container(parts::command("ICEDWRIGHT_HEADED=step cargo test"))
                        .max_width(360.0)
                        .into(),
                ),
            ),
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
            next: test.paused.as_ref(),
            width,
            theme: self.theme(),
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
        let output = parts::icon_toggle(
            "Show the run's output",
            lucide!(SquareTerminal),
            None,
            Some(Message::ShowOutput(!self.headed.show_output)),
            self.headed.show_output,
        );
        container(
            row![
                semantic(
                    row(actions)
                        .spacing(space::XS)
                        .align_y(Alignment::Center)
                        .wrap(),
                )
                .role(role::Toolbar)
                .name("Test controls"),
                Space::new().width(Length::Fill),
                output,
            ]
            .align_y(Alignment::Center),
        )
        .padding([space::XS, space::SM])
        .width(Length::Fill)
        .style(style::strip)
        .into()
    }

    /// What the selected test printed in its last run, or what the run printed outside any
    /// test, such as a compile error: kept, so a test that never connected still says why.
    fn output_panel(&self, width: f32) -> Element<'_, Message> {
        let workspace = &self.headed.workspace;
        let selected = workspace.selected.as_ref();
        let own = selected.and_then(|t| workspace.test_output.get(t));
        let (title, lines): (String, &[String]) = match (selected, own) {
            (Some(test), Some(lines)) if !lines.is_empty() => {
                (format!("Output of {}", test.name), lines)
            }
            _ => ("Output of the run".to_owned(), &workspace.output),
        };
        let head = parts::strip(
            row![
                container(parts::clipped(
                    &title,
                    width - 120.0,
                    size::TITLE,
                    false,
                    None
                ))
                .width(Length::Fill),
                parts::icon_action(
                    "Copy the output",
                    lucide!(Copy),
                    None,
                    (!lines.is_empty()).then(|| Message::CopyText(lines.join("\n"))),
                ),
                parts::icon_action(
                    "Close the output",
                    lucide!(X),
                    None,
                    Some(Message::ShowOutput(false)),
                ),
            ]
            .spacing(space::XS)
            .padding([0.0, space::XS])
            .align_y(Alignment::Center),
        );
        let body: Element<'_, Message> = if lines.is_empty() {
            parts::empty(
                lucide!(SquareTerminal),
                "No output yet",
                "What cargo and the tests print during a run shows here, compile errors included.",
                None,
            )
        } else {
            scrollable(
                semantic(
                    column(lines.iter().map(|line| {
                        text(line.clone())
                            .size(size::CODE)
                            .font(MONO)
                            .wrapping(iced::widget::text::Wrapping::Glyph)
                            .into()
                    }))
                    .padding(parts::SCROLL_END),
                )
                .role(role::Region)
                .name("Output"),
            )
            .height(Length::Fill)
            .into()
        };
        parts::panel(column![head, container(body).padding(space::SM)])
    }

    /// The workspace's tests grouped by binary, and the tests that connected from elsewhere.
    fn tests_panel(&self, width: f32) -> Element<'_, Message> {
        let workspace = &self.headed.workspace;
        let running = workspace.running.is_some();
        let failed = workspace.results.values().any(|r| *r == TestResult::Failed);
        let run_or_stop = if running {
            parts::icon_action(
                "Stop the run",
                lucide!(Square),
                None,
                Some(Message::StopRun),
            )
        } else {
            parts::icon_action(
                "Run all listed tests",
                lucide!(Play),
                None,
                workspace.tests.is_some().then_some(Message::RunTests(None)),
            )
        };
        let tools = row![
            parts::icon_toggle(
                "Watch: rerun when a source changes",
                lucide!(Eye),
                None,
                Some(Message::Watch(!workspace.watch)),
                workspace.watch,
            ),
            parts::icon_toggle(
                "Pause before each test's first step",
                lucide!(Footprints),
                None,
                Some(Message::StepThrough(!workspace.step)),
                workspace.step,
            ),
            parts::icon_action(
                "Rerun failed tests",
                lucide!(RotateCcw),
                None,
                (failed && !running).then_some(Message::RerunFailed),
            ),
            parts::icon_action(
                "List the tests again",
                lucide!(RefreshCw),
                None,
                (workspace.tests.is_some() && !workspace.listing).then_some(Message::ListTests),
            ),
            run_or_stop,
        ]
        .spacing(0)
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
                    parts::command(&format!("cargo {}", list_args().join(" "))),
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
        let mut groups: BTreeMap<&str, Vec<&TestCase>> = BTreeMap::new();
        for case in workspace.visible() {
            groups.entry(case.binary.as_str()).or_default().push(case);
        }
        let row_width = width - 2.0 * space::SM;
        let mut items: Vec<Element<'_, Message>> = Vec::new();
        for (binary, cases) in groups {
            let folded = workspace.folded.contains(binary);
            items.push(binary_row(binary, &cases, folded, workspace, row_width));
            if !folded {
                items.extend(
                    cases
                        .into_iter()
                        .map(|case| self.workspace_row(case, row_width)),
                );
            }
        }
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
                connected_row(
                    *connection,
                    test,
                    self.headed.active == Some(*connection),
                    row_width,
                )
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
            semantic(column(items).width(Length::Fill).padding(parts::SCROLL_END))
                .role(role::List)
                .name("Tests"),
        )
        .height(Length::Fill);
        let mut panel = column![head, body, list];
        if let Some(last) = &workspace.last_command {
            let line = row![
                container(parts::clipped(
                    last,
                    row_width - 36.0,
                    size::CAPTION,
                    true,
                    Some(Tone::Neutral)
                ))
                .width(Length::Fill),
                parts::inline_icon(
                    "Copy command",
                    lucide!(Copy),
                    Message::CopyText(last.clone())
                ),
            ]
            .spacing(space::XS)
            .align_y(Alignment::Center);
            panel = panel.push(parts::rule()).push(
                semantic(container(line).padding([space::XS, space::SM]))
                    .role(role::Text)
                    .name(last.clone())
                    .description("command"),
            );
        }
        semantic(parts::panel(panel))
            .role(role::Region)
            .name("Tests")
            .into()
    }

    fn workspace_row(&self, case: &TestCase, width: f32) -> Element<'_, Message> {
        let workspace = &self.headed.workspace;
        let connection = self
            .headed
            .tests
            .iter()
            .rev()
            .find(|(_, test)| case.is(&test.test))
            .map(|(id, _)| *id);
        let active = (connection.is_some() && connection == self.headed.active)
            || (connection.is_none() && workspace.selected.as_ref() == Some(case));
        let result = workspace.results.get(case).copied();
        let status: Element<'_, Message> = match result {
            Some(TestResult::Running) => spinner(0.25).into(),
            Some(TestResult::Passed) => {
                parts::toned_icon(lucide!(CircleCheck), 14.0, Tone::Success)
            }
            Some(TestResult::Failed) => parts::toned_icon(lucide!(CircleX), 14.0, Tone::Danger),
            None => parts::icon(lucide!(Minus), 14.0),
        };
        let name = case
            .name
            .rsplit("::")
            .next()
            .unwrap_or(&case.name)
            .to_owned();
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
            container(parts::clipped(
                &name,
                width - 16.0 - 32.0 - 4.0 * space::SM - 16.0,
                size::BODY,
                false,
                None
            ))
            .width(Length::Fill),
            run
        ]
        .spacing(space::SM)
        .align_y(Alignment::Center);
        let face = container(line)
            .padding(iced::Padding::from([space::XXS, space::SM]).left(space::LG))
            .width(Length::Fill)
            .style(style::row(active, false, Tone::Neutral));
        let label = match result {
            Some(TestResult::Running) => "running",
            Some(TestResult::Passed) => "passed",
            Some(TestResult::Failed) => "failed",
            None => "not run",
        };
        semantic(
            iced::widget::button(face)
                .padding(0)
                .style(iced::widget::button::text)
                .on_press(Message::SelectTest(case.clone())),
        )
        .role(role::ListItem)
        .name(case.id())
        .description(label)
        .selected(active)
        .into()
    }
}

/// The status bar's place for a headed test with `ran` steps behind it, counted as the step
/// list counts them: a paused test's next step is one of them, and is the one shown while
/// following.
fn headed_step_status(selected: usize, ran: usize, paused: bool, follow: bool) -> String {
    let total = ran + usize::from(paused);
    if follow && paused {
        return format!("Step {total} of {total}  ·  waiting to run");
    }
    let place = (selected + 1).min(total.max(1));
    let mode = if follow { "following" } else { "reviewing" };
    format!("Step {place} of {total}  ·  {mode}")
}

/// A binary's heading in the tests tree: a chevron that folds it, its name and how its tests
/// went.
fn binary_row<'a>(
    binary: &str,
    cases: &[&TestCase],
    folded: bool,
    workspace: &crate::studio::WorkspaceTests,
    width: f32,
) -> Element<'a, Message> {
    let failed = cases
        .iter()
        .filter(|c| workspace.results.get(**c) == Some(&TestResult::Failed))
        .count();
    let summary = if failed > 0 {
        format!("{failed} failed")
    } else {
        count(cases.len(), "test")
    };
    let line = row![
        parts::icon(
            if folded {
                lucide!(ChevronRight)
            } else {
                lucide!(ChevronDown)
            },
            14.0
        ),
        container(parts::clipped(
            binary,
            width - 120.0,
            size::CODE,
            true,
            None
        ))
        .width(Length::Fill),
        text(summary).size(size::CAPTION).style(if failed > 0 {
            style::toned(Tone::Danger)
        } else {
            style::toned(Tone::Neutral)
        }),
    ]
    .spacing(space::XS)
    .align_y(Alignment::Center);
    semantic(
        iced::widget::button(container(line).padding([space::XS, space::SM]))
            .padding(0)
            .width(Length::Fill)
            .style(iced::widget::button::text)
            .on_press(Message::ToggleBinary(binary.to_owned())),
    )
    .role(role::TreeItem)
    .name(binary.to_owned())
    .expanded(!folded)
    .into()
}

/// What the shown test is doing, across the top of the viewer.
fn banner(test: &HeadedTest, width: f32) -> Element<'_, Message> {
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
        (None, Some(paused)) => {
            let line = paused.describe();
            let detail = paused
                .locator
                .clone()
                .filter(|locator| !line.contains(locator.as_str()));
            (lucide!(Pause), line, detail)
        }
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
    let room = width - 2.0 * space::MD - 16.0 - space::SM;
    let mut words = row![
        semantic(parts::clipped(&line, room * 0.7, size::BODY, false, None))
            .role(role::Status)
            .name(line.clone()),
    ]
    .spacing(space::SM)
    .align_y(Alignment::Center);
    if let Some(detail) = detail {
        words = words.push(parts::clipped(
            &detail,
            room * 0.3,
            size::CODE,
            true,
            Some(Tone::Neutral),
        ));
    }
    container(
        row![
            parts::toned_icon(glyph, 16.0, status.tone()),
            container(words).width(Length::Fill)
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
    width: f32,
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
            parts::clipped(&short, width - 48.0, size::BODY, false, None),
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

#[cfg(test)]
mod tests {
    use super::headed_step_status;

    #[test]
    fn the_status_bar_counts_steps_as_the_list_does() {
        assert_eq!(
            headed_step_status(0, 1, true, true),
            "Step 2 of 2  ·  waiting to run"
        );
        assert_eq!(
            headed_step_status(0, 1, true, false),
            "Step 1 of 2  ·  reviewing"
        );
        assert_eq!(
            headed_step_status(2, 3, false, true),
            "Step 3 of 3  ·  following"
        );
        assert_eq!(
            headed_step_status(0, 0, true, true),
            "Step 1 of 1  ·  waiting to run"
        );
    }
}
