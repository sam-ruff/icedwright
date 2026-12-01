//! What an icedwright trace, test run and coverage file say, worked out once for every tool
//! that shows them: studio draws it and `cargo icedwright` prints it.
//!
//! A [`trace::TraceInfo`] is a trace with every tree parsed and every step's target resolved;
//! [`step`] names and describes each step, [`failure`] reads failure reports, [`locate`]
//! suggests locators for a node and resolves typed ones, [`runner`] builds and reads
//! `cargo nextest` commands, [`coverage`] splits a coverage file into what was exercised
//! and what was missed, and [`out_dir`] works out where icedwright writes.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

pub mod coverage;
mod error;
pub mod failure;
#[cfg(any(test, feature = "fixture"))]
#[doc(hidden)]
pub mod fixture;
pub mod frame;
pub mod locate;
pub mod marks;
pub mod out_dir;
pub mod parallel;
pub mod runner;
pub mod step;
pub mod trace;

pub use error::InsightError;
