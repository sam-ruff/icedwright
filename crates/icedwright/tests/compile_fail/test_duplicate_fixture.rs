// A fixture is built once per test, so a test takes it once.

use icedwright::{Seed, TempDir};

#[icedwright::test]
fn twice(dir: &TempDir, seed: Seed, again: &TempDir) {
    let _ = (dir, seed, again);
}

fn main() {}
