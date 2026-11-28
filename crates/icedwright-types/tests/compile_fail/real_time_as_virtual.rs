use std::time::{Duration, Instant};

use icedwright_types::{VirtualDuration, VirtualInstant};

fn advance_to(_: VirtualInstant) {}
fn frame_interval(_: VirtualDuration) {}

fn main() {
    advance_to(Instant::now());
    let _: VirtualInstant = Instant::now().into();
    frame_interval(Duration::from_millis(16));
}
