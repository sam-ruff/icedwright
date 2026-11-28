//! The harness every `counter` suite starts from.

use counter::{Counter, Message};
use icedwright::prelude::*;

/// The counter at boot.
pub fn harness() -> icedwright::Result<Harness<impl TestProgram<State = Counter, Message = Message>>>
{
    Harness::new(counter::program())
}
