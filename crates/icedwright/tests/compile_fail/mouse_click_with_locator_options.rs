// `Mouse::click` has no target, so it takes `MouseClick`, which has no trial, force, timeout
// or position; a locator's `Click` is not accepted.

use icedwright::prelude::*;
use icedwright::units::Point;

fn click(ui: &mut Harness<impl TestProgram>) -> icedwright::Result {
    ui.mouse()
        .click(Logical(Point::new(1.0, 2.0)), Click::new().trial())?;
    Ok(())
}

fn trial(ui: &mut Harness<impl TestProgram>) -> icedwright::Result {
    ui.mouse()
        .click(Logical(Point::new(1.0, 2.0)), MouseClick::new().trial())?;
    Ok(())
}

fn main() {}
