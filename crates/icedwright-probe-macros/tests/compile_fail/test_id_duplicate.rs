#[derive(Debug, Clone, Copy, icedwright_probe::TestId)]
enum Ids {
    Search,
    #[test_id("search")]
    SearchBox,
}

fn main() {}
