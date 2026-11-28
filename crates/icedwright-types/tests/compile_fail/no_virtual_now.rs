use std::time::Duration;

use icedwright_types::VirtualInstant;

fn main() {
    let _ = VirtualInstant::now();
    let _ = VirtualInstant(Duration::ZERO);
}
