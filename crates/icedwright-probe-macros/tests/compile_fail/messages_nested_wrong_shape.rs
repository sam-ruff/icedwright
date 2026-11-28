#[derive(Debug, Clone, icedwright_probe::Messages)]
enum Unit {
    #[messages(nested)]
    Save,
}

#[derive(Debug, Clone, icedwright_probe::Messages)]
enum Pair {
    #[messages(nested)]
    Both(Unit, Unit),
}

fn main() {}
