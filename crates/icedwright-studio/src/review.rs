//! Review mode's data: the visual snapshots that failed or had no baseline, with their images
//! decoded once when the list is read, and how many `insta` snapshots wait for
//! `cargo insta review`. Accepting and rejecting go through `icedwright::snapshot::review`, so
//! studio keeps the same rules as `cargo icedwright review`.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use futures::FutureExt as _;
use futures::future::BoxFuture;
use icedwright::snapshot::review::{self, FsPendingStore, PendingSnapshot};

use crate::error::StudioError;
use crate::frame::FrameImage;

/// One pending visual snapshot with its images.
#[derive(Debug, Clone)]
pub struct ReviewEntry {
    /// The entry as `icedwright::snapshot::review` lists it.
    pub snapshot: PendingSnapshot,
    /// The baseline as it was compared, absent for a new snapshot.
    pub baseline: Option<FrameImage>,
    /// The render that failed.
    pub actual: Option<FrameImage>,
    /// The changed pixels, present for a changed snapshot.
    pub diff: Option<FrameImage>,
}

impl ReviewEntry {
    /// The row label: the test and the snapshot.
    #[must_use]
    pub fn label(&self) -> String {
        format!(
            "{} {}",
            self.snapshot.record.test, self.snapshot.record.snapshot
        )
    }

    /// The diff score against the threshold, as `cargo icedwright review` prints it.
    #[must_use]
    pub fn score(&self) -> String {
        let record = &self.snapshot.record;
        match (record.changed, record.total) {
            (Some(changed), Some(total)) if total > 0 => {
                let ratio = f64::from(changed) / f64::from(total);
                format!("score {ratio:.3} > {:.3}", record.max_diff_ratio)
            }
            _ => "no baseline".to_owned(),
        }
    }
}

/// Everything waiting for review in one output directory.
#[derive(Debug, Clone)]
pub struct Pending {
    /// The output directory read.
    pub out_dir: PathBuf,
    /// Visual snapshots, sorted by test and snapshot.
    pub visual: Vec<Arc<ReviewEntry>>,
    /// `insta` snapshots waiting for `cargo insta review`.
    pub semantic: usize,
}

/// Where pending snapshots come from and where decisions go.
#[cfg_attr(test, mockall::automock)]
pub trait PendingSnapshots: Send + Sync {
    /// The output directory used when none is given.
    fn default_out_dir(&self) -> PathBuf;
    /// Everything pending under `out_dir`.
    fn list(&self, out_dir: PathBuf) -> BoxFuture<'static, Result<Pending, StudioError>>;
    /// Makes the entry's actual render its baseline.
    fn accept(&self, entry: PendingSnapshot) -> BoxFuture<'static, Result<(), StudioError>>;
    /// Drops the entry and leaves its baseline alone.
    fn reject(&self, entry: PendingSnapshot) -> BoxFuture<'static, Result<(), StudioError>>;
}

/// Pending snapshots on disk, through `icedwright::snapshot::review`'s file system store.
#[derive(Debug, Clone)]
pub struct FsSnapshots {
    out_dir: PathBuf,
    insta_root: PathBuf,
    ci: bool,
}

impl FsSnapshots {
    /// Reads `<out_dir>/snapshots-failed` by default, counts `insta` snapshots under
    /// `insta_root`, and refuses to accept when `ci` is set.
    #[must_use]
    pub fn new(out_dir: PathBuf, insta_root: PathBuf, ci: bool) -> Self {
        Self {
            out_dir,
            insta_root,
            ci,
        }
    }

    /// The output directory and `CI` from the environment, as the harness reads them, and
    /// `insta` snapshots under the current directory.
    #[must_use]
    pub fn from_env() -> Self {
        let (out_dir, ci) = match icedwright::snapshot::SnapshotEnv::current() {
            Ok(env) => (env.out_dir, env.ci),
            Err(_) => (PathBuf::from("target/icedwright"), false),
        };
        Self::new(out_dir, PathBuf::from("."), ci)
    }
}

fn io_error(path: &Path, error: impl std::fmt::Display) -> StudioError {
    StudioError::Io {
        path: path.display().to_string(),
        reason: error.to_string(),
    }
}

fn image(path: &Path) -> Result<Option<FrameImage>, StudioError> {
    match std::fs::read(path) {
        Ok(bytes) => FrameImage::decode_png(&bytes, 1.0).map(Some),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(io_error(path, error)),
    }
}

/// Reads every pending snapshot under `out_dir` and decodes its images.
pub fn read_pending(out_dir: &Path, insta_root: &Path) -> Result<Pending, StudioError> {
    let store = FsPendingStore::new(out_dir);
    let entries = review::pending(&store, None).map_err(|e| io_error(out_dir, e))?;
    let mut visual = Vec::with_capacity(entries.len());
    for snapshot in entries {
        visual.push(Arc::new(ReviewEntry {
            baseline: image(&snapshot.expected())?,
            actual: image(&snapshot.actual())?,
            diff: image(&snapshot.diff())?,
            snapshot,
        }));
    }
    let semantic = if insta_root.is_dir() {
        review::pending_insta(insta_root).map_err(|e| io_error(insta_root, e))?
    } else {
        0
    };
    Ok(Pending {
        out_dir: out_dir.to_path_buf(),
        visual,
        semantic,
    })
}

impl PendingSnapshots for FsSnapshots {
    fn default_out_dir(&self) -> PathBuf {
        self.out_dir.clone()
    }

    fn list(&self, out_dir: PathBuf) -> BoxFuture<'static, Result<Pending, StudioError>> {
        let insta_root = self.insta_root.clone();
        async move { read_pending(&out_dir, &insta_root) }.boxed()
    }

    fn accept(&self, entry: PendingSnapshot) -> BoxFuture<'static, Result<(), StudioError>> {
        let ci = self.ci;
        async move {
            let store = FsPendingStore::new(&entry.dir);
            review::accept(&store, &entry, ci).map_err(|e| StudioError::Review(e.to_string()))
        }
        .boxed()
    }

    fn reject(&self, entry: PendingSnapshot) -> BoxFuture<'static, Result<(), StudioError>> {
        async move {
            let store = FsPendingStore::new(&entry.dir);
            review::reject(&store, &entry).map_err(|e| StudioError::Review(e.to_string()))
        }
        .boxed()
    }
}

#[cfg(test)]
mod tests {
    use icedwright::snapshot::review::PendingRecord;

    use super::*;

    fn entry(changed: Option<u32>, total: Option<u32>) -> ReviewEntry {
        ReviewEntry {
            snapshot: PendingSnapshot {
                dir: PathBuf::from("/out/snapshots-failed/t/s"),
                record: PendingRecord {
                    baseline: PathBuf::from("/src/s.png"),
                    test: "ui::reader".to_owned(),
                    snapshot: "reader@desktop-dark".to_owned(),
                    variant: String::new(),
                    kind: "changed".to_owned(),
                    changed,
                    total,
                    max_diff_pixels: 0,
                    max_diff_ratio: 0.01,
                    baseline_hash: None,
                },
            },
            baseline: None,
            actual: None,
            diff: None,
        }
    }

    #[test]
    fn the_score_matches_the_terminal_review() {
        assert_eq!(entry(Some(31), Some(1000)).score(), "score 0.031 > 0.010");
        assert_eq!(entry(None, None).score(), "no baseline");
        assert_eq!(entry(None, None).label(), "ui::reader reader@desktop-dark");
    }

    #[test]
    fn a_missing_output_directory_has_nothing_pending() -> Result<(), StudioError> {
        let pending = read_pending(
            Path::new("/nonexistent/icedwright-out"),
            Path::new("/nonexistent/icedwright-src"),
        )?;
        assert!(pending.visual.is_empty());
        assert_eq!(pending.semantic, 0);
        Ok(())
    }
}
