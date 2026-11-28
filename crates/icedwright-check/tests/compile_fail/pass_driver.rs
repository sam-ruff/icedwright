use std::time::Duration;

use icedwright_check::assertion::Assertion;
use icedwright_check::{CheckError, Driver, RetryPolicy, Waited, retry};
use icedwright_locator::{Scope, get_by_role, role};
use icedwright_semantics::SemanticTree;
use icedwright_types::{VirtualDuration, VirtualInstant};

struct Harness {
    tree: SemanticTree,
    now: VirtualInstant,
}

impl Driver for Harness {
    type Error = CheckError;
    type Instant = VirtualInstant;
    type Duration = VirtualDuration;
    type RealInstant = ();

    fn settle(&mut self) -> Result<(), CheckError> {
        Ok(())
    }

    fn tree(&mut self) -> Result<&SemanticTree, CheckError> {
        Ok(&self.tree)
    }

    fn now(&self) -> VirtualInstant {
        self.now
    }

    fn deadline(&self, after: VirtualDuration) -> VirtualInstant {
        self.now + after
    }

    fn real_now(&self) {}

    fn wait(&mut self, deadline: VirtualInstant, (): ()) -> Result<Waited<VirtualInstant>, CheckError> {
        self.now = deadline;
        Ok(Waited {
            at: deadline,
            idle_since: Some(deadline),
            external: Vec::new(),
            ceiling_reached: false,
        })
    }
}

fn main() {
    let mut harness = Harness {
        tree: SemanticTree::default(),
        now: VirtualInstant::__from_offset(VirtualDuration::ZERO),
    };
    let locator = get_by_role(role::Button).name("Save").any_role();
    let policy = RetryPolicy::<Harness>::new(Duration::from_secs(5).into());
    let evaluate = |tree: &SemanticTree| Assertion::Hidden.evaluate(tree, &locator);
    let _ = retry(&mut harness, "to_be_hidden", &evaluate, &policy);
}
