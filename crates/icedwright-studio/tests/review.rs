//! Review mode, driven through icedwright over an output directory seeded with two pending
//! visual snapshots, read and decided on through `icedwright::snapshot::review`.

mod common;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use icedwright::prelude::*;
use icedwright::snapshot::review::{FsPendingStore, PendingRecord, PendingStore as _};
use icedwright::testing::TempDir;
use icedwright_studio::StartMode;
use icedwright_studio::review::FsSnapshots;
use icedwright_trace::Png;
use icedwright_types::units::{Physical, ScaleFactor};
use icedwright_types::{Frame, Size};

const CHANGED: &str = "ui::reader reader@desktop-dark";
const NEW: &str = "ui::toast toast@desktop-light";

fn png(shade: u8) -> icedwright::Result<Vec<u8>> {
    let frame = Frame::new(
        vec![shade; 4 * 64 * 40],
        Physical::new(Size::new(64, 40)),
        ScaleFactor::new(1.0).map_err(icedwright::Error::other)?,
    )
    .map_err(icedwright::Error::other)?;
    let png = Png::encode(&frame).map_err(icedwright::Error::other)?;
    Ok(png.as_bytes().to_vec())
}

/// The output and source directories of a seeded review.
struct Seeded {
    root: TempDir,
}

impl Seeded {
    fn out(&self) -> PathBuf {
        self.root.path().join("out")
    }

    fn src(&self) -> PathBuf {
        self.root.path().join("src")
    }

    fn baseline(&self, name: &str) -> PathBuf {
        self.src()
            .join("tests/screenshots")
            .join(format!("{name}.png"))
    }
}

fn write(path: &Path, bytes: &[u8]) -> icedwright::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, bytes)?;
    Ok(())
}

/// A changed `reader` snapshot with a baseline, and a `toast` snapshot that has none, as a
/// failed comparison leaves them; and one `insta` snapshot waiting in the source tree. The
/// directory is the same on every run, since review mode shows its path.
fn seed(name: &str) -> icedwright::Result<Seeded> {
    let root = TempDir::at(std::env::temp_dir().join(format!("icedwright-studio-review-{name}")))?;
    let seeded = Seeded { root };
    let failed = seeded.out().join("snapshots-failed/studio");

    let reader = failed.join("ui/reader/reader@desktop-dark");
    let baseline = seeded.baseline("reader@desktop-dark");
    write(&baseline, &png(40)?)?;
    write(&reader.join("expected.png"), &png(40)?)?;
    write(&reader.join("actual.png"), &png(200)?)?;
    write(&reader.join("diff.png"), &png(255)?)?;
    let hash = FsPendingStore::new(&seeded.out()).baseline_hash(&baseline)?;
    let record = PendingRecord {
        baseline,
        test: "ui::reader".to_owned(),
        snapshot: "reader@desktop-dark".to_owned(),
        variant: "desktop-dark".to_owned(),
        kind: "changed".to_owned(),
        changed: Some(31),
        total: Some(1000),
        max_diff_pixels: 0,
        max_diff_ratio: 0.01,
        baseline_hash: hash,
    };
    write(
        &reader.join("pending.json"),
        serde_json::to_string(&record)
            .map_err(icedwright::Error::other)?
            .as_bytes(),
    )?;

    let toast = failed.join("ui/toast/toast@desktop-light");
    write(&toast.join("actual.png"), &png(120)?)?;
    let record = PendingRecord {
        baseline: seeded.baseline("toast@desktop-light"),
        test: "ui::toast".to_owned(),
        snapshot: "toast@desktop-light".to_owned(),
        variant: "desktop-light".to_owned(),
        kind: "new".to_owned(),
        changed: None,
        total: None,
        max_diff_pixels: 0,
        max_diff_ratio: 0.01,
        baseline_hash: None,
    };
    write(
        &toast.join("pending.json"),
        serde_json::to_string(&record)
            .map_err(icedwright::Error::other)?
            .as_bytes(),
    )?;

    write(&seeded.src().join("tests/snapshots/ui__tree.snap.new"), b"")?;
    Ok(seeded)
}

fn review(
    seeded: &Seeded,
    ci: bool,
) -> icedwright::Result<
    Harness<
        impl TestProgram<State = icedwright_studio::Studio, Message = icedwright_studio::Message>,
    >,
> {
    let mut services = common::services(Vec::new(), common::no_app(), None);
    services.snapshots = Arc::new(FsSnapshots::new(seeded.out(), seeded.src(), ci));
    common::studio(
        services,
        StartMode::Review(Some(seeded.out())),
        common::DESKTOP,
    )
}

fn pending_rows() -> Locator {
    get_by_role(role::List)
        .name("Pending snapshots")
        .get_by_role(role::ListItem)
        .any_role()
}

// milestone: Traces and studio
#[test]
fn review_lists_visual_and_semantic_snapshots_with_their_images() -> icedwright::Result {
    let seeded = seed("lists")?;
    let mut ui = review(&seeded, false)?;
    expect(ui.locate(pending_rows())).to_have_count(2)?;
    expect(ui.get_by_role(role::ListItem).name(CHANGED)).to_be_selected()?;
    expect(
        ui.get_by_role(role::Alert)
            .name("1 semantic snapshot waits for cargo insta review"),
    )
    .to_be_visible()?;
    expect(ui.get_by_role(role::Status).name("2 pending")).to_be_visible()?;
    expect(
        ui.get_by_role(role::Status)
            .name("changed, score 0.031 > 0.010"),
    )
    .to_be_visible()?;
    expect(ui.get_by_role(role::Image).name("Baseline"))
        .to_have_accessible_description("Baseline")?;
    expect(ui.get_by_role(role::Image).name("Actual"))
        .to_have_accessible_description("Actual, with the diff over it")?;
    let overlay = get_by_role(role::ToggleButton).name("Show the diff over the actual image");
    expect(ui.locate(overlay.clone())).to_be_pressed()?;
    ui.locate(overlay).click()?;
    expect(ui.get_by_role(role::Image).name("Actual")).to_have_accessible_description("Actual")?;
    ui.get_by_role(role::ListItem).name(NEW).click()?;
    expect(ui.get_by_role(role::ListItem).name(NEW)).to_be_selected()?;
    expect(ui.get_by_role(role::Image).name("Baseline"))
        .to_have_accessible_description("No baseline yet")?;
    expect(ui.get_by_role(role::Status).name("new, no baseline")).to_be_visible()?;
    Ok(())
}

// milestone: Traces and studio
#[test]
fn accepting_one_and_rejecting_the_other_writes_only_the_first_baseline() -> icedwright::Result {
    let seeded = seed("decides")?;
    let mut ui = review(&seeded, false)?;
    expect(ui.locate(pending_rows())).to_have_count(2)?;
    ui.get_by_role(role::ListItem).name(NEW).click()?;
    ui.get_by_role(role::Button).name("Accept").click()?;
    expect(
        ui.get_by_role(role::Status)
            .name(format!("Accepted {NEW}").as_str()),
    )
    .to_be_visible()?;
    expect(ui.locate(pending_rows())).to_have_count(1)?;
    expect(ui.get_by_role(role::ListItem).name(CHANGED)).to_be_selected()?;
    ui.get_by_role(role::Button).name("Reject").click()?;
    expect(
        ui.get_by_role(role::Status)
            .name(format!("Rejected {CHANGED}").as_str()),
    )
    .to_be_visible()?;
    expect(ui.get_by_role(role::Heading).name("All snapshots match")).to_be_visible()?;
    expect(ui.get_by_role(role::Status).name("0 pending")).to_be_visible()?;

    assert_eq!(
        std::fs::read(seeded.baseline("toast@desktop-light"))?,
        png(120)?,
        "the accepted render is the new baseline"
    );
    assert_eq!(
        std::fs::read(seeded.baseline("reader@desktop-dark"))?,
        png(40)?,
        "the rejected snapshot leaves its baseline alone"
    );
    Ok(())
}

// milestone: Traces and studio
#[test]
fn accepting_with_ci_set_is_refused_and_the_snapshot_stays() -> icedwright::Result {
    let seeded = seed("ci")?;
    let mut ui = review(&seeded, true)?;
    expect(ui.locate(pending_rows())).to_have_count(2)?;
    ui.get_by_role(role::Button).name("Accept").click()?;
    expect(
        ui.get_by_role(role::Alert)
            .name(TextMatch::contains("CI set")),
    )
    .to_be_visible()?;
    expect(ui.locate(pending_rows())).to_have_count(2)?;
    assert_eq!(
        std::fs::read(seeded.baseline("reader@desktop-dark"))?,
        png(40)?
    );
    Ok(())
}

// milestone: Traces and studio
#[test]
fn a_baseline_changed_since_the_comparison_is_not_overwritten() -> icedwright::Result {
    let seeded = seed("changed")?;
    write(&seeded.baseline("reader@desktop-dark"), &png(90)?)?;
    let mut ui = review(&seeded, false)?;
    ui.get_by_role(role::Button).name("Accept").click()?;
    expect(
        ui.get_by_role(role::Alert)
            .name(TextMatch::contains("rerun the test")),
    )
    .to_be_visible()?;
    assert_eq!(
        std::fs::read(seeded.baseline("reader@desktop-dark"))?,
        png(90)?
    );
    Ok(())
}
