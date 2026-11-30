// A hang window of zero would fail every step at once, so `HangAfter::After` takes a
// `HangWindow`, which is built only from a non-zero count or checked at run time.

use std::time::Duration;

use icedwright::prelude::*;

fn zero() -> HangAfter {
    HangAfter::After(Duration::ZERO)
}

fn by_hand() -> HangWindow {
    HangWindow(Duration::ZERO)
}

fn main() {}
