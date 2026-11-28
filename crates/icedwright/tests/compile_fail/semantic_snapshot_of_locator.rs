// A semantic snapshot is of a handle bound to a harness, never of a pure locator.
use icedwright::prelude::*;

fn check() -> icedwright::Result {
    let list = sel!("role=list");
    assert_semantic_snapshot!(list);
    Ok(())
}

fn main() {
    let _ = check;
}
