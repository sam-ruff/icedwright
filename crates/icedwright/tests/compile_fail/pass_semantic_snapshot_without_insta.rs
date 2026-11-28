// A crate that depends on icedwright alone can write semantic snapshots, file and inline.
use icedwright::prelude::*;

fn check<P: TestProgram>(ui: &mut Harness<P>) -> icedwright::Result {
    assert_semantic_snapshot!(ui.get_by_role(role::List));
    assert_semantic_snapshot!("named", ui.get_by_role(role::List));
    assert_semantic_snapshot!(ui.get_by_role(role::List), @"- list");
    assert_semantic_snapshot!(
        ui.get_by_role(role::List),
        &SemanticOptions::new().per_theme(true)
    );
    Ok(())
}

fn main() {}
