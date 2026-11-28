//! The recorder: real input events folded into gestures, written as a Rust test.
//!
//! The merge rules port `iced_test`'s `Interaction::merge`; `docs/plan/tooling.md` puts the
//! folding in `icedwright-check`'s `Gesture`, where it should move once that crate gains it.

pub mod emit;
pub mod gesture;

pub use emit::{CodeStyle, Driver, EmitOptions, emit};
pub use gesture::{Assertion, Gesture, Recorder, Target, TargetNode, target_at, target_of};
