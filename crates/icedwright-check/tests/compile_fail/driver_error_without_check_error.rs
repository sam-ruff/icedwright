use std::time::{Duration, Instant};

use icedwright_check::{Driver, Waited};
use icedwright_semantics::SemanticTree;

struct App(SemanticTree);

impl Driver for App {
    type Error = String;
    type Instant = Instant;
    type Duration = Duration;
    type RealInstant = Instant;

    fn settle(&mut self) -> Result<(), String> {
        Ok(())
    }

    fn tree(&mut self) -> Result<&SemanticTree, String> {
        Ok(&self.0)
    }

    fn now(&self) -> Instant {
        unimplemented!()
    }

    fn deadline(&self, _after: Duration) -> Instant {
        unimplemented!()
    }

    fn real_now(&self) -> Instant {
        unimplemented!()
    }

    fn wait(&mut self, _deadline: Instant, _began: Instant) -> Result<Waited<Instant>, String> {
        unimplemented!()
    }
}

fn main() {}
