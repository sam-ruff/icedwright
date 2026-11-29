//! The coverage view's data: one test's coverage file or a report merged by
//! `cargo icedwright coverage merge`, split into what the tests exercised and what they
//! missed. The report is `icedwright_insight::coverage`'s, which
//! `cargo icedwright coverage show` prints.

use std::path::Path;

use futures::FutureExt as _;
use futures::future::BoxFuture;

pub use icedwright_insight::coverage::{CoverageReport, NodeRow, VariantCoverage};

use crate::error::StudioError;

/// Reads coverage files.
#[cfg_attr(test, mockall::automock)]
pub trait CoverageSource: Send + Sync {
    /// The bytes of the file at `path`.
    fn read(&self, path: &Path) -> BoxFuture<'static, Result<Vec<u8>, StudioError>>;
}

/// Reads coverage files from disk.
#[derive(Debug, Clone, Copy, Default)]
pub struct FsCoverage;

impl CoverageSource for FsCoverage {
    fn read(&self, path: &Path) -> BoxFuture<'static, Result<Vec<u8>, StudioError>> {
        let path = path.to_path_buf();
        async move {
            std::fs::read(&path).map_err(|e| StudioError::Io {
                path: path.display().to_string(),
                reason: e.to_string(),
            })
        }
        .boxed()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn another_version_is_a_coverage_error_in_studio() {
        let newer = CoverageReport::load(br#"{"version":2,"test":"t","nodes":[]}"#)
            .map_err(StudioError::from);
        assert!(matches!(newer, Err(StudioError::Coverage(_))));
    }
}
