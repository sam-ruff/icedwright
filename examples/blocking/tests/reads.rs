//! Blocking work: two `spawn_blocking` reads and one `tokio::fs` read started by one click are
//! all finished when the click returns, and arrive in spawn order in every fresh harness.

mod common;

use blocking::Source;
use icedwright::prelude::*;

const EXPECTED: [&str; 3] = [
    "Large read: 4194304 bytes",
    "Small read: 16 bytes",
    "Async read: 1024 bytes",
];

// --8<-- [start:click-returns]
// milestone: Core
#[test]
fn every_read_is_done_when_the_click_returns() -> icedwright::Result {
    let dir = common::seeded_dir()?;
    let mut h = common::harness(dir.path())?;
    let before = h.now();
    h.get_by_role(role::Button).name("Start").click()?;
    assert_eq!(h.state().running(), 0);
    assert_eq!(h.state().arrived().len(), Source::ALL.len());
    assert_eq!(h.now(), before, "blocking work takes no virtual time");
    expect(h.get_by_role(role::Button).name("Start")).to_be_enabled()?;
    Ok(())
}
// --8<-- [end:click-returns]

// --8<-- [start:spawn-order]
// milestone: Core
#[test]
fn twenty_fresh_harnesses_show_the_reads_in_spawn_order() -> icedwright::Result {
    let dir = common::seeded_dir()?;
    for _ in 0..20 {
        let mut h = common::harness(dir.path())?;
        h.get_by_role(role::Button).name("Start").click()?;
        let order: Vec<Source> = h.state().arrived().iter().map(|read| read.source).collect();
        assert_eq!(order, Source::ALL);
        expect(
            h.get_by_role(role::List)
                .name("Results")
                .get_by_role(role::Text),
        )
        .to_have_texts(EXPECTED)?;
    }
    Ok(())
}
// --8<-- [end:spawn-order]

// milestone: Core
#[test]
fn a_missing_file_is_shown_as_failed_in_its_place() -> icedwright::Result {
    let dir = common::seeded_dir()?;
    std::fs::remove_file(dir.path().join(Source::Small.file_name()))?;
    let mut h = common::harness(dir.path())?;
    h.get_by_role(role::Button).name("Start").click()?;
    let results = h.get_by_role(role::List).name("Results");
    expect(results.get_by_text(TextMatch::contains("Small read: failed"))).to_be_visible()?;
    let order: Vec<Source> = h.state().arrived().iter().map(|read| read.source).collect();
    assert_eq!(order, Source::ALL);
    Ok(())
}
