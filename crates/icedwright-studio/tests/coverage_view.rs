//! The coverage view, driven through icedwright on a fixture merged report.

mod common;

use std::path::PathBuf;

use icedwright::prelude::*;
use icedwright_studio::StartMode;

fn fixture() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/coverage-merged.json")
}

// milestone: Audits and exploration
#[test]
fn a_merged_report_shows_what_was_exercised_and_what_was_missed() -> icedwright::Result {
    let mut ui = common::studio(
        common::services(Vec::new(), common::no_app(), None),
        StartMode::Coverage(fixture()),
        common::DESKTOP,
    )?;
    expect(
        ui.get_by_role(role::Status)
            .name("3 of 5 message variants produced"),
    )
    .to_be_visible()?;
    let produced = get_by_role(role::List)
        .name("Variants produced")
        .get_by_role(role::ListItem);
    expect(ui.locate(produced.clone())).to_have_count(3)?;
    expect(ui.locate(produced.name("InputChanged x32"))).to_be_visible()?;
    let unproduced = get_by_role(role::List)
        .name("Variants not produced")
        .get_by_role(role::ListItem);
    expect(ui.locate(unproduced.clone().nth(0))).to_have_text("ClearDone")?;
    expect(ui.locate(unproduced.nth(1))).to_have_text("Delete")?;
    expect(
        ui.get_by_role(role::Status)
            .name("3 of 5 interactive nodes acted on"),
    )
    .to_be_visible()?;
    expect(ui.get_by_text("6 nodes seen in all")).to_be_visible()?;
    expect(
        ui.get_by_role(role::ProgressIndicator)
            .name("3 of 5 message variants produced"),
    )
    .to_be_visible()?;
    let acted = get_by_role(role::List)
        .name("Nodes acted on")
        .get_by_role(role::ListItem);
    expect(ui.locate(acted.name("window \"Todo\" / textbox \"New todo\" (fill)")))
        .to_be_visible()?;
    let missed = get_by_role(role::List)
        .name("Nodes not acted on")
        .get_by_role(role::ListItem);
    expect(ui.locate(missed.clone())).to_have_count(2)?;
    expect(ui.locate(missed.name("window \"Todo\" / button \"Clear done\""))).to_be_visible()?;
    Ok(())
}

// milestone: Audits and exploration
#[test]
fn a_coverage_file_opens_from_the_field_and_a_missing_one_is_reported() -> icedwright::Result {
    let mut ui = common::studio(
        common::services(Vec::new(), common::no_app(), None),
        StartMode::Empty,
        common::DESKTOP,
    )?;
    ui.locate(common::mode("Coverage")).click()?;
    ui.get_by_role(role::TextBox)
        .name("Coverage file")
        .fill("/nonexistent/coverage-merged.json")?;
    ui.get_by_role(role::Button).name("Open").click()?;
    expect(ui.get_by_role(role::Alert))
        .to_contain_text(TextMatch::contains("/nonexistent/coverage-merged.json"))?;
    let path = fixture().display().to_string();
    ui.get_by_role(role::TextBox)
        .name("Coverage file")
        .fill(path.as_str())?;
    ui.get_by_role(role::Button).name("Open").click()?;
    expect(ui.get_by_role(role::Region).name("Semantic nodes")).to_be_visible()?;
    Ok(())
}
