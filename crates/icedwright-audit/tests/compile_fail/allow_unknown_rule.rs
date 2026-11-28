// Rules are an enum, so a misspelt rule is a compile error rather than an allow that never
// matches.
use icedwright_audit::{Audit, Rule};

fn main() {
    let _audit = Audit::wcag22_aa().allow(Rule::TargetSise, "toolbar icons are 20px");
}
