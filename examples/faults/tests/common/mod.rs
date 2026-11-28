//! The harness every `faults` suite starts from, and reading one rule's findings.

#![allow(dead_code, reason = "each suite uses its own subset of these helpers")]

use faults::{App, Faults, Message};
use icedwright::prelude::*;
use icedwright_audit::{Audit, AuditReport, Finding, Rule, RuleRef};

/// The app with `faults` planted.
pub fn harness(
    faults: Faults,
) -> icedwright::Result<Harness<impl TestProgram<State = App, Message = Message>>> {
    Harness::new(faults::program(faults))
}

/// The findings of one rule.
pub fn findings(report: &AuditReport, rule: Rule) -> Vec<&Finding> {
    report
        .findings
        .iter()
        .filter(|finding| finding.rule == RuleRef::Builtin(rule))
        .collect()
}

// --8<-- [start:audit-helper]
/// The report of `rule` alone on the app with `faults` planted.
pub fn audit(faults: Faults, rule: Rule) -> icedwright::Result<AuditReport> {
    let mut h = harness(faults)?;
    Ok(Audit::wcag22_aa()
        .only(&[rule])
        .probe_pointer(rule == Rule::UnannotatedControl)
        .run(&mut h)?)
}
// --8<-- [end:audit-helper]
