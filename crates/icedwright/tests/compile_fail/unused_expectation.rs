// An expectation that is built and never checked, or checked and never used, is an error under
// deny(unused_must_use), as is a message expectation narrowed and dropped.
#![deny(unused_must_use)]

use icedwright::prelude::*;

fn unused(ui: &mut Harness<impl TestProgram>) {
    expect(ui.get_by_text("Saved"));
    expect(ui.get_by_text("Saved")).to_be_visible();
    let mark = ui.mark();
    ui.expect_messages().since(mark);
    ui.expect_tasks();
}

fn main() {}
