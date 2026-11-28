//! `cargo xtask studio-review [--out DIR]`: renders every studio view and state, light and
//! dark, at a desktop and a narrow size, as PNGs for people reviewing studio's design. The
//! renders come from studio's `review_renders` suite, which drives studio through icedwright.

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::error::{Error, Result};

/// Where the renders go when no directory is given, under the workspace root.
pub const DEFAULT_OUT: &str = "target/icedwright/studio-review";

/// The output directory `args` name, made absolute against `root`.
pub fn out_dir(root: &Path, args: &[String]) -> Result<PathBuf> {
    let dir = match args {
        [] => PathBuf::from(DEFAULT_OUT),
        [flag, dir] if flag == "--out" => PathBuf::from(dir),
        _ => {
            return Err(Error::new(
                "studio-review takes only --out <dir>".to_owned(),
            ));
        }
    };
    Ok(if dir.is_absolute() {
        dir
    } else {
        root.join(dir)
    })
}

/// The command that renders into `out`.
pub fn command(root: &Path, out: &Path) -> Command {
    let mut command = Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()));
    command
        .current_dir(root)
        .args([
            "nextest",
            "run",
            "-p",
            "icedwright-studio",
            "--test",
            "review_renders",
            "--no-fail-fast",
        ])
        .env("STUDIO_REVIEW_DIR", out);
    command
}

/// Renders into the directory `args` name and prints where the images are.
pub fn run(root: &Path, args: &[String]) -> Result<bool> {
    let out = out_dir(root, args)?;
    if out.exists() {
        std::fs::remove_dir_all(&out)?;
    }
    std::fs::create_dir_all(&out)?;
    let status = command(root, &out).status()?;
    let count = std::fs::read_dir(&out)?
        .filter_map(std::result::Result::ok)
        .filter(|entry| entry.path().extension().is_some_and(|e| e == "png"))
        .count();
    println!("studio-review: {count} renders in {}", out.display());
    Ok(status.success())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_output_defaults_under_target_and_resolves_against_the_root() -> Result<()> {
        let root = Path::new("/work");
        assert_eq!(
            out_dir(root, &[])?,
            PathBuf::from("/work/target/icedwright/studio-review")
        );
        let args = ["--out".to_owned(), "review".to_owned()];
        assert_eq!(out_dir(root, &args)?, PathBuf::from("/work/review"));
        let absolute = ["--out".to_owned(), "/tmp/shots".to_owned()];
        assert_eq!(out_dir(root, &absolute)?, PathBuf::from("/tmp/shots"));
        assert!(out_dir(root, &["--dir".to_owned()]).is_err());
        Ok(())
    }

    #[test]
    fn the_command_runs_the_render_suite_with_the_directory_set() {
        let command = command(Path::new("/work"), Path::new("/work/out"));
        let args: Vec<_> = command.get_args().collect();
        assert!(args.contains(&std::ffi::OsStr::new("review_renders")));
        let env: Vec<_> = command.get_envs().collect();
        assert_eq!(
            env,
            [(
                std::ffi::OsStr::new("STUDIO_REVIEW_DIR"),
                Some(std::ffi::OsStr::new("/work/out"))
            )]
        );
    }
}
