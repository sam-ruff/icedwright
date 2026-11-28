// A report dropped without being looked at is an error, so `audit.evaluate(..)?;` cannot
// silently pass a failing audit.
#![deny(unused_must_use)]

use icedwright_audit::{Audit, AuditError, AuditInput};
use icedwright_semantics::SemanticTree;

fn audit(tree: &SemanticTree) -> Result<(), AuditError> {
    Audit::wcag22_aa().evaluate(&AuditInput::new(tree))?;
    Ok(())
}

fn main() {
    let _ = audit(&SemanticTree::default());
}
