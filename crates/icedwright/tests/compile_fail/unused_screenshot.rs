// Screenshot options, captures and comparisons must be used.
#![deny(unused_must_use)]

use icedwright::{Caret, Harness, Screenshot, TestProgram};

fn check<P: TestProgram>(harness: &mut Harness<P>) {
    Screenshot::new().caret(Caret::Show);
    harness.capture(&Screenshot::new());
    harness.to_match_image("board", &Screenshot::new());
}

fn main() {}
