#[derive(Debug, Clone, Copy, icedwright_probe::TestId)]
enum Ids {
    #[test_id("delete-{1}")]
    Delete(u32),
    #[test_id("cell-{row}.{column}")]
    Cell { row: u32, col: u32 },
}

fn main() {}
