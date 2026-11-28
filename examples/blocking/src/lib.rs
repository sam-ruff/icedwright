//! One message that starts two `spawn_blocking` reads of different sizes and one `tokio::fs`
//! read, and shows each result in the order it arrives.

use std::fmt;
use std::io;
use std::path::{Path, PathBuf};

use iced::widget::{button, column, text};
use iced::{Element, Task};
use icedwright_probe::{Messages, role, semantic};

/// Which read a result came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Source {
    /// The large file, read on the blocking pool.
    Large,
    /// The small file, read on the blocking pool.
    Small,
    /// The third file, read with `tokio::fs`.
    Async,
}

impl Source {
    /// Every source, in the order they are started.
    pub const ALL: [Source; 3] = [Source::Large, Source::Small, Source::Async];

    /// The file this source reads, inside the data directory.
    #[must_use]
    pub const fn file_name(self) -> &'static str {
        match self {
            Source::Large => "large.bin",
            Source::Small => "small.bin",
            Source::Async => "async.bin",
        }
    }

    /// How many bytes [`seed`] writes for this source.
    #[must_use]
    pub const fn seeded_len(self) -> usize {
        match self {
            Source::Large => 4 * 1024 * 1024,
            Source::Small => 16,
            Source::Async => 1024,
        }
    }
}

impl fmt::Display for Source {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Source::Large => "Large read",
            Source::Small => "Small read",
            Source::Async => "Async read",
        })
    }
}

/// One finished read: how many bytes, or why it failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Read {
    /// Which read it was.
    pub source: Source,
    /// The byte count, or the error's text.
    pub result: Result<usize, String>,
}

impl fmt::Display for Read {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.result {
            Ok(bytes) => write!(f, "{}: {bytes} bytes", self.source),
            Err(error) => write!(f, "{}: failed, {error}", self.source),
        }
    }
}

/// Everything the app reacts to.
#[derive(Debug, Clone, Messages)]
pub enum Message {
    /// Starts all three reads.
    Start,
    /// One read finished.
    Finished(Read),
}

/// The app's state.
#[derive(Debug)]
pub struct Blocking {
    dir: PathBuf,
    arrived: Vec<Read>,
    running: usize,
}

impl Blocking {
    /// The app reading from `dir`.
    #[must_use]
    pub fn new(dir: PathBuf) -> Self {
        Self {
            dir,
            arrived: Vec::new(),
            running: 0,
        }
    }

    /// The reads that have finished, in the order they arrived.
    #[must_use]
    pub fn arrived(&self) -> &[Read] {
        &self.arrived
    }

    /// How many reads are still running.
    #[must_use]
    pub fn running(&self) -> usize {
        self.running
    }

    /// Applies one message.
    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Start => {
                if self.running > 0 {
                    return Task::none();
                }
                self.arrived.clear();
                self.running = Source::ALL.len();
                Task::batch(Source::ALL.map(|source| {
                    let path = self.dir.join(source.file_name());
                    Task::perform(read(source, path), Message::Finished)
                }))
            }
            Message::Finished(read) => {
                self.running = self.running.saturating_sub(1);
                self.arrived.push(read);
                Task::none()
            }
        }
    }

    /// Draws the Start button and the results.
    pub fn view(&self) -> Element<'_, Message> {
        let start = button("Start").on_press_maybe((self.running == 0).then_some(Message::Start));
        let results = self
            .arrived
            .iter()
            .map(|read| semantic(text(read.to_string())).role(role::Text).into());
        column![
            semantic(start)
                .role(role::Button)
                .name("Start")
                .disabled(self.running > 0)
                .busy(self.running > 0),
            semantic(column(results).spacing(4))
                .role(role::List)
                .name("Results"),
        ]
        .spacing(12)
        .padding(16)
        .into()
    }
}

/// Reads `path` the way `source` does: on the blocking pool, or through `tokio::fs`.
pub async fn read(source: Source, path: PathBuf) -> Read {
    let result = match source {
        Source::Large | Source::Small => {
            match tokio::task::spawn_blocking(move || std::fs::read(path)).await {
                Ok(bytes) => bytes
                    .map(|bytes| bytes.len())
                    .map_err(|error| error.to_string()),
                Err(error) => Err(error.to_string()),
            }
        }
        Source::Async => tokio::fs::read(path)
            .await
            .map(|bytes| bytes.len())
            .map_err(|error| error.to_string()),
    };
    Read { source, result }
}

/// Writes the three files the app reads into `dir`.
///
/// # Errors
///
/// When a file cannot be written.
pub fn seed(dir: &Path) -> io::Result<()> {
    for source in Source::ALL {
        std::fs::write(
            dir.join(source.file_name()),
            vec![b'x'; source.seeded_len()],
        )?;
    }
    Ok(())
}

/// The app as a program reading from `dir`.
pub fn program(
    dir: PathBuf,
) -> iced::Application<impl iced::Program<State = Blocking, Message = Message, Theme = iced::Theme>>
{
    iced::application(
        move || Blocking::new(dir.clone()),
        Blocking::update,
        Blocking::view,
    )
    .title("Blocking")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn runtime() -> tokio::runtime::Runtime {
        tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap()
    }

    #[test]
    fn start_runs_three_reads_and_clears_old_results() {
        let mut app = Blocking::new(PathBuf::from("unused"));
        let _ = app.update(Message::Finished(Read {
            source: Source::Small,
            result: Ok(1),
        }));
        let _ = app.update(Message::Start);
        assert_eq!(app.running(), 3);
        assert!(app.arrived().is_empty());
    }

    #[test]
    fn start_while_running_does_nothing() {
        let mut app = Blocking::new(PathBuf::from("unused"));
        let _ = app.update(Message::Start);
        let _ = app.update(Message::Finished(Read {
            source: Source::Small,
            result: Ok(16),
        }));
        let _ = app.update(Message::Start);
        assert_eq!(app.running(), 2);
        assert_eq!(app.arrived().len(), 1);
    }

    #[test]
    fn results_keep_their_arrival_order() {
        let mut app = Blocking::new(PathBuf::from("unused"));
        let _ = app.update(Message::Start);
        for source in [Source::Async, Source::Large, Source::Small] {
            let _ = app.update(Message::Finished(Read {
                source,
                result: Ok(0),
            }));
        }
        let order: Vec<_> = app.arrived().iter().map(|read| read.source).collect();
        assert_eq!(order, [Source::Async, Source::Large, Source::Small]);
        assert_eq!(app.running(), 0);
    }

    #[test]
    fn each_read_counts_the_seeded_bytes() {
        let dir = tempfile::tempdir().unwrap();
        seed(dir.path()).unwrap();
        let runtime = runtime();
        for source in Source::ALL {
            let read = runtime.block_on(read(source, dir.path().join(source.file_name())));
            assert_eq!(read.result, Ok(source.seeded_len()));
        }
    }

    #[test]
    fn a_missing_file_is_reported_as_failed() {
        let dir = tempfile::tempdir().unwrap();
        let read = runtime().block_on(read(Source::Async, dir.path().join("absent")));
        assert!(read.result.is_err());
        assert!(read.to_string().starts_with("Async read: failed"));
    }

    #[test]
    fn a_read_shows_its_byte_count() {
        let read = Read {
            source: Source::Large,
            result: Ok(42),
        };
        assert_eq!(read.to_string(), "Large read: 42 bytes");
    }
}
