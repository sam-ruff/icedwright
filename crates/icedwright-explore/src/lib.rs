//! Property-based and model-based exploration of iced apps.
//!
//! [`Explore`] drives an app with random sequences of actions chosen from what is on screen
//! at each step, checks invariants after every step, and shrinks a failing sequence to a
//! short one. Generated values are abstract [`Choice`]s resolved against the live semantic
//! tree, and every action goes through the typed handle a test would use, so exploration
//! never fills a button or checks a text box. The seed is fixed from the test name unless
//! `ICEDWRIGHT_SEED` says otherwise, and printed on every failure.
//!
//! [`Explore::against`] turns it into model-based testing: a [`Model`] generates the actions,
//! a [`ModelDriver`] performs them on the app, and the two are compared after every step.
//!
//! [`seeded`] gives any other proptest the same fixed seed.

#![forbid(unsafe_code)]
#![deny(missing_docs)]
#![warn(clippy::must_use_candidate, clippy::return_self_not_must_use)]

mod action;
mod capability;
mod choice;
mod driver;
mod error;
mod explore;
mod model;
mod report;
mod runner;
mod seeded;
mod space;

pub use action::{Action, Advance, Target};
pub use choice::{ActionKind, Case, Choice};
pub use error::ExploreError;
pub use explore::Explore;
pub use icedwright::Seed;
pub use model::{Model, ModelDriver, ModelExplore};
pub use report::{ExploreFailure, ExploreReport, RegressionFile, SavedCase};
pub use seeded::{SEED_VARIABLE, seeded};
