// Every allow carries the reason the report shows.
use icedwright_audit::{Audit, Rule};

fn main() {
    let _audit = Audit::wcag22_aa().allow(Rule::TargetSize);
}
