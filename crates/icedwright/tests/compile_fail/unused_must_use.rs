// Harnesses, configs, builders, window and task handles and waits must be used.
#![deny(unused_must_use)]

use icedwright::{Harness, HarnessConfig, TestProgram};

fn check<P: TestProgram>(program: P, harness: &mut Harness<P>) {
    Harness::builder(program);
    HarnessConfig::<P>::default().size((800.0, 600.0));
    harness.main_window();
    harness.tasks();
    harness.get_by_text("Saved");
    harness.wait_for_external();
}

fn main() {}
