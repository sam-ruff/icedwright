#[derive(Debug, Clone, Copy, icedwright_probe::TestId)]
enum Upper {
    #[test_id("Save")]
    Save,
}

#[derive(Debug, Clone, Copy, icedwright_probe::TestId)]
enum Space {
    #[test_id("new item")]
    NewItem,
}

#[derive(Debug, Clone, Copy, icedwright_probe::TestId)]
enum InTemplate {
    #[test_id("Row {0}")]
    Row(u32),
}

fn main() {}
