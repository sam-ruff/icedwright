#[derive(Debug, Clone, Copy, icedwright_probe::TestId)]
struct Save;

#[derive(Clone, Copy, icedwright_probe::TestId)]
union Either {
    a: u32,
    b: f32,
}

fn main() {}
