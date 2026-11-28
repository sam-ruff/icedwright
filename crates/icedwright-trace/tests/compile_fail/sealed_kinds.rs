use icedwright_trace::{Media, RawId};

#[derive(Clone, Copy)]
struct MyId(u64);

impl RawId for MyId {
    type Ordinal = u32;

    fn __slot(self) -> (usize, u64) {
        (0, self.0)
    }

    fn __ordinal(index: u32) -> u32 {
        index
    }
}

enum Svg {}

impl Media for Svg {
    const EXTENSION: &'static str = "svg";
}

fn main() {}
