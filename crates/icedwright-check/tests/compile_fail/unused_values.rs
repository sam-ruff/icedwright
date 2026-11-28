#![deny(unused_must_use)]

use icedwright_check::actionability::{ActionKind, ActionRequest};
use icedwright_check::{ActionReport, Gesture, KeyboardLayout};

fn main() {
    Gesture::Commit(String::new());
    ActionRequest::new(ActionKind::Click);
    KeyboardLayout::uk();
    ActionReport::default();
}
