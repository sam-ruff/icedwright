//! An app with planted leaks of real time and real threads.
//!
//! It is built on iced's `smol` executor, so a harness that needs tokio's paused clock
//! refuses it, and with the `tokio` feature it shows the other leaks: values fed from a
//! thread the harness does not own, tooltips that open after 500 ms of real time, and an
//! `update` that blocks on a channel.

use std::fmt;
use std::sync::mpsc;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use iced::futures::channel::mpsc::UnboundedReceiver;
use iced::widget::{button, column, container, row, space, text, tooltip};
use iced::{Center, Element, Task};
use icedwright_probe::{Messages, role, semantic};

/// How long every tooltip waits before it opens, on the real clock.
pub const TOOLTIP_DELAY: Duration = Duration::from_millis(500);

/// Rows in the list at boot.
pub const ROWS: u32 = 5;

/// The ticks a thread sends, and the channel `update` blocks on.
#[derive(Debug)]
pub struct Feeds {
    /// Values from a thread the harness does not own.
    pub ticks: UnboundedReceiver<u64>,
    /// What [`Message::Block`] waits on.
    pub gate: mpsc::Receiver<()>,
}

/// Everything the app reacts to.
#[derive(Debug, Clone, Messages)]
pub enum Message {
    /// A value from the ticker thread.
    Tick(u64),
    /// The button inside the 500 ms tooltip.
    Help,
    /// Deletes a row.
    Delete(u32),
    /// Adds or removes a spacer above the list, moving every row.
    Nudge,
    /// Blocks `update` until the gate receives a value or closes.
    Block,
}

/// The app's state.
pub struct Leaky {
    gate: Option<mpsc::Receiver<()>>,
    ticks: u32,
    last_tick: Option<u64>,
    helped: u32,
    rows: Vec<u32>,
    nudged: bool,
    unblocked: u32,
}

impl fmt::Debug for Leaky {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Leaky")
            .field("ticks", &self.ticks)
            .field("last_tick", &self.last_tick)
            .field("helped", &self.helped)
            .field("rows", &self.rows)
            .field("nudged", &self.nudged)
            .field("unblocked", &self.unblocked)
            .finish_non_exhaustive()
    }
}

impl Leaky {
    /// The app over `gate`, with no ticks yet.
    #[must_use]
    pub fn new(gate: Option<mpsc::Receiver<()>>) -> Self {
        Self {
            gate,
            ticks: 0,
            last_tick: None,
            helped: 0,
            rows: (1..=ROWS).collect(),
            nudged: false,
            unblocked: 0,
        }
    }

    /// How many ticks have arrived.
    #[must_use]
    pub fn ticks(&self) -> u32 {
        self.ticks
    }

    /// The last tick's value.
    #[must_use]
    pub fn last_tick(&self) -> Option<u64> {
        self.last_tick
    }

    /// How often the tooltip's button was pressed.
    #[must_use]
    pub fn helped(&self) -> u32 {
        self.helped
    }

    /// The rows left, by number.
    #[must_use]
    pub fn rows(&self) -> &[u32] {
        &self.rows
    }

    /// Whether the spacer is above the list.
    #[must_use]
    pub fn nudged(&self) -> bool {
        self.nudged
    }

    /// How many blocking updates have returned.
    #[must_use]
    pub fn unblocked(&self) -> u32 {
        self.unblocked
    }

    /// Applies one message.
    pub fn update(&mut self, message: Message) {
        match message {
            Message::Tick(value) => {
                self.ticks += 1;
                self.last_tick = Some(value);
            }
            Message::Help => self.helped += 1,
            Message::Delete(number) => self.rows.retain(|row| *row != number),
            Message::Nudge => self.nudged = !self.nudged,
            Message::Block => {
                if let Some(gate) = &self.gate {
                    // Planted: a blocking wait inside `update` stops the whole event loop.
                    let _ = gate.recv();
                }
                self.unblocked += 1;
            }
        }
    }

    /// Draws the ticker, the tooltip, the list and the buttons that nudge and block.
    pub fn view(&self) -> Element<'_, Message> {
        let ticker = text(match self.last_tick {
            Some(value) => format!("Ticks: {} (last {value})", self.ticks),
            None => "Ticks: 0".to_owned(),
        });

        // --8<-- [start:help-tooltip]
        let help = tooltip(
            semantic(button("Help").on_press(Message::Help))
                .role(role::Button)
                .name("Help")
                .tooltip("Help opens after 500 ms"),
            container(text("Help opens after 500 ms"))
                .padding(6)
                .style(container::rounded_box),
            tooltip::Position::Bottom,
        )
        .delay(TOOLTIP_DELAY);
        // --8<-- [end:help-tooltip]

        let count = u32::try_from(self.rows.len()).unwrap_or(u32::MAX);
        let rows = self.rows.iter().zip(1..).map(|(number, index)| {
            let delete = tooltip(
                semantic(button("Delete").on_press(Message::Delete(*number)))
                    .role(role::Button)
                    .name("Delete")
                    .tooltip(format!("Deletes row {number}")),
                container(text(format!("Deletes row {number}")))
                    .padding(6)
                    .style(container::rounded_box),
                tooltip::Position::Right,
            )
            .delay(TOOLTIP_DELAY);
            semantic(
                row![text(format!("Row {number}")), delete]
                    .spacing(12)
                    .align_y(Center),
            )
            .role(role::ListItem)
            .name(format!("Row {number}"))
            .position(index, count)
            .into()
        });

        let spacer: Element<'_, Message> = if self.nudged {
            space().height(40).into()
        } else {
            space().height(0).into()
        };

        column![
            ticker,
            help,
            spacer,
            semantic(column(rows).spacing(8))
                .role(role::List)
                .name("Rows"),
            row![
                semantic(button("Nudge").on_press(Message::Nudge))
                    .role(role::Button)
                    .name("Nudge"),
                semantic(button("Block").on_press(Message::Block))
                    .role(role::Button)
                    .name("Block"),
            ]
            .spacing(8),
        ]
        .spacing(12)
        .padding(16)
        .into()
    }
}

type Shared<T> = Arc<Mutex<Option<T>>>;

fn take<T>(shared: &Shared<T>) -> Option<T> {
    shared.lock().unwrap_or_else(PoisonError::into_inner).take()
}

/// The app as a program over `feeds`. Ticks start arriving at boot.
pub fn program(
    feeds: Feeds,
) -> iced::Application<impl iced::Program<State = Leaky, Message = Message, Theme = iced::Theme>> {
    let ticks: Shared<UnboundedReceiver<u64>> = Arc::new(Mutex::new(Some(feeds.ticks)));
    let gate: Shared<mpsc::Receiver<()>> = Arc::new(Mutex::new(Some(feeds.gate)));
    iced::application(
        move || {
            let state = Leaky::new(take(&gate));
            let feed = match take(&ticks) {
                Some(ticks) => Task::run(ticks, Message::Tick),
                None => Task::none(),
            };
            (state, feed)
        },
        Leaky::update,
        Leaky::view,
    )
    .title("Leaky")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ticks_count_and_keep_the_last_value() {
        let mut app = Leaky::new(None);
        app.update(Message::Tick(7));
        app.update(Message::Tick(9));
        assert_eq!(app.ticks(), 2);
        assert_eq!(app.last_tick(), Some(9));
    }

    #[test]
    fn deleting_a_row_moves_the_next_one_up() {
        let mut app = Leaky::new(None);
        app.update(Message::Delete(2));
        assert_eq!(app.rows(), [1, 3, 4, 5]);
    }

    #[test]
    fn nudge_toggles_the_spacer() {
        let mut app = Leaky::new(None);
        app.update(Message::Nudge);
        assert!(app.nudged());
        app.update(Message::Nudge);
        assert!(!app.nudged());
    }

    #[test]
    fn block_returns_once_the_gate_has_a_value() {
        let (sender, gate) = mpsc::channel();
        sender.send(()).unwrap();
        let mut app = Leaky::new(Some(gate));
        app.update(Message::Block);
        assert_eq!(app.unblocked(), 1);
    }

    #[test]
    fn block_returns_when_the_gate_closes() {
        let (sender, gate) = mpsc::channel::<()>();
        drop(sender);
        let mut app = Leaky::new(Some(gate));
        app.update(Message::Block);
        assert_eq!(app.unblocked(), 1);
    }

    #[test]
    fn help_counts_presses() {
        let mut app = Leaky::new(None);
        app.update(Message::Help);
        assert_eq!(app.helped(), 1);
    }

    #[test]
    fn a_shared_value_is_taken_once() {
        let shared: Shared<u8> = Arc::new(Mutex::new(Some(1)));
        assert_eq!(take(&shared), Some(1));
        assert_eq!(take(&shared), None);
    }
}
