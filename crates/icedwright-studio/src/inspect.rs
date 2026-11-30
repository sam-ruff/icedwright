//! The inspector's decisions: which node is under a point, the locators that find it, and
//! what a typed locator matches. They are `icedwright_insight::locate`'s, shared with
//! `cargo icedwright trace locate` and `trace query`; the ranking is
//! `icedwright_locator::suggest`'s.

use std::sync::Arc;

use icedwright_semantics::SemanticTree;

pub use icedwright_insight::locate::{Candidate, Picked, Query, pick, picked, query};

use crate::frame::FrameImage;

/// A running app's tree and frame at one moment.
#[derive(Clone)]
pub struct Inspection {
    /// The tree.
    pub tree: Arc<SemanticTree>,
    /// The frame, when the app sent one.
    pub frame: Option<FrameImage>,
}

// A summary, since the whole tree would make every snapshot message as long as the app.
impl std::fmt::Debug for Inspection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Inspection")
            .field("nodes", &self.tree.len())
            .field("frame", &self.frame)
            .finish()
    }
}
