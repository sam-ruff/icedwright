// The report of an audit run on a harness must be looked at; `assert` is the form that fails.
#![deny(unused_must_use)]

use icedwright::{Harness, TestProgram};
use icedwright_audit::Audit;

fn audit<P: TestProgram>(ui: &mut Harness<P>) -> icedwright::Result {
    Audit::wcag22_aa().run(ui)?;
    Ok(())
}

fn main() {}
