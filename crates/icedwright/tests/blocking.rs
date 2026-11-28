//! Blocking work: two `spawn_blocking` reads and a `tokio::fs` read are all done when `settle`
//! returns, in spawn order, in every fresh harness; a blocking job that never finishes is
//! reported as a hang instead of stalling the run.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use iced::widget::text;
use iced::{Element, Task};
use icedwright::prelude::*;
use icedwright::{HangCause, HarnessError, RealClock};

#[derive(Debug, Clone, PartialEq)]
enum Message {
    Read(String),
}

#[derive(Debug, Default)]
struct Reader {
    reads: Vec<String>,
}

fn read_blocking(path: PathBuf) -> Task<Message> {
    Task::perform(
        async move {
            tokio::task::spawn_blocking(move || std::fs::read_to_string(path))
                .await
                .map_or_else(|e| e.to_string(), |r| r.unwrap_or_else(|e| e.to_string()))
        },
        Message::Read,
    )
}

fn read_async(path: PathBuf) -> Task<Message> {
    Task::perform(
        async move {
            tokio::fs::read_to_string(path)
                .await
                .unwrap_or_else(|e| e.to_string())
        },
        Message::Read,
    )
}

fn update(reader: &mut Reader, Message::Read(text): Message) {
    reader.reads.push(text);
}

fn view(reader: &Reader) -> Element<'_, Message> {
    text(reader.reads.join(",")).into()
}

fn dir(test: &str) -> std::io::Result<PathBuf> {
    let dir =
        std::env::temp_dir().join(format!("icedwright-blocking-{}-{test}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    for name in ["one", "two", "three"] {
        std::fs::write(dir.join(name), name)?;
    }
    Ok(dir)
}

fn harness(
    dir: &Path,
) -> icedwright::Result<Harness<impl TestProgram<State = Reader, Message = Message>>> {
    let (one, two, three) = (dir.join("one"), dir.join("two"), dir.join("three"));
    let boot = move || {
        let task = Task::batch([
            read_blocking(one.clone()),
            read_blocking(two.clone()),
            read_async(three.clone()),
        ]);
        (Reader::default(), task)
    };
    Harness::new(iced::application(boot, update, view))
}

#[test]
fn every_read_is_done_when_settle_returns() -> icedwright::Result {
    let dir = dir("done")?;
    let h = harness(&dir)?;
    assert_eq!(h.state().reads.len(), 3);
    assert_eq!(format!("{:?}", h.now()), "@+0.000s");
    Ok(())
}

#[test]
fn twenty_fresh_harnesses_read_in_spawn_order() -> icedwright::Result {
    let dir = dir("order")?;
    for _ in 0..20 {
        let h = harness(&dir)?;
        assert_eq!(h.state().reads, vec!["one", "two", "three"]);
    }
    Ok(())
}

/// A real clock that moves a minute every time it is read, so the hang window passes after a
/// few looks whatever the machine's speed.
struct Racing {
    start: Instant,
    reads: AtomicU64,
}

impl RealClock for Racing {
    fn now(&self) -> Instant {
        let reads = self.reads.fetch_add(1, Ordering::SeqCst);
        self.start + Duration::from_secs(60) * u32::try_from(reads).unwrap_or(u32::MAX)
    }
}

#[derive(Debug, Default)]
struct Watcher {
    reads: Vec<String>,
    beside_a_job: u32,
}

fn watch(watcher: &Watcher) -> Element<'_, Message> {
    text(watcher.reads.join(",")).into()
}

/// A second job queued behind a first runs on the same thread; `update` sees the first
/// job's result only once the second has finished too.
#[test]
fn a_job_queued_behind_another_never_runs_beside_update() -> icedwright::Result {
    let running = Arc::new(AtomicBool::new(false));
    let seen = running.clone();
    let boot = move || {
        let running = running.clone();
        let first = Task::perform(
            async {
                tokio::task::spawn_blocking(|| "first".to_owned())
                    .await
                    .unwrap_or_default()
            },
            Message::Read,
        );
        let second = Task::perform(
            async move {
                tokio::task::spawn_blocking(move || {
                    running.store(true, Ordering::SeqCst);
                    let (started, release) = std::sync::mpsc::channel::<()>();
                    let helper = std::thread::spawn(move || started.send(()).is_ok());
                    let _ = release.recv();
                    let _ = helper.join();
                    running.store(false, Ordering::SeqCst);
                    "second".to_owned()
                })
                .await
                .unwrap_or_default()
            },
            Message::Read,
        );
        (Watcher::default(), Task::batch([first, second]))
    };
    let update = move |watcher: &mut Watcher, Message::Read(text): Message| {
        if seen.load(Ordering::SeqCst) {
            watcher.beside_a_job += 1;
        }
        watcher.reads.push(text);
    };
    for _ in 0..20 {
        let h = Harness::new(iced::application(boot.clone(), update.clone(), watch))?;
        assert_eq!(h.state().reads.len(), 2);
        assert_eq!(h.state().beside_a_job, 0);
    }
    Ok(())
}

/// A boot that fails part way leaves a blocking job running; dropping the harness waits for
/// it, so it never runs on into the next test.
#[test]
fn dropping_a_harness_waits_for_its_blocking_work() {
    let done = Arc::new(AtomicBool::new(false));
    let finished = done.clone();
    let boot = move || {
        let done = done.clone();
        let job = Task::perform(
            async move {
                tokio::task::spawn_blocking(move || {
                    let (started, release) = std::sync::mpsc::channel::<()>();
                    let helper = std::thread::spawn(move || started.send(()).is_ok());
                    let _ = release.recv();
                    let _ = helper.join();
                    done.store(true, Ordering::SeqCst);
                    "written".to_owned()
                })
                .await
                .unwrap_or_default()
            },
            Message::Read,
        );
        let fails = Task::perform(async { panic!("boot fails") }, Message::Read);
        (Reader::default(), Task::batch([job, fails]))
    };
    let error = Harness::new(iced::application(boot, update, view)).expect_err("a task panics");
    assert!(
        matches!(
            error,
            icedwright::Error::Harness(HarnessError::TaskPanicked { .. })
        ),
        "{error:?}"
    );
    assert!(finished.load(Ordering::SeqCst));
}

#[test]
fn a_blocking_job_waiting_on_a_later_one_is_a_hang_naming_spawn_blocking() {
    let (sender, receiver) = std::sync::mpsc::channel::<String>();
    let receiver = Arc::new(std::sync::Mutex::new(Some(receiver)));
    let boot = move || {
        let receiver = receiver.clone();
        let waits = Task::perform(
            async move {
                let receiver = receiver.lock().ok().and_then(|mut r| r.take());
                tokio::task::spawn_blocking(move || {
                    receiver.and_then(|r| r.recv().ok()).unwrap_or_default()
                })
                .await
                .unwrap_or_default()
            },
            Message::Read,
        );
        let sender = sender.clone();
        let feeds = Task::perform(
            async move {
                tokio::task::spawn_blocking(move || {
                    let _ = sender.send("fed".to_owned());
                    "sent".to_owned()
                })
                .await
                .unwrap_or_default()
            },
            Message::Read,
        );
        (Reader::default(), Task::batch([waits, feeds]))
    };
    let clock = Arc::new(Racing {
        start: icedwright::SystemClock.now(),
        reads: AtomicU64::new(0),
    });
    let error = Harness::builder(iced::application(boot, update, view))
        .real_clock(clock)
        .build()
        .expect_err("the boot never settles");
    assert!(
        matches!(
            error,
            icedwright::Error::Harness(HarnessError::Hung {
                cause: HangCause::BlockingWork { .. },
                ..
            })
        ),
        "{error:?}"
    );
    assert!(error.to_string().contains("spawn_blocking"), "{error}");
}
