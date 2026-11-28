//! The file system, child processes, the terminal and the environment, each behind a trait so
//! the commands are tested without touching any of them.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};
use std::process::Command;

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
}

/// Starts other programs.
#[cfg_attr(test, mockall::automock)]
pub trait Launcher {
    /// Runs `program` with `args` to completion and returns its exit code.
    fn run(&self, program: &Path, args: &[OsString]) -> io::Result<i32>;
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
    /// `CARGO_TARGET_DIR`, else `target/icedwright`.
    #[must_use]
    pub fn out_dir(&self) -> PathBuf {
        if let Some(dir) = self.get("ICEDWRIGHT_OUT_DIR") {
            return PathBuf::from(dir);
        }
        let target = self.get("CARGO_TARGET_DIR").unwrap_or("target");
        Path::new(target).join("icedwright")
    }

    /// The studio binary: `ICEDWRIGHT_STUDIO`, else `icedwright-studio` from `PATH`.
    #[must_use]
    pub fn studio(&self) -> PathBuf {
        PathBuf::from(self.get("ICEDWRIGHT_STUDIO").unwrap_or("icedwright-studio"))
    }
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

    #[test]
    fn the_out_dir_follows_the_documented_order() {
        assert_eq!(env(&[]).out_dir(), PathBuf::from("target/icedwright"));
        assert_eq!(
            env(&[("CARGO_TARGET_DIR", "/build")]).out_dir(),
            PathBuf::from("/build/icedwright")
        );
        assert_eq!(
            env(&[
                ("CARGO_TARGET_DIR", "/build"),
                ("ICEDWRIGHT_OUT_DIR", "/out")
            ])
            .out_dir(),
            PathBuf::from("/out")
        );
        assert_eq!(
            env(&[("ICEDWRIGHT_OUT_DIR", "")]).out_dir(),
            PathBuf::from("target/icedwright")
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
