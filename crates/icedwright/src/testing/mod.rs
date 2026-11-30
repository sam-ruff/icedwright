//! The test runner surface: fixtures, the run matrix's axes, message coverage files and
//! component tests, and what `#[icedwright::test]` expands to.

mod builtin;
mod coverage;
mod environment;
mod fixture;
pub mod matrix;
mod mount;
#[doc(hidden)]
pub mod support;

pub use builtin::{InvalidSeed, Seed, TempDir, resolve_out_dir};
pub use coverage::{CoverageFile, MessageCoverageFile, NodeCoverage};
pub use environment::{Environment, Varies};
pub use fixture::{Fixture, FixtureError, FixtureSet, RuntimeRef, Stage, TestOutcome};
pub use mount::{Mount, MountProgram};

#[cfg(test)]
mod tests;
