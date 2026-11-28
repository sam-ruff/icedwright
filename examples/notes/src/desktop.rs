//! The desktop the app runs on: opening links and picking a file to import.

use std::path::PathBuf;

use iced::futures::FutureExt;
use iced::futures::future::BoxFuture;

icedwright_probe::task_name!(pub PickFile: Option<PathBuf>);

/// What the app asks of the desktop.
#[cfg_attr(test, mockall::automock)]
pub trait Desktop: Send + Sync {
    /// Opens a link in the person's browser.
    fn open_url(&self, url: &str) -> Result<(), String>;
    /// Asks the person for a Markdown file. `None` when they cancel.
    fn pick_file(&self) -> BoxFuture<'static, Option<PathBuf>>;
}

/// The Linux desktop, through `xdg-open` and `zenity`.
#[derive(Debug, Clone, Copy, Default)]
pub struct XdgDesktop;

impl Desktop for XdgDesktop {
    fn open_url(&self, url: &str) -> Result<(), String> {
        std::process::Command::new("xdg-open")
            .arg(url)
            .spawn()
            .map(drop)
            .map_err(|error| error.to_string())
    }

    fn pick_file(&self) -> BoxFuture<'static, Option<PathBuf>> {
        async {
            let output = tokio::process::Command::new("zenity")
                .args([
                    "--file-selection",
                    "--file-filter=Markdown | *.md *.markdown",
                ])
                .output()
                .await
                .ok()?;
            if !output.status.success() {
                return None;
            }
            let picked = String::from_utf8(output.stdout).ok()?;
            let picked = picked.trim();
            (!picked.is_empty()).then(|| PathBuf::from(picked))
        }
        .boxed()
    }
}

/// What came of following a link.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkOutcome {
    Opened,
    /// Not a web or mail link, so the desktop was not asked.
    Skipped,
    Failed(String),
}

/// Opens `url` if it is a link the browser should handle.
pub fn open_link(desktop: &dyn Desktop, url: &str) -> LinkOutcome {
    let allowed = ["https://", "http://", "mailto:"];
    if !allowed.iter().any(|scheme| url.starts_with(scheme)) {
        return LinkOutcome::Skipped;
    }
    match desktop.open_url(url) {
        Ok(()) => LinkOutcome::Opened,
        Err(error) => LinkOutcome::Failed(error),
    }
}

/// Whether a path names a Markdown file the app can import.
pub fn is_markdown(path: &std::path::Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            extension.eq_ignore_ascii_case("md") || extension.eq_ignore_ascii_case("markdown")
        })
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use icedwright_probe::TaskName;
    use mockall::predicate::eq;

    use super::*;

    #[test]
    fn a_web_link_is_opened() {
        let mut desktop = MockDesktop::new();
        desktop
            .expect_open_url()
            .with(eq("https://example.org/seeds"))
            .times(1)
            .returning(|_| Ok(()));
        assert_eq!(
            open_link(&desktop, "https://example.org/seeds"),
            LinkOutcome::Opened
        );
    }

    #[test]
    fn a_link_to_a_local_file_is_not_handed_to_the_desktop() {
        let mut desktop = MockDesktop::new();
        desktop.expect_open_url().never();
        assert_eq!(
            open_link(&desktop, "file:///etc/passwd"),
            LinkOutcome::Skipped
        );
    }

    #[test]
    fn a_desktop_that_cannot_open_the_link_says_why() {
        let mut desktop = MockDesktop::new();
        desktop
            .expect_open_url()
            .returning(|_| Err("no browser".to_owned()));
        assert_eq!(
            open_link(&desktop, "mailto:someone@example.org"),
            LinkOutcome::Failed("no browser".to_owned())
        );
    }

    #[tokio::test]
    async fn the_picker_answers_with_the_chosen_file() {
        let mut desktop = MockDesktop::new();
        desktop
            .expect_pick_file()
            .times(1)
            .returning(|| async { Some(PathBuf::from("plan.md")) }.boxed());
        assert_eq!(desktop.pick_file().await, Some(PathBuf::from("plan.md")));
    }

    #[test]
    fn markdown_files_are_recognised_by_extension() {
        assert!(is_markdown(Path::new("plan.md")));
        assert!(is_markdown(Path::new("plan.MARKDOWN")));
        assert!(!is_markdown(Path::new("plan.txt")));
        assert!(!is_markdown(Path::new("plan")));
    }

    #[test]
    fn the_picker_task_is_named_in_this_module() {
        assert_eq!(PickFile::NAME, "notes::desktop::PickFile");
    }
}
