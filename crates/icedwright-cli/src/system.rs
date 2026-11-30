//! The file system, child processes, the terminal and the environment, each behind a trait so
//! the commands are tested without touching any of them.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::SystemTime;

/// The files the commands read and write.
#[cfg_attr(test, mockall::automock)]
pub trait Fs {
    /// Whether a file exists at `path`.
    fn is_file(&self, path: &Path) -> bool;
    /// The file's text.
    fn read_to_string(&self, path: &Path) -> io::Result<String>;
    /// Writes `contents`, creating parent directories.
    fn write(&self, path: &Path, contents: &str) -> io::Result<()>;
    /// Every file under `dir` with this extension, sorted; empty when `dir` does not exist.
    fn files_under(&self, dir: &Path, extension: &str) -> io::Result<Vec<PathBuf>>;
    /// The file's bytes.
    fn read(&self, path: &Path) -> io::Result<Vec<u8>>;
    /// Writes `contents` as they are, creating parent directories.
    fn write_bytes(&self, path: &Path, contents: &[u8]) -> io::Result<()>;
    /// When the file was last written.
    fn modified(&self, path: &Path) -> io::Result<SystemTime>;
}

/// Starts other programs.
#[cfg_attr(test, mockall::automock)]
pub trait Launcher {
    /// Runs `program` with `args` to completion and returns its exit code.
    fn run(&self, program: &Path, args: &[OsString]) -> io::Result<i32>;
}

/// What a cargo command run to completion printed, and how it exited.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Captured {
    /// The exit code; 1 when a signal ended it.
    pub code: i32,
    /// Standard output.
    pub stdout: Vec<u8>,
    /// Standard error.
    pub stderr: String,
}

/// Takes the lines a running command prints, as they come.
pub trait Lines {
    /// One line, without its line ending.
    fn line(&mut self, text: &str);
}

/// Runs cargo in the current directory.
#[cfg_attr(test, mockall::automock)]
pub trait Cargo {
    /// Runs cargo with `args` to completion and keeps what it printed.
    fn output(&self, args: &[String]) -> io::Result<Captured>;
    /// Runs cargo with `env` and `args`, handing each line it prints on stdout or stderr to
    /// `lines` as it comes, and returns its exit code.
    fn stream(
        &self,
        env: &[(String, String)],
        args: &[String],
        lines: &mut dyn Lines,
    ) -> io::Result<i32>;
}

/// The person at the terminal.
#[cfg_attr(test, mockall::automock)]
pub trait Terminal {
    /// Prints text as it is.
    fn print(&mut self, text: &str);
    /// One line of input without its line ending, `None` at the end of input.
    fn read_line(&mut self) -> io::Result<Option<String>>;
}

/// The environment, read once at start.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Env {
    vars: BTreeMap<String, String>,
}

impl Env {
    /// The process environment.
    #[must_use]
    pub fn current() -> Self {
        Self::from_vars(std::env::vars())
    }

    /// An environment from name and value pairs.
    #[must_use]
    pub fn from_vars(vars: impl IntoIterator<Item = (String, String)>) -> Self {
        Self {
            vars: vars.into_iter().collect(),
        }
    }

    /// A variable's value, `None` when unset or empty.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<&str> {
        self.vars
            .get(name)
            .map(String::as_str)
            .filter(|value| !value.is_empty())
    }

    /// Whether `CI` is set, which refuses accepting baselines.
    #[must_use]
    pub fn ci(&self) -> bool {
        self.get("CI").is_some_and(|value| value != "false")
    }

    /// Where icedwright writes: `ICEDWRIGHT_OUT_DIR`, else `icedwright` under
    /// [`Env::target_dir`].
    #[must_use]
    pub fn out_dir(&self, cargo: &dyn Cargo) -> PathBuf {
        if let Some(dir) = self.get("ICEDWRIGHT_OUT_DIR") {
            return PathBuf::from(dir);
        }
        self.target_dir(cargo).join("icedwright")
    }

    /// The workspace's target directory: `CARGO_TARGET_DIR`, else the one `cargo metadata`
    /// reports, which follows `build.target-dir`, else `target`.
    #[must_use]
    pub fn target_dir(&self, cargo: &dyn Cargo) -> PathBuf {
        if let Some(dir) = self.get("CARGO_TARGET_DIR") {
            return PathBuf::from(dir);
        }
        metadata_target_dir(cargo).unwrap_or_else(|| PathBuf::from("target"))
    }

    /// Where test runs write traces: `ICEDWRIGHT_TRACE_DIR`, else `traces` under
    /// [`Env::out_dir`].
    #[must_use]
    pub fn traces_dir(&self, cargo: &dyn Cargo) -> PathBuf {
        match self.get("ICEDWRIGHT_TRACE_DIR") {
            Some(dir) => PathBuf::from(dir),
            None => self.out_dir(cargo).join("traces"),
        }
    }

    /// The studio binary: `ICEDWRIGHT_STUDIO`, else `icedwright-studio` from `PATH`.
    #[must_use]
    pub fn studio(&self) -> PathBuf {
        PathBuf::from(self.get("ICEDWRIGHT_STUDIO").unwrap_or("icedwright-studio"))
    }
}

#[derive(serde::Deserialize)]
struct Metadata {
    target_directory: PathBuf,
}

/// The target directory `cargo metadata` reports, `None` when cargo cannot say, such as
/// outside a workspace.
fn metadata_target_dir(cargo: &dyn Cargo) -> Option<PathBuf> {
    let args = ["metadata", "--format-version", "1", "--no-deps"].map(str::to_owned);
    let output = cargo.output(&args).ok().filter(|output| output.code == 0)?;
    let metadata: Metadata = serde_json::from_slice(&output.stdout).ok()?;
    Some(metadata.target_directory)
}

/// The real file system.
#[derive(Debug, Clone, Copy, Default)]
pub struct RealFs;

impl Fs for RealFs {
    fn is_file(&self, path: &Path) -> bool {
        path.is_file()
    }

    fn read_to_string(&self, path: &Path) -> io::Result<String> {
        std::fs::read_to_string(path)
    }

    fn write(&self, path: &Path, contents: &str) -> io::Result<()> {
        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, contents)
    }

    fn files_under(&self, dir: &Path, extension: &str) -> io::Result<Vec<PathBuf>> {
        let mut found = Vec::new();
        if !dir.is_dir() {
            return Ok(found);
        }
        let mut dirs = vec![dir.to_path_buf()];
        while let Some(dir) = dirs.pop() {
            for entry in std::fs::read_dir(&dir)? {
                let path = entry?.path();
                if path.is_dir() {
                    dirs.push(path);
                } else if path.extension().is_some_and(|e| e == extension) {
                    found.push(path);
                }
            }
        }
        found.sort();
        Ok(found)
    }

    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        std::fs::read(path)
    }

    fn write_bytes(&self, path: &Path, contents: &[u8]) -> io::Result<()> {
        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, contents)
    }

    fn modified(&self, path: &Path) -> io::Result<SystemTime> {
        std::fs::metadata(path)?.modified()
    }
}

/// Runs the `cargo` on `PATH`, or `CARGO` when cargo started this program.
#[derive(Debug, Clone, Default)]
pub struct ProcessCargo {
    program: PathBuf,
}

impl ProcessCargo {
    /// Cargo from `env`.
    #[must_use]
    pub fn new(env: &Env) -> Self {
        Self {
            program: PathBuf::from(env.get("CARGO").unwrap_or("cargo")),
        }
    }

    fn command(&self) -> Command {
        let mut command = Command::new(&self.program);
        command.stdin(Stdio::null());
        command
    }
}

impl Cargo for ProcessCargo {
    fn output(&self, args: &[String]) -> io::Result<Captured> {
        let output = self.command().args(args).output()?;
        Ok(Captured {
            code: output.status.code().unwrap_or(1),
            stdout: output.stdout,
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        })
    }

    fn stream(
        &self,
        env: &[(String, String)],
        args: &[String],
        lines: &mut dyn Lines,
    ) -> io::Result<i32> {
        let mut child = self
            .command()
            .envs(env.iter().map(|(k, v)| (k, v)))
            .args(args)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        let (sender, receiver) = mpsc::channel::<String>();
        let mut readers = Vec::new();
        let stdout = child
            .stdout
            .take()
            .map(|s| Box::new(s) as Box<dyn Read + Send>);
        let stderr = child
            .stderr
            .take()
            .map(|s| Box::new(s) as Box<dyn Read + Send>);
        for pipe in [stdout, stderr].into_iter().flatten() {
            let sender = sender.clone();
            readers.push(std::thread::spawn(move || {
                for text in BufReader::new(pipe).lines().map_while(Result::ok) {
                    if sender.send(text).is_err() {
                        break;
                    }
                }
            }));
        }
        drop(sender);
        for text in receiver {
            lines.line(&text);
        }
        for reader in readers {
            let _ = reader.join();
        }
        Ok(child.wait()?.code().unwrap_or(1))
    }
}

/// Runs programs as child processes that share this terminal.
#[derive(Debug, Clone, Copy, Default)]
pub struct ProcessLauncher;

impl Launcher for ProcessLauncher {
    fn run(&self, program: &Path, args: &[OsString]) -> io::Result<i32> {
        let status = Command::new(program).args(args).status()?;
        Ok(status.code().unwrap_or(1))
    }
}

/// Standard input and output.
#[derive(Debug, Default)]
pub struct StdTerminal;

impl Terminal for StdTerminal {
    fn print(&mut self, text: &str) {
        let mut out = io::stdout().lock();
        let _ = out.write_all(text.as_bytes());
        let _ = out.flush();
    }

    fn read_line(&mut self) -> io::Result<Option<String>> {
        let mut line = String::new();
        if io::stdin().lock().read_line(&mut line)? == 0 {
            return Ok(None);
        }
        Ok(Some(line.trim_end_matches(['\r', '\n']).to_owned()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env(vars: &[(&str, &str)]) -> Env {
        Env::from_vars(vars.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())))
    }

    /// Cargo that answers `cargo metadata` with `reply` and is asked nothing else.
    fn cargo(reply: io::Result<Captured>) -> MockCargo {
        let mut cargo = MockCargo::new();
        let reply = std::sync::Mutex::new(Some(reply));
        cargo
            .expect_output()
            .withf(|args| args == ["metadata", "--format-version", "1", "--no-deps"])
            .returning(move |_| {
                reply
                    .lock()
                    .ok()
                    .and_then(|mut reply| reply.take())
                    .unwrap_or_else(|| Err(io::ErrorKind::Other.into()))
            });
        cargo
    }

    fn metadata(stdout: &str) -> io::Result<Captured> {
        Ok(Captured {
            code: 0,
            stdout: stdout.as_bytes().to_vec(),
            stderr: String::new(),
        })
    }

    fn unused_cargo() -> MockCargo {
        let mut cargo = MockCargo::new();
        cargo.expect_output().never();
        cargo
    }

    #[test]
    fn the_out_dir_follows_the_documented_order() {
        assert_eq!(
            env(&[("CARGO_TARGET_DIR", "/build")]).out_dir(&unused_cargo()),
            PathBuf::from("/build/icedwright")
        );
        assert_eq!(
            env(&[
                ("CARGO_TARGET_DIR", "/build"),
                ("ICEDWRIGHT_OUT_DIR", "/out")
            ])
            .out_dir(&unused_cargo()),
            PathBuf::from("/out")
        );
        assert_eq!(
            env(&[("ICEDWRIGHT_OUT_DIR", "")])
                .out_dir(&cargo(metadata(r#"{"target_directory":"/ws/out"}"#))),
            PathBuf::from("/ws/out/icedwright")
        );
    }

    #[test]
    fn the_target_dir_falls_back_to_target_when_cargo_cannot_say() {
        let answers = [
            Err(io::ErrorKind::NotFound.into()),
            Ok(Captured {
                code: 101,
                stdout: Vec::new(),
                stderr: "could not find `Cargo.toml`".to_owned(),
            }),
            metadata("not json"),
            metadata(r#"{"packages":[]}"#),
        ];
        for answer in answers {
            assert_eq!(env(&[]).target_dir(&cargo(answer)), PathBuf::from("target"));
        }
    }

    #[test]
    fn traces_go_where_the_harness_writes_them() {
        assert_eq!(
            env(&[]).traces_dir(&cargo(metadata(r#"{"target_directory":"/ws/out"}"#))),
            PathBuf::from("/ws/out/icedwright/traces")
        );
        assert_eq!(
            env(&[("ICEDWRIGHT_OUT_DIR", "/out")]).traces_dir(&unused_cargo()),
            PathBuf::from("/out/traces")
        );
        assert_eq!(
            env(&[
                ("ICEDWRIGHT_OUT_DIR", "/out"),
                ("ICEDWRIGHT_TRACE_DIR", "/t")
            ])
            .traces_dir(&unused_cargo()),
            PathBuf::from("/t")
        );
    }

    #[test]
    fn ci_is_set_by_any_value_but_false() {
        assert!(!env(&[]).ci());
        assert!(env(&[("CI", "true")]).ci());
        assert!(env(&[("CI", "1")]).ci());
        assert!(!env(&[("CI", "false")]).ci());
    }

    #[test]
    fn studio_comes_from_the_environment_or_the_path() {
        assert_eq!(env(&[]).studio(), PathBuf::from("icedwright-studio"));
        assert_eq!(
            env(&[("ICEDWRIGHT_STUDIO", "/opt/studio")]).studio(),
            PathBuf::from("/opt/studio")
        );
    }
}
