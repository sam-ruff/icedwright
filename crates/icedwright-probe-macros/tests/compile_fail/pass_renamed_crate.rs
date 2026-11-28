//! The derives reach the probe through a re-export when told where it is.

mod reexport {
    pub mod probe {
        pub use icedwright_probe::*;
    }
}

#[derive(Debug, Clone, Copy, icedwright_probe::TestId, icedwright_probe::Messages)]
#[icedwright_probe(crate = crate::reexport::probe)]
enum Ids {
    Save,
    #[test_id("row-{0}")]
    Row(u32),
}

#[derive(Debug, Clone, icedwright_probe::Messages)]
#[icedwright_probe(crate = "crate::reexport::probe")]
enum Message {
    #[messages(nested)]
    Ids(Ids),
}

fn main() {
    use reexport::probe::{Messages, TestId};
    assert_eq!(Ids::Row(2).test_id(), "row-2");
    assert_eq!(Ids::Save.variant_index(), 0);
    assert_eq!(Message::variants().len(), 2);
    let _ = Message::Ids(Ids::Save);
}
