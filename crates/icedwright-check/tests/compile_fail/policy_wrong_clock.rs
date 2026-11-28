use std::time::Duration;

use icedwright_check::{CheckError, Driver, RetryPolicy, Waited};
use icedwright_semantics::SemanticTree;
use icedwright_types::{VirtualDuration, VirtualInstant};

struct Harness(SemanticTree, VirtualInstant);

impl Driver for Harness {
    type Error = CheckError;
    type Instant = VirtualInstant;
    type Duration = VirtualDuration;
    type RealInstant = ();

    fn settle(&mut self) -> Result<(), CheckError> {
        Ok(())
    }

    fn tree(&mut self) -> Result<&SemanticTree, CheckError> {
        Ok(&self.0)
    }

    fn now(&self) -> VirtualInstant {
        self.1
    }

    fn deadline(&self, after: VirtualDuration) -> VirtualInstant {
        self.1 + after
    }

    fn real_now(&self) {}

    fn wait(&mut self, deadline: VirtualInstant, (): ()) -> Result<Waited<VirtualInstant>, CheckError> {
        Ok(Waited {
            at: deadline,
            idle_since: None,
            external: Vec::new(),
            ceiling_reached: false,
        })
    }
}

fn main() {
    // A driver on virtual time takes virtual durations only.
    let _ = RetryPolicy::<Harness>::new(Duration::from_secs(5));
}
