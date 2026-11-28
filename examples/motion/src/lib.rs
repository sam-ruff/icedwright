//! Animations that take time only from redraw instants.
//!
//! Every animation reads the instant `window::frames()` delivers and nothing else, so a
//! harness on virtual time decides exactly where each one is. A start asked for between
//! frames waits for the next frame's instant.

mod drawing;

use std::time::Duration;

use iced::time::Instant;
use iced::widget::{button, canvas, column, container, pin, row, stack, text};
use iced::{Animation, Center, Color, Element, Fill, Subscription, Task, Theme, window};
use icedwright_probe::{Messages, TaskName, TestId, role, semantic};

pub use drawing::{Chart, Spinner};

/// How long the panel takes to slide in or out.
pub const PANEL_SLIDE: Duration = Duration::from_millis(300);

/// How long the toast stays up.
pub const TOAST_FOR: Duration = Duration::from_secs(4);

/// How long the chart takes to grow in.
pub const CHART_GROW: Duration = Duration::from_millis(600);

/// How long the spinner takes for one turn.
pub const SPIN_PERIOD: Duration = Duration::from_secs(1);

/// The environment variable a child process sets to change the accent colour, as `#rrggbb`.
pub const ACCENT_VAR: &str = "MOTION_ACCENT";

/// The accent when none is set.
pub const DEFAULT_ACCENT: Color = Color::from_rgb8(0x2b, 0x6c, 0xd4);

const PANEL_WIDTH: f32 = 240.0;

icedwright_probe::task_name! {
    /// Loads the dashboard's figures.
    pub LoadDashboard: Vec<f32>;
}

/// Test ids.
#[derive(Debug, Clone, Copy, PartialEq, Eq, TestId)]
pub enum Ids {
    /// The sliding panel.
    Panel,
    /// The dashboard chart.
    Chart,
    /// The clock text.
    Clock,
}

/// Everything the app reacts to.
#[derive(Debug, Clone, Messages)]
pub enum Message {
    /// A redraw at this instant.
    Frame(Instant),
    /// A second passed.
    Tick(Instant),
    /// Slides the panel in or out.
    TogglePanel,
    /// The button inside the panel.
    PanelAction,
    /// Shows the toast.
    Notify,
    /// Loads the dashboard.
    Load,
    /// The dashboard's figures arrived.
    Loaded(Vec<f32>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Start {
    Panel(bool),
    Toast,
    Chart,
    Spinner,
}

/// The app's state.
#[derive(Debug)]
pub struct Motion {
    accent: Color,
    now: Option<Instant>,
    pending: Vec<Start>,
    panel: Animation<bool>,
    panel_actions: u32,
    toast: Toast,
    loading: Option<Instant>,
    spinner_waiting: bool,
    figures: Vec<f32>,
    chart: Animation<bool>,
    ticks: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Toast {
    Hidden,
    Waiting,
    Since(Instant),
}

impl Motion {
    /// The app with `accent` as its accent colour. The chart grows in on the first frame.
    #[must_use]
    pub fn new(accent: Color) -> Self {
        Self {
            accent,
            now: None,
            pending: vec![Start::Chart],
            panel: Animation::new(false).duration(PANEL_SLIDE),
            panel_actions: 0,
            toast: Toast::Hidden,
            loading: None,
            spinner_waiting: false,
            figures: vec![0.4, 0.7, 0.55, 0.9, 0.3],
            chart: Animation::new(false).duration(CHART_GROW),
            ticks: 0,
        }
    }

    /// The accent colour.
    #[must_use]
    pub fn accent(&self) -> Color {
        self.accent
    }

    /// The last frame's instant.
    #[must_use]
    pub fn now(&self) -> Option<Instant> {
        self.now
    }

    /// Whether the panel is in, or sliding in.
    #[must_use]
    pub fn panel_open(&self) -> bool {
        self.panel.value()
    }

    /// The panel's left edge relative to its resting place, from `-PANEL_WIDTH` to 0.
    #[must_use]
    pub fn panel_offset(&self) -> f32 {
        let Some(now) = self.now else {
            return if self.panel.value() {
                0.0
            } else {
                -PANEL_WIDTH
            };
        };
        self.panel.interpolate(-PANEL_WIDTH, 0.0, now)
    }

    /// How often the panel's button was pressed.
    #[must_use]
    pub fn panel_actions(&self) -> u32 {
        self.panel_actions
    }

    /// Whether the toast is up.
    #[must_use]
    pub fn toast_shown(&self) -> bool {
        self.toast != Toast::Hidden
    }

    /// Whether the dashboard is loading.
    #[must_use]
    pub fn loading(&self) -> bool {
        self.loading.is_some() || self.spinner_waiting
    }

    /// The dashboard's figures.
    #[must_use]
    pub fn figures(&self) -> &[f32] {
        &self.figures
    }

    /// How far the chart has grown, from 0 to 1.
    #[must_use]
    pub fn chart_progress(&self) -> f32 {
        let Some(now) = self.now else {
            return 0.0;
        };
        self.chart.interpolate(0.0, 1.0, now)
    }

    /// Seconds counted by the clock.
    #[must_use]
    pub fn ticks(&self) -> u64 {
        self.ticks
    }

    /// The clock's text, as `hh:mm:ss` since boot.
    #[must_use]
    pub fn clock(&self) -> String {
        let (hours, rest) = (self.ticks / 3600, self.ticks % 3600);
        format!("{hours:02}:{:02}:{:02}", rest / 60, rest % 60)
    }

    fn spinner_turns(&self) -> f32 {
        let (Some(now), Some(since)) = (self.now, self.loading) else {
            return 0.0;
        };
        now.saturating_duration_since(since).as_secs_f32() / SPIN_PERIOD.as_secs_f32()
    }

    /// Whether anything moves at `now`, so frames are wanted.
    #[must_use]
    pub fn animating(&self) -> bool {
        let Some(now) = self.now else {
            return true;
        };
        !self.pending.is_empty()
            || self.panel.is_animating(now)
            || self.chart.is_animating(now)
            || self.toast_shown()
            || self.loading()
    }

    /// Applies one message.
    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Frame(at) => {
                self.frame(at);
                Task::none()
            }
            Message::Tick(_) => {
                self.ticks += 1;
                Task::none()
            }
            Message::TogglePanel => {
                self.pending.push(Start::Panel(!self.panel_target()));
                Task::none()
            }
            Message::PanelAction => {
                self.panel_actions += 1;
                Task::none()
            }
            Message::Notify => {
                self.toast = Toast::Waiting;
                self.pending.push(Start::Toast);
                Task::none()
            }
            Message::Load => {
                if self.loading() {
                    return Task::none();
                }
                self.spinner_waiting = true;
                self.pending.push(Start::Spinner);
                Task::perform(LoadDashboard::task(load_figures()), Message::Loaded)
            }
            Message::Loaded(figures) => {
                self.loading = None;
                self.spinner_waiting = false;
                self.pending.retain(|start| *start != Start::Spinner);
                self.figures = figures;
                self.chart = Animation::new(false).duration(CHART_GROW);
                self.pending.push(Start::Chart);
                Task::none()
            }
        }
    }

    fn panel_target(&self) -> bool {
        self.pending
            .iter()
            .rev()
            .find_map(|start| match start {
                Start::Panel(open) => Some(*open),
                _ => None,
            })
            .unwrap_or_else(|| self.panel.value())
    }

    fn frame(&mut self, at: Instant) {
        self.now = Some(at);
        for start in std::mem::take(&mut self.pending) {
            match start {
                Start::Panel(open) => self.panel.go_mut(open, at),
                Start::Toast => self.toast = Toast::Since(at),
                Start::Chart => self.chart.go_mut(true, at),
                Start::Spinner => {
                    if self.spinner_waiting {
                        self.loading = Some(at);
                        self.spinner_waiting = false;
                    }
                }
            }
        }
        if let Toast::Since(since) = self.toast
            && at.saturating_duration_since(since) >= TOAST_FOR
        {
            self.toast = Toast::Hidden;
        }
    }

    /// Frames while something moves, and the clock every second.
    pub fn subscription(&self) -> Subscription<Message> {
        let clock = iced::time::every(Duration::from_secs(1)).map(Message::Tick);
        if !self.animating() {
            return clock;
        }
        Subscription::batch([clock, window::frames().map(Message::Frame)])
    }

    /// Draws the dashboard with the panel, spinner and toast over it.
    pub fn view(&self) -> Element<'_, Message> {
        let accent = self.accent;
        let toolbar = row![
            semantic(button("Panel").on_press(Message::TogglePanel))
                .role(role::Button)
                .name("Panel"),
            semantic(button("Notify").on_press(Message::Notify))
                .role(role::Button)
                .name("Notify"),
            semantic(button("Load").on_press(Message::Load))
                .role(role::Button)
                .name("Load"),
            semantic(text(self.clock()))
                .role(role::Text)
                .name("Clock")
                .test_id(Ids::Clock),
        ]
        .spacing(8)
        .align_y(Center);

        let cards = row(self.figures.iter().zip(1..).map(|(value, index)| {
            container(column![
                text(format!("Card {index}")),
                text(format!("{:.0}%", value * 100.0)),
            ])
            .padding(12)
            .width(Fill)
            .style(container::rounded_box)
            .into()
        }))
        .spacing(8);

        let chart = semantic(
            canvas(Chart {
                values: self.figures.clone(),
                progress: self.chart_progress(),
                accent,
            })
            .width(Fill)
            .height(200),
        )
        .role(role::Canvas)
        .name("Chart")
        .test_id(Ids::Chart);

        let mut dashboard = column![toolbar, cards, chart].spacing(12).padding(16);
        if self.loading() {
            dashboard = dashboard.push(
                semantic(
                    canvas(Spinner {
                        turns: self.spinner_turns(),
                        accent,
                    })
                    .width(32)
                    .height(32),
                )
                .role(role::ProgressIndicator)
                .name("Loading")
                .busy(true),
            );
        }

        let panel = container(
            column![
                text("Panel"),
                semantic(button("Panel action").on_press(Message::PanelAction))
                    .role(role::Button)
                    .name("Panel action"),
            ]
            .spacing(8),
        )
        .padding(12)
        .width(PANEL_WIDTH)
        .height(Fill)
        .style(container::rounded_box);
        let panel = semantic(pin(panel).x(self.panel_offset()).height(Fill))
            .role(role::Region)
            .name("Panel")
            .test_id(Ids::Panel)
            .hidden(!self.panel_open() && self.panel_offset() <= -PANEL_WIDTH);

        let mut layers = stack![dashboard].width(Fill).height(Fill);
        if self.panel_open() || self.panel_offset() > -PANEL_WIDTH {
            layers = layers.push(panel);
        }
        if self.toast_shown() {
            let toast = semantic(
                container(text("Saved"))
                    .padding(10)
                    .style(container::rounded_box),
            )
            .role(role::Status)
            .name("Saved");
            layers = layers.push(
                container(toast)
                    .width(Fill)
                    .height(Fill)
                    .align_x(Center)
                    .align_bottom(Fill)
                    .padding(16),
            );
        }
        layers.into()
    }
}

async fn load_figures() -> Vec<f32> {
    vec![0.6, 0.35, 0.8, 0.5, 0.95]
}

/// Reads `#rrggbb` or `rrggbb`.
#[must_use]
pub fn parse_accent(text: &str) -> Option<Color> {
    let hex = text.trim().trim_start_matches('#');
    if hex.len() != 6 || !hex.is_ascii() {
        return None;
    }
    let channel = |at: usize| u8::from_str_radix(&hex[at..at + 2], 16).ok();
    Some(Color::from_rgb8(channel(0)?, channel(2)?, channel(4)?))
}

/// The accent from [`ACCENT_VAR`], or [`DEFAULT_ACCENT`].
#[must_use]
pub fn accent_from_env() -> Color {
    std::env::var(ACCENT_VAR)
        .ok()
        .and_then(|value| parse_accent(&value))
        .unwrap_or(DEFAULT_ACCENT)
}

/// The app as a program. The accent is read from [`ACCENT_VAR`] once, here.
pub fn program()
-> iced::Application<impl iced::Program<State = Motion, Message = Message, Theme = Theme>> {
    let accent = accent_from_env();
    iced::application(move || Motion::new(accent), Motion::update, Motion::view)
        .title("Motion")
        .subscription(Motion::subscription)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn start() -> (Motion, Instant) {
        let mut motion = Motion::new(DEFAULT_ACCENT);
        let t0 = icedwright_probe::time::now();
        let _ = motion.update(Message::Frame(t0));
        (motion, t0)
    }

    #[test]
    fn frames_are_wanted_until_the_first_one_arrives() {
        let motion = Motion::new(DEFAULT_ACCENT);
        assert!(motion.animating());
        assert_eq!(motion.chart_progress(), 0.0);
    }

    #[test]
    fn the_chart_grows_in_from_the_first_frame() {
        let (mut motion, t0) = start();
        assert!(motion.chart_progress() < 0.01);
        let _ = motion.update(Message::Frame(t0 + CHART_GROW));
        assert!((motion.chart_progress() - 1.0).abs() < 1e-3);
        assert!(!motion.animating());
    }

    #[test]
    fn the_panel_starts_sliding_on_the_frame_after_the_press() {
        let (mut motion, t0) = start();
        let _ = motion.update(Message::Frame(t0 + CHART_GROW));
        let _ = motion.update(Message::TogglePanel);
        assert!(motion.panel_offset() <= -PANEL_WIDTH);
        let pressed = t0 + Duration::from_secs(5);
        let _ = motion.update(Message::Frame(pressed));
        assert!(motion.panel_open());
        assert!(motion.panel_offset() <= -PANEL_WIDTH + 1.0);
        let _ = motion.update(Message::Frame(pressed + PANEL_SLIDE));
        assert!(motion.panel_offset().abs() < 1e-3);
        assert!(!motion.animating());
    }

    #[test]
    fn toggling_twice_before_a_frame_leaves_the_panel_closed() {
        let (mut motion, t0) = start();
        let _ = motion.update(Message::TogglePanel);
        let _ = motion.update(Message::TogglePanel);
        let _ = motion.update(Message::Frame(t0 + Duration::from_millis(16)));
        assert!(!motion.panel_open());
    }

    #[test]
    fn the_toast_leaves_at_exactly_four_seconds() {
        let (mut motion, t0) = start();
        let _ = motion.update(Message::Notify);
        assert!(motion.toast_shown());
        let _ = motion.update(Message::Frame(t0));
        let _ = motion.update(Message::Frame(t0 + Duration::from_millis(3990)));
        assert!(motion.toast_shown());
        let _ = motion.update(Message::Frame(t0 + TOAST_FOR));
        assert!(!motion.toast_shown());
    }

    #[test]
    fn the_spinner_shows_while_loading_and_turns_with_frames() {
        let (mut motion, t0) = start();
        let _ = motion.update(Message::Load);
        assert!(motion.loading());
        let _ = motion.update(Message::Frame(t0));
        let _ = motion.update(Message::Frame(t0 + SPIN_PERIOD / 4));
        assert!((motion.spinner_turns() - 0.25).abs() < 1e-3);
        assert!(motion.animating());
        let _ = motion.update(Message::Loaded(vec![0.1, 0.2]));
        assert!(!motion.loading());
        assert_eq!(motion.figures(), &[0.1, 0.2]);
    }

    #[test]
    fn loading_twice_starts_one_load() {
        let (mut motion, _) = start();
        let _ = motion.update(Message::Load);
        let _ = motion.update(Message::Load);
        assert_eq!(
            motion
                .pending
                .iter()
                .filter(|start| **start == Start::Spinner)
                .count(),
            1
        );
    }

    #[test]
    fn the_clock_counts_ticks() {
        let (mut motion, t0) = start();
        for _ in 0..3661 {
            let _ = motion.update(Message::Tick(t0));
        }
        assert_eq!(motion.clock(), "01:01:01");
    }

    #[test]
    fn accents_parse_with_or_without_a_hash() {
        assert_eq!(parse_accent("#ff0000"), Some(Color::from_rgb8(255, 0, 0)));
        assert_eq!(parse_accent("00ff00"), Some(Color::from_rgb8(0, 255, 0)));
        assert_eq!(parse_accent("#fff"), None);
        assert_eq!(parse_accent("#gg0000"), None);
        assert_eq!(parse_accent("#ffé000"), None);
    }

    #[test]
    fn the_task_name_is_in_the_crate() {
        assert_eq!(LoadDashboard::NAME, "motion::LoadDashboard");
    }
}
