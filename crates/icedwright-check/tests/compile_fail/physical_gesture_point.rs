use std::num::NonZeroU16;

use icedwright_check::Gesture;
use icedwright_types::{Physical, Point};

fn main() {
    let _ = Gesture::Move {
        to: Physical::new(Point::new(10.0, 10.0)),
        steps: NonZeroU16::MIN,
    };
}
