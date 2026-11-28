use icedwright_check::Rgba;
use icedwright_semantics::{SemanticTree, TreeBuilder};
use icedwright_types::{ScaleFactor, role};

use super::{TestResult, frame, frame_at, rect, run, window};
use crate::{AuditInput, Measurement, Rule, contrast_ratio, relative_luminance};

fn grey(value: u8) -> Rgba {
    Rgba::rgb(value, value, value)
}

/// One line of text across a 40 by 20 window.
fn text_tree(size: Option<f32>) -> SemanticTree {
    let builder = TreeBuilder::window("Notes").size(40.0, 20.0);
    match size {
        Some(size) => builder
            .generic(|g| {
                g.text_size(size)
                    .bounds(0.0, 0.0, 40.0, 20.0)
                    .text_at("Hello", rect(0.0, 0.0, 40.0, 20.0))
            })
            .build(),
        None => builder.text_at("Hello", rect(0.0, 0.0, 40.0, 20.0)).build(),
    }
}

/// White, with a block of `ink` standing in for the glyphs.
fn glyphs(ink: Rgba) -> impl Fn(u32, u32) -> Rgba {
    move |x, y| {
        if (10..20).contains(&x) && (5..15).contains(&y) {
            ink
        } else {
            Rgba::WHITE
        }
    }
}

#[test]
fn luminance_and_ratios_follow_wcag() {
    assert!((relative_luminance(Rgba::WHITE) - 1.0).abs() < 1e-6);
    assert!(relative_luminance(Rgba::BLACK).abs() < 1e-6);
    assert!((contrast_ratio(Rgba::BLACK, Rgba::WHITE) - 21.0).abs() < 1e-3);
    assert!((contrast_ratio(grey(0x76), Rgba::WHITE) - 4.54).abs() < 0.01);
    assert!((contrast_ratio(grey(0x77), Rgba::WHITE) - 4.48).abs() < 0.01);
    assert_eq!(
        contrast_ratio(grey(0x77), Rgba::WHITE),
        contrast_ratio(Rgba::WHITE, grey(0x77))
    );
}

#[test]
fn text_at_4_54_passes_and_at_4_48_fails() {
    let tree = text_tree(None);
    let window = window(&tree);
    let passing = frame(40, 20, glyphs(grey(0x76)));
    let input = AuditInput::new(&tree).frame(window, &passing);
    assert!(run(Rule::TextContrast, &input).findings.is_empty());

    let failing = frame(40, 20, glyphs(grey(0x77)));
    let input = AuditInput::new(&tree).frame(window, &failing);
    let findings = run(Rule::TextContrast, &input).findings;
    assert_eq!(findings.len(), 1, "{findings:#?}");
    let Some(Measurement::Contrast {
        ratio,
        required,
        foreground,
        background,
        scale,
    }) = findings.first().and_then(|f| f.measured.clone())
    else {
        panic!("no measurement in {findings:#?}");
    };
    assert!((ratio - 4.48).abs() < 0.01);
    assert_eq!(required, 4.5);
    assert_eq!((foreground, background), (grey(0x77), Rgba::WHITE));
    assert_eq!(scale, ScaleFactor::ONE);
    assert_eq!(
        findings.first().map(|f| f.message.as_str()),
        Some(
            "text \"Hello\" is text of unknown size, held to the normal-text ratio, with a contrast of 4.48:1, below 4.5:1"
        )
    );
}

#[test]
fn large_text_needs_only_3_to_1() {
    let ink = grey(0x92);
    let ratio = contrast_ratio(ink, Rgba::WHITE);
    assert!((3.0..4.5).contains(&ratio), "{ratio}");
    let pixels = frame(40, 20, glyphs(ink));

    let large = text_tree(Some(30.0));
    let input = AuditInput::new(&large).frame(window(&large), &pixels);
    assert!(run(Rule::TextContrast, &input).findings.is_empty());

    let small = text_tree(Some(14.0));
    let input = AuditInput::new(&small).frame(window(&small), &pixels);
    assert_eq!(run(Rule::TextContrast, &input).findings.len(), 1);
}

#[test]
fn a_gradient_is_indeterminate_not_a_failure() {
    let tree = text_tree(None);
    let gradient = frame(40, 20, |x, y| Rgba::rgb((x * 6) as u8, (y * 12) as u8, 90));
    let input = AuditInput::new(&tree).frame(window(&tree), &gradient);
    assert!(run(Rule::TextContrast, &input).findings.is_empty());
    let findings = run(Rule::ContrastIndeterminate, &input).findings;
    assert_eq!(findings.len(), 1, "{findings:#?}");
    assert!(matches!(
        findings.first().and_then(|f| f.measured.clone()),
        Some(Measurement::Background { share, .. }) if share < 0.4
    ));

    let flat = frame(40, 20, glyphs(Rgba::BLACK));
    let input = AuditInput::new(&tree).frame(window(&tree), &flat);
    assert!(run(Rule::ContrastIndeterminate, &input).findings.is_empty());
}

#[test]
fn contrast_is_measured_at_the_frame_scale() {
    let tree = text_tree(None);
    let ink = grey(0x77);
    let pixels = frame_at(80, 40, ScaleFactor::TWO, |x, y| glyphs(ink)(x / 2, y / 2));
    let input = AuditInput::new(&tree).frame(window(&tree), &pixels);
    let findings = run(Rule::TextContrast, &input).findings;
    assert!(matches!(
        findings.first().and_then(|f| f.measured.clone()),
        Some(Measurement::Contrast { scale, .. }) if scale == ScaleFactor::TWO
    ));
}

#[test]
fn text_in_a_disabled_control_is_exempt() {
    let tree = TreeBuilder::window("Form")
        .size(40.0, 20.0)
        .child(role::Button, "Hello", |b| {
            b.disabled(true).bounds(0.0, 0.0, 40.0, 20.0)
        })
        .build();
    let pixels = frame(40, 20, glyphs(grey(0xcc)));
    let input = AuditInput::new(&tree).frame(window(&tree), &pixels);
    assert!(run(Rule::TextContrast, &input).findings.is_empty());
}

fn button_tree() -> SemanticTree {
    TreeBuilder::window("Form")
        .size(40.0, 20.0)
        .child(role::Button, "Go", |b| b.bounds(10.0, 5.0, 20.0, 10.0))
        .build()
}

fn button(fill: Rgba, border: Rgba) -> impl Fn(u32, u32) -> Rgba {
    move |x, y| {
        let inside = (10..30).contains(&x) && (5..15).contains(&y);
        let edge = x == 10 || x == 29 || y == 5 || y == 14;
        match (inside, edge) {
            (true, true) => border,
            (true, false) => fill,
            _ => Rgba::WHITE,
        }
    }
}

#[test]
fn a_control_needs_a_fill_or_boundary_at_3_to_1() -> TestResult {
    let tree = button_tree();
    let window = window(&tree);

    let faint = frame(40, 20, button(grey(0xf0), grey(0xe0)));
    let input = AuditInput::new(&tree).frame(window, &faint);
    let findings = run(Rule::ControlContrast, &input).findings;
    assert_eq!(findings.len(), 1, "{findings:#?}");
    assert!(matches!(
        findings.first().and_then(|f| f.measured.clone()),
        Some(Measurement::Contrast { ratio, foreground, background, .. })
            if ratio < 3.0 && foreground == grey(0xe0) && background == Rgba::WHITE
    ));

    let bordered = frame(40, 20, button(Rgba::WHITE, grey(0x76)));
    let input = AuditInput::new(&tree).frame(window, &bordered);
    assert!(run(Rule::ControlContrast, &input).findings.is_empty());

    let filled = frame(40, 20, button(grey(0x40), grey(0x40)));
    let input = AuditInput::new(&tree).frame(window, &filled);
    assert!(run(Rule::ControlContrast, &input).findings.is_empty());
    Ok(())
}

#[test]
fn frame_rules_without_a_frame_are_skipped() {
    let tree = button_tree();
    let report = run(Rule::TextContrast, &AuditInput::new(&tree));
    assert!(report.findings.is_empty());
    assert_eq!(report.skipped.len(), 1);
    assert!(
        report
            .to_string()
            .contains("text-contrast: needs a rendered frame")
    );
}
