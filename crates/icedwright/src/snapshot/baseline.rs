//! Where a visual snapshot's files live, how a render is judged against its baseline, and what
//! is written afterwards. Everything here is pure or touches only the paths it is given.

use std::path::{Path, PathBuf};

use icedwright_check::snapshot::{DiffOptions, diff};
use icedwright_types::Frame;
use serde::{Deserialize, Serialize};

use super::env::{SnapshotEnv, UpdateMode};
use super::fonts::Fnv;
use super::png::{PngMetadata, decode_png, encode_png};
use super::{SnapshotError, Variant, VisualFailure, VisualKind};

/// The paths of one snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Target {
    /// `name@variant`.
    pub stem: String,
    /// `<crate>/tests/screenshots/<binary>/<test path>/<stem>.png`.
    pub baseline: PathBuf,
    /// `<out>/snapshots-failed/<crate>/<test path>/<stem>/`.
    pub failed: PathBuf,
    /// The running test's path.
    pub test: String,
    /// The variant, printed.
    pub variant: String,
}

/// Whether a name can be a file stem: letters, digits, `-`, `_` and `.`, not starting with
/// a dot.
fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('.')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

impl Target {
    pub(crate) fn new(
        env: &SnapshotEnv,
        name: &str,
        variant: &Variant,
    ) -> Result<Target, SnapshotError> {
        if !valid_name(name) {
            return Err(SnapshotError::InvalidName {
                name: name.to_owned(),
            });
        }
        let test = env.test_path()?.to_owned();
        let manifest = env.manifest_dir.as_ref().ok_or_else(|| {
            SnapshotError::Location(
                "CARGO_MANIFEST_DIR is not set, so the test crate's tests/screenshots directory cannot be found; run the test through cargo or nextest".to_owned(),
            )
        })?;
        let stem = variant.file_stem(name);
        let mut baseline = manifest.join("tests").join("screenshots").join(&env.binary);
        let mut failed = env.out_dir.join("snapshots-failed").join(&env.crate_name);
        for part in test.split("::") {
            baseline.push(part);
            failed.push(part);
        }
        baseline.push(format!("{stem}.png"));
        failed.push(&stem);
        Ok(Target {
            stem,
            baseline,
            failed,
            test,
            variant: variant.to_string(),
        })
    }
}

/// How a render compares with its baseline.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Verdict {
    /// Within the limits.
    Pass,
    /// No baseline.
    New,
    /// Outside the limits.
    Changed(icedwright_check::snapshot::DiffResult),
    /// Another size or scale.
    Resized(String),
}

/// Compares a render with its baseline.
pub(crate) fn judge(baseline: Option<&Frame>, actual: &Frame, options: &DiffOptions) -> Verdict {
    let Some(expected) = baseline else {
        return Verdict::New;
    };
    match diff(expected, actual, options) {
        Ok(result) if result.passed => Verdict::Pass,
        Ok(result) => Verdict::Changed(result),
        Err(error) => Verdict::Resized(error.to_string()),
    }
}

/// What to do after a comparison.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Writes {
    /// Write the render as the baseline.
    pub baseline: bool,
    /// Write the review files under the failure directory.
    pub review: bool,
    /// Whether the step passes.
    pub passes: bool,
}

/// `ICEDWRIGHT_UPDATE=always` accepts a new or changed render, except under `CI`, where
/// nothing is written next to the source.
pub(crate) fn writes(verdict: &Verdict, update: UpdateMode, ci: bool) -> Writes {
    match verdict {
        Verdict::Pass => Writes {
            baseline: false,
            review: false,
            passes: true,
        },
        _ if update == UpdateMode::Always && !ci => Writes {
            baseline: true,
            review: false,
            passes: true,
        },
        _ => Writes {
            baseline: false,
            review: true,
            passes: false,
        },
    }
}

/// `pending.json`: what `cargo icedwright review` needs to accept a render without guessing.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PendingRecord {
    /// The baseline's path in the source tree.
    pub baseline: PathBuf,
    /// The test's path.
    pub test: String,
    /// `name@variant`.
    pub snapshot: String,
    /// The variant, printed; empty when the test varies nothing.
    pub variant: String,
    /// `new`, `changed` or `resized`.
    pub kind: String,
    /// Changed pixels, for a changed snapshot.
    pub changed: Option<u32>,
    /// Every pixel, for a changed snapshot.
    pub total: Option<u32>,
    /// The most changed pixels allowed.
    pub max_diff_pixels: u32,
    /// The largest changed share allowed.
    pub max_diff_ratio: f32,
    /// The baseline's FNV-1a hash in hex when the comparison ran, so a baseline changed since
    /// is not overwritten.
    pub baseline_hash: Option<String>,
}

/// The hash `pending.json` records for a baseline's bytes.
pub(crate) fn file_hash(bytes: &[u8]) -> String {
    format!("{:016x}", Fnv::of(bytes))
}

/// A baseline read from disk.
#[derive(Debug, Clone)]
pub(crate) struct Baseline {
    pub frame: Frame,
    pub metadata: PngMetadata,
    pub hash: String,
}

/// Reads the baseline, or `None` when there is none.
pub(crate) fn read_baseline(path: &Path) -> Result<Option<Baseline>, crate::Error> {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.into()),
    };
    let (frame, metadata) = decode_png(&bytes)?;
    Ok(Some(Baseline {
        frame,
        metadata,
        hash: file_hash(&bytes),
    }))
}

/// Everything a finished comparison writes, and the failure it reports.
#[derive(Debug)]
pub(crate) struct Finish<'a> {
    pub target: &'a Target,
    pub verdict: Verdict,
    pub actual: &'a Frame,
    pub metadata: &'a PngMetadata,
    pub baseline: Option<&'a Baseline>,
    pub limits: (u32, f32),
    pub notes: Vec<String>,
}

fn write(path: &Path, bytes: &[u8]) -> Result<(), crate::Error> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, bytes)?;
    Ok(())
}

impl Finish<'_> {
    /// Writes what `writes` asks for and returns the step's result.
    pub(crate) fn apply(self, writes: Writes) -> Result<(), crate::Error> {
        if writes.baseline {
            write(
                &self.target.baseline,
                &encode_png(self.actual, self.metadata)?,
            )?;
        }
        if writes.passes {
            match std::fs::remove_dir_all(&self.target.failed) {
                Ok(()) => {}
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => return Err(error.into()),
            }
            return Ok(());
        }
        let mut written = Vec::new();
        if writes.review {
            written = self.write_review()?;
        }
        let fonts_changed = self.baseline.is_some_and(|baseline| {
            baseline.metadata.get(PngMetadata::FONTS) != self.metadata.get(PngMetadata::FONTS)
        });
        let kind = match self.verdict {
            Verdict::Pass | Verdict::New => VisualKind::New,
            Verdict::Changed(result) => VisualKind::Changed(result),
            Verdict::Resized(why) => VisualKind::Resized(why),
        };
        Err(SnapshotError::Visual(Box::new(VisualFailure {
            snapshot: self.target.stem.clone(),
            kind,
            fonts_changed,
            baseline: self.target.baseline.clone(),
            written,
            notes: self.notes,
        }))
        .into())
    }

    fn write_review(&self) -> Result<Vec<PathBuf>, crate::Error> {
        let dir = &self.target.failed;
        match std::fs::remove_dir_all(dir) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }
        let mut written = Vec::new();
        let actual = dir.join("actual.png");
        write(&actual, &encode_png(self.actual, self.metadata)?)?;
        written.push(actual);
        if let Some(baseline) = self.baseline {
            let expected = dir.join("expected.png");
            write(&expected, &encode_png(&baseline.frame, &baseline.metadata)?)?;
            written.push(expected);
        }
        let (kind, changed, total) = match &self.verdict {
            Verdict::Changed(result) => {
                let path = dir.join("diff.png");
                write(&path, &encode_png(&result.image, &PngMetadata::new())?)?;
                written.push(path);
                ("changed", Some(result.changed), Some(result.total))
            }
            Verdict::Resized(_) => ("resized", None, None),
            Verdict::Pass | Verdict::New => ("new", None, None),
        };
        let record = PendingRecord {
            baseline: self.target.baseline.clone(),
            test: self.target.test.clone(),
            snapshot: self.target.stem.clone(),
            variant: self.target.variant.clone(),
            kind: kind.to_owned(),
            changed,
            total,
            max_diff_pixels: self.limits.0,
            max_diff_ratio: self.limits.1,
            baseline_hash: self.baseline.map(|baseline| baseline.hash.clone()),
        };
        let pending = dir.join("pending.json");
        write(&pending, serde_json::to_string_pretty(&record)?.as_bytes())?;
        written.push(pending);
        Ok(written)
    }
}
