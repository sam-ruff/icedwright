//! Starting an app with the endpoint on and waiting until it listens.
//!
//! The probe writes `icedwright-remote: listening on <path>` to stderr once its socket
//! accepts, or `icedwright-remote: refused: <reason>`. The launcher reads the app's stderr on
//! a thread, so waiting for readiness is waiting for that line, and the last lines are kept
//! for error messages.

use std::collections::VecDeque;
use std::io::{BufRead, BufReader};
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError, mpsc};
use std::thread;
use std::time::Duration;

use crate::config::RemoteConfig;
use crate::error::{RemoteError, Result};

const TAIL_LINES: usize = 40;
const LISTENING: &str = "icedwright-remote: listening on ";
const REFUSED: &str = "icedwright-remote: refused: ";

/// The probe's environment variables, set on every launch.
pub(crate) const REMOTE_ENV: &str = "ICEDWRIGHT_REMOTE";
pub(crate) const EXIT_ON_BYE_ENV: &str = "ICEDWRIGHT_REMOTE_EXIT_ON_BYE";

/// The end of an app's stderr.
pub(crate) type Tail = Arc<Mutex<VecDeque<String>>>;

/// What one line of the app's stderr says about the endpoint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Readiness {
    /// It listens at this socket.
    Listening(PathBuf),
    /// It refused, and why.
    Refused(String),
}

pub(crate) fn classify(line: &str) -> Option<Readiness> {
    if let Some(path) = line.strip_prefix(LISTENING) {
        return Some(Readiness::Listening(PathBuf::from(path.trim_end())));
    }
    line.strip_prefix(REFUSED)
        .map(|reason| Readiness::Refused(reason.trim_end().to_owned()))
}

/// A launched app.
#[derive(Debug)]
pub(crate) struct Launched {
    pub child: Child,
    pub stderr: Tail,
    pub socket: PathBuf,
}

pub(crate) fn tail(stderr: &Tail) -> String {
    let lines = stderr.lock().unwrap_or_else(PoisonError::into_inner);
    lines.iter().cloned().collect::<Vec<_>>().join("\n")
}

/// A fresh socket path in `$XDG_RUNTIME_DIR/icedwright/`, a directory private to this user.
fn socket_path() -> Result<PathBuf> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let runtime = std::env::var_os("XDG_RUNTIME_DIR").ok_or_else(|| {
        RemoteError::Refused(
            "XDG_RUNTIME_DIR is not set, and the endpoint never uses /tmp; set it to a \
             directory private to this user"
                .to_owned(),
        )
    })?;
    let dir = Path::new(&runtime).join("icedwright");
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&dir)?;
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    Ok(dir.join(format!("client-{}-{n}.sock", std::process::id())))
}

/// Starts `command` with the endpoint on and waits up to the launch timeout for it to
/// listen.
pub(crate) fn spawn(mut command: Command, config: &RemoteConfig) -> Result<Launched> {
    let socket = socket_path()?;
    command
        .env(REMOTE_ENV, &socket)
        .env(EXIT_ON_BYE_ENV, "1")
        .stdin(Stdio::null())
        .stderr(Stdio::piped());
    let mut child = command.spawn()?;
    let stderr: Tail = Arc::default();
    let (ready, readiness) = mpsc::channel();
    if let Some(pipe) = child.stderr.take() {
        let lines = Arc::clone(&stderr);
        thread::Builder::new()
            .name("icedwright-remote-stderr".to_owned())
            .spawn(move || {
                read_stderr(pipe, &lines, |readiness| {
                    let _ = ready.send(readiness);
                });
            })?;
    }
    let waited = config.launch_timeout;
    let not_listening = |stderr: &Tail| RemoteError::NotListening {
        socket: socket.clone(),
        waited,
        stderr_tail: tail(stderr),
    };
    match readiness.recv_timeout(waited) {
        Ok(Readiness::Listening(path)) if path == socket => Ok(Launched {
            child,
            stderr,
            socket,
        }),
        Ok(Readiness::Listening(path)) => {
            kill(&mut child);
            Err(RemoteError::Refused(format!(
                "the app listens at {} instead of {}",
                path.display(),
                socket.display()
            )))
        }
        Ok(Readiness::Refused(_)) | Err(mpsc::RecvTimeoutError::Timeout) => {
            kill(&mut child);
            Err(not_listening(&stderr))
        }
        Err(mpsc::RecvTimeoutError::Disconnected) => {
            Err(stderr_closed(child, waited, &stderr, || {
                not_listening(&stderr)
            }))
        }
    }
}

/// An app that may still be on its way out.
pub(crate) trait Exiting {
    /// Waits up to `limit` for it to exit and gives its status, or kills it and gives
    /// `None` when it is still running then.
    fn exit_within(self, limit: Duration) -> std::io::Result<Option<ExitStatus>>;
}

impl Exiting for Child {
    fn exit_within(mut self, limit: Duration) -> std::io::Result<Option<ExitStatus>> {
        let pid = self.id();
        let (done, exited) = mpsc::channel();
        let waiter = thread::Builder::new()
            .name("icedwright-remote-wait".to_owned())
            .spawn(move || {
                let _ = done.send(self.wait());
            })?;
        match exited.recv_timeout(limit) {
            Ok(status) => Ok(Some(status?)),
            Err(_) => {
                let pid = rustix::process::Pid::from_raw(i32::try_from(pid).unwrap_or(i32::MAX));
                if let Some(pid) = pid {
                    let _ = rustix::process::kill_process(pid, rustix::process::Signal::KILL);
                }
                let _ = waiter.join();
                Ok(None)
            }
        }
    }
}

/// What a launch reports once the app closed its stderr without saying it listens. An app
/// closes stderr as it exits, before its exit status can be read, so the exit is waited
/// for, up to the launch timeout again, rather than checked once, which would call a dying
/// app one that never listened.
fn stderr_closed(
    app: impl Exiting,
    launch_timeout: Duration,
    stderr: &Tail,
    not_listening: impl FnOnce() -> RemoteError,
) -> RemoteError {
    match app.exit_within(launch_timeout) {
        Ok(Some(status)) => RemoteError::AppExited {
            status,
            stderr_tail: tail(stderr),
        },
        Ok(None) => not_listening(),
        Err(error) => RemoteError::Io(error),
    }
}

/// Keeps the tail of the app's stderr, and reports each line about the endpoint once it is
/// in the tail, so an error built from the tail always holds it.
fn read_stderr(pipe: impl std::io::Read, lines: &Tail, mut ready: impl FnMut(Readiness)) {
    for line in BufReader::new(pipe).lines() {
        let Ok(line) = line else {
            return;
        };
        let readiness = classify(&line);
        {
            let mut lines = lines.lock().unwrap_or_else(PoisonError::into_inner);
            lines.push_back(line);
            while lines.len() > TAIL_LINES {
                lines.pop_front();
            }
        }
        if let Some(readiness) = readiness {
            ready(readiness);
        }
    }
}

pub(crate) fn kill(child: &mut Child) {
    let _ = child.kill();
    let _ = child.wait();
}

/// Waits for the app to exit, for at most `limit` with nothing happening, then kills it.
pub(crate) fn wait_exit(launched: Launched, limit: Duration) -> Result<ExitStatus> {
    launched
        .child
        .exit_within(limit)?
        .ok_or(RemoteError::NoProgress {
            idle: limit,
            generation: icedwright_protocol::Generation(0),
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_probe_lines_are_recognised() {
        assert_eq!(
            classify("icedwright-remote: listening on /run/user/1/icedwright/a.sock"),
            Some(Readiness::Listening(PathBuf::from(
                "/run/user/1/icedwright/a.sock"
            )))
        );
        assert_eq!(
            classify("icedwright-remote: refused: this is a release build"),
            Some(Readiness::Refused("this is a release build".to_owned()))
        );
        assert_eq!(classify("warning: something else"), None);
    }

    #[test]
    fn stderr_keeps_only_the_tail_and_reports_readiness() {
        let mut text = String::new();
        for i in 0..50 {
            text.push_str(&format!("line {i}\n"));
        }
        text.push_str("icedwright-remote: listening on /s\n");
        let lines: Tail = Arc::default();
        let (ready, readiness) = mpsc::channel();
        read_stderr(text.as_bytes(), &lines, |r| {
            let _ = ready.send(r);
        });
        assert_eq!(
            readiness.try_recv().ok(),
            Some(Readiness::Listening("/s".into()))
        );
        let kept = lines.lock().map(|l| l.len()).unwrap_or(0);
        assert_eq!(kept, TAIL_LINES);
        assert!(tail(&lines).ends_with("listening on /s"));
    }

    /// An app that closed its stderr and exits with code 3 only once waited on, as a dying
    /// app does between closing its pipes and being reaped.
    struct StillExiting;

    impl Exiting for StillExiting {
        fn exit_within(self, limit: Duration) -> std::io::Result<Option<ExitStatus>> {
            use std::os::unix::process::ExitStatusExt as _;
            Ok((!limit.is_zero()).then(|| ExitStatus::from_raw(3 << 8)))
        }
    }

    fn not_listening() -> RemoteError {
        RemoteError::NotListening {
            socket: PathBuf::from("/s"),
            waited: Duration::from_secs(30),
            stderr_tail: String::new(),
        }
    }

    fn tail_of(text: &str) -> Tail {
        Arc::new(Mutex::new(text.lines().map(str::to_owned).collect()))
    }

    #[test]
    fn an_app_that_dies_at_boot_is_reported_as_exited_even_before_it_is_reaped() {
        let error = stderr_closed(
            StillExiting,
            Duration::from_secs(30),
            &tail_of("thread 'main' panicked: no display"),
            not_listening,
        );
        let RemoteError::AppExited {
            status,
            stderr_tail,
        } = error
        else {
            panic!("expected AppExited, got {error:?}");
        };
        assert_eq!(status.code(), Some(3));
        assert_eq!(stderr_tail, "thread 'main' panicked: no display");
    }

    #[test]
    fn a_real_app_that_exits_at_boot_is_reported_as_exited() -> std::io::Result<()> {
        let mut command = Command::new("sh");
        command
            .args(["-c", "echo 'no display' >&2; exit 3"])
            .stderr(Stdio::piped());
        let mut child = command.spawn()?;
        let lines: Tail = Arc::default();
        if let Some(pipe) = child.stderr.take() {
            read_stderr(pipe, &lines, |_| {});
        }
        let error = stderr_closed(child, Duration::from_secs(30), &lines, not_listening);
        assert!(
            matches!(&error, RemoteError::AppExited { status, stderr_tail }
                if status.code() == Some(3) && stderr_tail == "no display"),
            "{error:?}"
        );
        Ok(())
    }

    #[test]
    fn an_app_that_closes_stderr_and_keeps_running_never_listened_and_is_killed()
    -> std::io::Result<()> {
        let mut command = Command::new("sh");
        command
            .args(["-c", "exec 2>&-; exec cat"])
            .stdin(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = command.spawn()?;
        // Held open so `cat` never sees the end of its input.
        let _stdin = child.stdin.take();
        let lines: Tail = Arc::default();
        if let Some(pipe) = child.stderr.take() {
            read_stderr(pipe, &lines, |_| {});
        }
        let error = stderr_closed(child, Duration::from_millis(50), &lines, not_listening);
        assert!(
            matches!(error, RemoteError::NotListening { .. }),
            "{error:?}"
        );
        Ok(())
    }

    #[test]
    fn the_tail_holds_the_refusal_before_it_is_reported() {
        let lines: Tail = Arc::default();
        let held = Arc::clone(&lines);
        let mut tails = Vec::new();
        read_stderr(
            "starting\nicedwright-remote: refused: this is a release build\n".as_bytes(),
            &lines,
            |_| tails.push(tail(&held)),
        );
        assert_eq!(
            tails,
            ["starting\nicedwright-remote: refused: this is a release build"]
        );
    }
}
