//! One audit per planted fault: each is found by its rule with its measurement, and the same
//! build without the fault passes that rule.

mod common;

use faults::Faults;
use icedwright::prelude::*;
use icedwright_audit::{Measurement, Rule};

const LABEL: &str = "window \"Faults\" / text \"Last saved a moment ago\"";

// --8<-- [start:contrast]
// milestone: Audits and exploration
#[test]
fn the_grey_label_fails_text_contrast_at_4_48() -> icedwright::Result {
    let report = common::audit(Faults::LOW_CONTRAST, Rule::TextContrast)?;
    let found: Vec<_> = common::findings(&report, Rule::TextContrast)
        .into_iter()
        .filter(|finding| finding.node.to_string() == LABEL)
        .collect();
    assert_eq!(found.len(), 1, "{report}");
    let Some(Measurement::Contrast {
        ratio, required, ..
    }) = found[0].measured
    else {
        return Err(icedwright::Error::other(std::io::Error::other(format!(
            "no contrast measured: {:?}",
            found[0].measured
        ))));
    };
    assert!((ratio - 4.48).abs() < 0.01, "{ratio}");
    assert!((required - 4.5).abs() < f32::EPSILON, "{required}");

    let fixed = common::audit(Faults::NONE, Rule::TextContrast)?;
    assert!(
        common::findings(&fixed, Rule::TextContrast)
            .iter()
            .all(|finding| finding.node.to_string() != LABEL),
        "{fixed}"
    );
    Ok(())
}
// --8<-- [end:contrast]

// milestone: Audits and exploration
#[test]
fn the_icon_button_with_no_name_is_an_unnamed_node_the_audit_flags() -> icedwright::Result {
    let mut h = common::harness(Faults::UNNAMED_ICON)?;
    let tree = h.tree()?;
    let unnamed = tree
        .iter()
        .filter(|node| node.role == Role::Button && node.name.is_none())
        .count();
    assert_eq!(unnamed, 1);
    let report = common::audit(Faults::UNNAMED_ICON, Rule::UnlabelledControl)?;
    assert_eq!(
        common::findings(&report, Rule::UnlabelledControl).len(),
        1,
        "{report}"
    );
    let fixed = common::audit(Faults::NONE, Rule::UnlabelledControl)?;
    assert!(fixed.findings.is_empty(), "{fixed}");
    Ok(())
}

// milestone: Audits and exploration
#[test]
fn the_small_target_measures_16_by_16_and_passes_on_its_spacing() -> icedwright::Result {
    let mut h = common::harness(Faults::SMALL_TARGET)?;
    let info = h.get_by_role(role::Button).name("Info").resolve()?;
    let bounds = info.node().map(|node| node.bounds);
    assert_eq!(
        bounds.map(|b| (b.width, b.height)),
        Some((16.0, 16.0)),
        "{bounds:?}"
    );
    let report = common::audit(Faults::SMALL_TARGET, Rule::TargetSize)?;
    let info = common::findings(&report, Rule::TargetSize)
        .into_iter()
        .filter(|finding| finding.message.contains("\"Info\""))
        .count();
    assert_eq!(
        info, 0,
        "8 px from its neighbours meets 2.5.8's spacing: {report}"
    );
    Ok(())
}

// milestone: Audits and exploration
#[test]
fn two_delete_buttons_in_one_row_share_a_name() -> icedwright::Result {
    let report = common::audit(Faults::DUPLICATE_NAMES, Rule::DuplicateName)?;
    let found = common::findings(&report, Rule::DuplicateName);
    assert!(!found.is_empty(), "{report}");
    assert!(
        found
            .iter()
            .all(|finding| finding.message.contains("Delete")),
        "{report}"
    );
    let fixed = common::audit(Faults::NONE, Rule::DuplicateName)?;
    assert!(fixed.findings.is_empty(), "{fixed}");
    Ok(())
}

// milestone: Audits and exploration
#[test]
fn the_plain_button_shows_a_pointer_and_has_no_role() -> icedwright::Result {
    let report = common::audit(Faults::PLAIN_BUTTON, Rule::UnannotatedControl)?;
    let found = common::findings(&report, Rule::UnannotatedControl);
    assert_eq!(found.len(), 1, "{report}");
    assert!(
        found[0].message.contains("a container showing \"Plain\""),
        "{report}"
    );
    let fixed = common::audit(Faults::NONE, Rule::UnannotatedControl)?;
    assert!(fixed.findings.is_empty(), "{fixed}");
    Ok(())
}

// milestone: Audits and exploration
#[test]
fn tab_that_moves_nothing_is_found_by_pressing_it() -> icedwright::Result {
    let report = common::audit(Faults::TAB_NOT_WIRED, Rule::TabMovesFocus)?;
    assert_eq!(
        common::findings(&report, Rule::TabMovesFocus).len(),
        1,
        "{report}"
    );
    let fixed = common::audit(Faults::NONE, Rule::TabMovesFocus)?;
    assert!(fixed.findings.is_empty(), "{fixed}");
    Ok(())
}
