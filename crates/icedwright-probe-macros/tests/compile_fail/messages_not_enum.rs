#[derive(Debug, Clone, icedwright_probe::Messages)]
struct Message {
    title: String,
}

#[derive(Clone, Copy, icedwright_probe::Messages)]
union Either {
    a: u32,
    b: f32,
}

fn main() {}
