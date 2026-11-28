//! [`TraceReader`]: opens an `.iwtrace` archive and reads its steps, blobs and timings.

use std::io::{Cursor, Read};
use std::path::Path;
use std::sync::Arc;

use zip::ZipArchive;
use zip::result::ZipError;

use crate::archive;
use crate::blob::{BlobHash, BlobRef, Media, Png, Yaml};
use crate::error::TraceError;
use crate::ids::StepIndex;
use crate::meta::{FORMAT, MetaFile, MetaHeader, TraceMeta};
use crate::step::{RealTimings, Step};
use crate::writer::{attachment_member, source_member};

/// A trace read back from its archive. Steps and metadata are read when it opens; blobs,
/// sources and real timings are read on demand.
#[derive(Debug, Clone)]
pub struct TraceReader {
    archive: ZipArchive<Cursor<Arc<[u8]>>>,
    meta: TraceMeta,
    written_by: String,
    frames_dropped: u32,
    steps: Vec<Step>,
}

impl TraceReader {
    /// Opens the trace at `path`.
    pub fn open(path: &Path) -> Result<Self, TraceError> {
        Self::from_bytes(std::fs::read(path)?)
    }

    /// Reads a trace held in memory.
    pub fn from_bytes(bytes: Vec<u8>) -> Result<Self, TraceError> {
        let archive = ZipArchive::new(Cursor::new(Arc::<[u8]>::from(bytes)))
            .map_err(|e| TraceError::Corrupt(format!("not a zip archive: {e}")))?;
        let meta = read_member(&archive, archive::META)?
            .ok_or(TraceError::MissingMember(archive::META))?;
        let header: MetaHeader =
            serde_json::from_slice(&meta).map_err(|e| bad_member(archive::META, None, e))?;
        if header.format > FORMAT {
            return Err(TraceError::NewerFormat {
                found: header.format,
                supported: FORMAT,
                writer: header.written_by,
            });
        }
        if header.format == 0 {
            return Err(bad_member(archive::META, None, "format 0 does not exist"));
        }
        let meta: MetaFile =
            serde_json::from_slice(&meta).map_err(|e| bad_member(archive::META, None, e))?;

        let steps = read_member(&archive, archive::STEPS)?
            .ok_or(TraceError::MissingMember(archive::STEPS))?;
        let steps = parse_steps(&steps)?;
        Ok(Self {
            archive,
            meta: meta.trace,
            written_by: meta.written_by,
            frames_dropped: meta.frames_dropped,
            steps,
        })
    }

    /// What the trace is of.
    #[must_use]
    pub fn meta(&self) -> &TraceMeta {
        &self.meta
    }

    /// The icedwright version that wrote the trace.
    #[must_use]
    pub fn written_by(&self) -> &str {
        &self.written_by
    }

    /// How many frames the writer dropped to fit the size cap.
    #[must_use]
    pub fn frames_dropped(&self) -> u32 {
        self.frames_dropped
    }

    /// Every step, in order.
    #[must_use]
    pub fn steps(&self) -> &[Step] {
        &self.steps
    }

    /// The step at `index`.
    #[must_use]
    pub fn step(&self, index: StepIndex) -> Option<&Step> {
        usize::try_from(index.get())
            .ok()
            .and_then(|index| self.steps.get(index))
    }

    /// The tree's YAML as stored; parse it with icedwright-semantics' `yaml::read`.
    pub fn tree(&self, blob: &BlobRef<Yaml>) -> Result<String, TraceError> {
        let bytes = self.blob(blob)?;
        String::from_utf8(bytes).map_err(|_| bad_member(&blob.member(), None, "not UTF-8"))
    }

    /// The frame's PNG.
    pub fn frame(&self, blob: &BlobRef<Png>) -> Result<Png, TraceError> {
        let bytes = self.blob(blob)?;
        Png::from_bytes(bytes).map_err(|e| bad_member(&blob.member(), None, e))
    }

    /// The real-clock timings, which comparisons skip.
    pub fn real_timings(&self) -> Result<RealTimings, TraceError> {
        let bytes = read_member(&self.archive, archive::REAL)?
            .ok_or(TraceError::MissingMember(archive::REAL))?;
        serde_json::from_slice(&bytes).map_err(|e| bad_member(archive::REAL, None, e))
    }

    /// The text of a source file a step's location names, if the trace holds it.
    pub fn source(&self, file: &str) -> Result<Option<String>, TraceError> {
        let member = source_member(file)?;
        let Some(bytes) = read_member(&self.archive, &member)? else {
            return Ok(None);
        };
        String::from_utf8(bytes)
            .map(Some)
            .map_err(|_| bad_member(&member, None, "not UTF-8"))
    }

    /// The names of the files the test attached, in archive order, which is by name.
    #[must_use]
    pub fn attachments(&self) -> Vec<String> {
        self.archive
            .file_names()
            .filter_map(Result::ok)
            .filter_map(|name| {
                name.strip_prefix(archive::ATTACHMENT_PREFIX)
                    .map(str::to_owned)
            })
            .collect()
    }

    /// An attached file's bytes, if the trace holds it.
    pub fn attachment(&self, name: &str) -> Result<Option<Vec<u8>>, TraceError> {
        read_member(&self.archive, &attachment_member(name)?)
    }

    /// Every member's name, in archive order.
    #[must_use]
    pub fn members(&self) -> Vec<String> {
        self.archive
            .file_names()
            .filter_map(Result::ok)
            .map(|name| name.into_owned())
            .collect()
    }

    /// A member's bytes, or `None` when the archive has no such member.
    pub fn member(&self, name: &str) -> Result<Option<Vec<u8>>, TraceError> {
        read_member(&self.archive, name)
    }

    fn blob<M: Media>(&self, blob: &BlobRef<M>) -> Result<Vec<u8>, TraceError> {
        let member = blob.member();
        let bytes =
            read_member(&self.archive, &member)?.ok_or(TraceError::MissingBlob(blob.hash))?;
        let found = BlobHash::of(&bytes);
        if found != blob.hash {
            return Err(TraceError::BlobMismatch { member, found });
        }
        Ok(bytes)
    }
}

fn read_member(
    archive: &ZipArchive<Cursor<Arc<[u8]>>>,
    name: &str,
) -> Result<Option<Vec<u8>>, TraceError> {
    let mut archive = archive.clone();
    let mut file = match archive.by_name(name) {
        Ok(file) => file,
        Err(ZipError::FileNotFound) => return Ok(None),
        Err(e) => return Err(TraceError::Corrupt(format!("{name}: {e}"))),
    };
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)
        .map_err(|e| TraceError::Corrupt(format!("{name}: {e}")))?;
    Ok(Some(bytes))
}

fn parse_steps(bytes: &[u8]) -> Result<Vec<Step>, TraceError> {
    let text =
        core::str::from_utf8(bytes).map_err(|_| bad_member(archive::STEPS, None, "not UTF-8"))?;
    let mut steps = Vec::new();
    for (number, line) in text.lines().enumerate().map(|(i, line)| (i + 1, line)) {
        let step: Step =
            serde_json::from_str(line).map_err(|e| bad_member(archive::STEPS, Some(number), e))?;
        let expected = steps.len();
        if usize::try_from(step.index.get()).ok() != Some(expected) {
            return Err(bad_member(
                archive::STEPS,
                Some(number),
                format!("step {} where step {expected} belongs", step.index.get()),
            ));
        }
        steps.push(step);
    }
    Ok(steps)
}

fn bad_member(member: &str, line: Option<usize>, reason: impl ToString) -> TraceError {
    TraceError::BadMember {
        member: member.to_owned(),
        line,
        reason: reason.to_string(),
    }
}
