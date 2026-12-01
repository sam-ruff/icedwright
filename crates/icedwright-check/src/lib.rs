//! The pure half of icedwright's actions and assertions, shared by the harness and the remote
//! client so a test reads the same against either.
//!
//! - [`actionability`]: whether a node can take an action, from two consecutive trees and the
//!   cursor kind each layer was handed.
//! - [`clicks`]: click separation and the multi-click refusal, which keep iced's real-clock
//!   click counting from changing an outcome.
//! - [`input`]: gestures, keyboard layouts and the iced events a person would produce.
//! - [`scroll`]: the offsets that bring a node into view.
//! - [`slider`]: a node's numeric range, and the keys that walk a focusable slider to a value.
//! - [`assertion`]: every built-in matcher as a value, evaluated over a tree, and custom node
//!   matchers.
//! - [`expectations`]: the pure parts of message, task, clipboard, window and state
//!   expectations.
//! - [`retry`](mod@retry): the retry policy over a [`Driver`].
//! - [`report`]: what an action did, and the text of a failure.
//! - [`snapshot`]: the perceptual pixel diff, masks and element crops for visual snapshots.
//! - [`template`]: partial semantic-snapshot templates and their matcher.

#![forbid(unsafe_code)]
#![deny(missing_docs)]
#![warn(clippy::must_use_candidate, clippy::return_self_not_must_use)]

pub mod actionability;
pub mod assertion;
pub mod clicks;
mod error;
pub mod expectations;
pub mod input;
pub mod report;
pub mod retry;
pub mod scroll;
pub mod slider;
pub mod snapshot;
pub mod template;
#[cfg(test)]
mod tests;

pub use actionability::{
    ActionKind, ActionRequest, Cover, Frames, LayerCursors, NotActionable, Ready,
};
pub use assertion::{Assertion, Evaluation, NodeMatcher, NodeView, Outcome, ValueMatch};
pub use clicks::{ClickRefused, PressHistory};
pub use error::{Attempt, CheckError, Failure};
pub use input::{ClickCount, Gesture, KeyboardLayout};
pub use report::{ActionReport, FailureReport};
pub use retry::{Driver, Passed, RetryPolicy, Waited, retry, retry_with};
pub use snapshot::{
    Crop, CropError, DiffError, DiffOptions, DiffResult, Masked, PixelMask, Rgba, crop_to_node,
    diff, mask,
};
pub use template::{MatchReport, Template, TemplateError};
