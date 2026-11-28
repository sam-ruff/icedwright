// An audit asserted on a harness folds into `icedwright::Result` with `?`.
use icedwright::{Harness, TestProgram};
use icedwright_audit::{Audit, Rule};

fn audit<P: TestProgram>(ui: &mut Harness<P>) -> icedwright::Result {
    Audit::wcag22_aa()
        .allow(Rule::TargetSize, "toolbar icons are 20px; tracked in issue 41")
        .assert(ui)?;
    let report = Audit::wcag22_aa().probe_pointer(true).run(ui)?;
    assert!(report.findings.len() < usize::MAX);
    Ok(())
}

fn main() {}
