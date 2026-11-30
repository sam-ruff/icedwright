use std::path::{Path, PathBuf};

use icedwright_check::snapshot::{DiffOptions, PixelMask, Rgba};
use icedwright_semantics::{Kind, OperationKind, TreeBuilder};
use icedwright_types::units::{Logical, Physical, ScaleFactor};
use icedwright_types::{Frame, Rect, Size, role};

use super::baseline::{Finish, Target, Verdict, judge, read_baseline, writes};
use super::env::{Runner, SnapshotEnv, UpdateMode};
use super::visual::{CaretKind, caret_kind, caret_plan, outline};
use super::{Caret, PngMetadata, SnapshotError, Variant, VisualKind, decode_png, encode_png};
use crate::testing::matrix::{Size as WindowSize, Theme};

fn frame(width: u32, height: u32, colour: [u8; 4], scale: ScaleFactor) -> Frame {
    let rgba = colour.repeat((width * height) as usize);
    Frame::new(rgba, Physical::new(Size::new(width, height)), scale).unwrap()
}

fn with_pixel(frame: &Frame, x: u32, y: u32, colour: [u8; 4]) -> Frame {
    let mut rgba = frame.rgba().to_vec();
    let at = ((y * frame.size().get().width + x) * 4) as usize;
    rgba[at..at + 4].copy_from_slice(&colour);
    Frame::new(rgba, frame.size(), frame.scale()).unwrap()
}

/// A fresh directory for one test, under the system temporary directory.
fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir()
        .join("icedwright-snapshot-tests")
        .join(format!("{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn env_at(root: &Path, update: UpdateMode, ci: bool) -> SnapshotEnv {
    SnapshotEnv {
        runner: Runner::ProcessPerTest,
        update,
        ci,
        out_dir: root.join("out"),
        manifest_dir: Some(root.join("crate")),
        crate_name: "app".to_owned(),
        binary: "looks".to_owned(),
        test: Some("ui::reader_looks_right".to_owned()),
    }
}

#[test]
fn png_round_trips_the_frame_and_its_text_chunks() {
    let original = with_pixel(
        &frame(3, 2, [10, 20, 30, 255], ScaleFactor::X1_25),
        1,
        1,
        [200, 0, 0, 128],
    );
    let metadata = PngMetadata::new()
        .with(PngMetadata::RENDERER, "tiny-skia")
        .with(PngMetadata::THEME, "dark")
        .with(PngMetadata::FONTS, "0123456789abcdef");
    let bytes = encode_png(&original, &metadata).unwrap();
    let (decoded, read) = decode_png(&bytes).unwrap();
    assert_eq!(decoded, original);
    assert_eq!(read.get(PngMetadata::RENDERER), Some("tiny-skia"));
    assert_eq!(read.get(PngMetadata::THEME), Some("dark"));
    assert_eq!(read.get(PngMetadata::FONTS), Some("0123456789abcdef"));
    assert_eq!(read.get(PngMetadata::SCALE), Some("1.25"));
}

#[test]
fn garbage_is_not_a_png() {
    assert!(matches!(
        decode_png(b"not a png"),
        Err(SnapshotError::Png {
            action: "decoded",
            ..
        })
    ));
}

#[test]
fn file_names_carry_only_the_dimensions_varied() {
    assert_eq!(Variant::new().file_stem("reader"), "reader");
    let full = Variant::new()
        .theme(Theme::Dark)
        .size(WindowSize::Phone)
        .scale(ScaleFactor::TWO);
    assert_eq!(full.file_stem("reader"), "reader@dark-phone-2x");
    let custom = Variant::new()
        .size(WindowSize::Custom(1024, 700))
        .scale(ScaleFactor::X1_25);
    assert_eq!(custom.file_stem("toolbar"), "toolbar@w1024h700-1.25x");
    assert_eq!(full.semantic_suffix(false), "phone");
    assert_eq!(full.semantic_suffix(true), "dark-phone");
    assert_eq!(
        Variant::new().theme(Theme::Light).semantic_suffix(false),
        ""
    );
}

fn configured<P: crate::TestProgram>(_program: &P, variant: Variant) -> crate::HarnessConfig<P> {
    crate::HarnessConfig::default().variant(variant)
}

#[test]
fn a_variant_configures_the_harness() {
    fn update(_: &mut (), _: ()) {}
    fn view(_: &()) -> iced::Element<'_, ()> {
        iced::widget::text("x").into()
    }
    let program = iced::application(|| (), update, view);
    let config = configured(
        &program,
        Variant::new()
            .theme(Theme::Dark)
            .size(WindowSize::Phone)
            .scale(ScaleFactor::TWO),
    );
    assert_eq!(config.system_theme, iced_core::theme::Mode::Dark);
    assert_eq!(config.size, Some(Logical(Size::new(360.0, 780.0))));
    assert_eq!(config.scale_factor, ScaleFactor::TWO);
    assert_eq!(config.variant.to_string(), "dark-phone-2x");
}

#[test]
fn baselines_live_under_the_test_crate_and_failures_under_the_out_dir() {
    let root = Path::new("/work");
    let env = env_at(root, UpdateMode::Review, false);
    let variant = Variant::new().theme(Theme::Light).size(WindowSize::Desktop);
    let target = Target::new(&env, "reader", &variant).unwrap();
    assert_eq!(
        target.baseline,
        PathBuf::from(
            "/work/crate/tests/screenshots/looks/ui/reader_looks_right/reader@light-desktop.png"
        )
    );
    assert_eq!(
        target.failed,
        PathBuf::from("/work/out/snapshots-failed/app/ui/reader_looks_right/reader@light-desktop")
    );
    for bad in ["", "../escape", "a/b", ".hidden", "sp ace"] {
        assert!(
            matches!(
                Target::new(&env, bad, &variant),
                Err(SnapshotError::InvalidName { .. })
            ),
            "{bad:?}"
        );
    }
    let mut no_test = env.clone();
    no_test.test = None;
    assert!(matches!(
        Target::new(&no_test, "reader", &variant),
        Err(SnapshotError::Location(_))
    ));
}

#[test]
fn update_mode_and_ci_decide_what_is_written() {
    let changed = Verdict::New;
    let review = writes(&changed, UpdateMode::Review, false);
    assert!(review.review && !review.baseline && !review.passes);
    let accept = writes(&changed, UpdateMode::Always, false);
    assert!(accept.baseline && !accept.review && accept.passes);
    let ci = writes(&changed, UpdateMode::Always, true);
    assert!(
        ci.review && !ci.baseline && !ci.passes,
        "CI never writes baselines"
    );
    let pass = writes(&Verdict::Pass, UpdateMode::Review, true);
    assert!(pass.passes && !pass.review && !pass.baseline);
}

#[test]
fn judging_tells_new_changed_resized_and_passing_apart() {
    let white = frame(4, 4, [255; 4], ScaleFactor::ONE);
    let options = DiffOptions::default();
    assert_eq!(judge(None, &white, &options), Verdict::New);
    assert_eq!(judge(Some(&white), &white, &options), Verdict::Pass);
    let dot = with_pixel(&white, 2, 2, [0, 0, 0, 255]);
    assert!(matches!(
        judge(Some(&white), &dot, &options),
        Verdict::Changed(result) if result.changed == 1
    ));
    let bigger = frame(5, 4, [255; 4], ScaleFactor::ONE);
    assert!(matches!(
        judge(Some(&white), &bigger, &options),
        Verdict::Resized(why) if why.contains("differ in size")
    ));
    let regions = [Logical(Rect::new(
        icedwright_types::Point::new(2.0, 2.0),
        Size::new(1.0, 1.0),
    ))];
    let origin = Physical::new(icedwright_types::Point::new(0, 0));
    let painted = icedwright_check::snapshot::mask(&dot, &regions, origin, Rgba::MASK).unwrap();
    let baseline = icedwright_check::snapshot::mask(&white, &regions, origin, Rgba::MASK).unwrap();
    assert_eq!(painted.mask.count(), 1);
    let masked_options = DiffOptions {
        mask: painted.mask,
        ..DiffOptions::default()
    };
    assert_eq!(
        judge(Some(&baseline.frame), &painted.frame, &masked_options),
        Verdict::Pass,
        "a change under a mask does not count"
    );
    let empty = PixelMask::new(white.size());
    assert!(empty.is_empty());
}

fn finish_with(
    target: &Target,
    verdict: Verdict,
    actual: &Frame,
    baseline: Option<&super::baseline::Baseline>,
    update: UpdateMode,
) -> crate::Result {
    let metadata = PngMetadata::new().with(PngMetadata::FONTS, "aaaa");
    Finish {
        target,
        verdict: verdict.clone(),
        actual,
        metadata: &metadata,
        baseline,
        limits: (0, 0.0),
        notes: vec!["the mask #clock matched nothing".to_owned()],
    }
    .apply(writes(&verdict, update, false))
}

#[test]
fn a_new_snapshot_fails_and_writes_the_review_files_only() {
    let root = scratch("new");
    let env = env_at(&root, UpdateMode::Review, false);
    let target = Target::new(&env, "reader", &Variant::new()).unwrap();
    let actual = frame(2, 2, [1, 2, 3, 255], ScaleFactor::ONE);
    let Err(crate::Error::Snapshot(SnapshotError::Visual(failure))) =
        finish_with(&target, Verdict::New, &actual, None, UpdateMode::Review)
    else {
        panic!("a new snapshot should fail");
    };
    assert_eq!(failure.kind, VisualKind::New);
    assert!(!target.baseline.exists(), "nothing next to the source");
    assert!(target.failed.join("actual.png").exists());
    assert!(target.failed.join("pending.json").exists());
    assert!(!target.failed.join("expected.png").exists());
    let message = failure.to_string();
    assert!(message.contains("new snapshot reader"), "{message}");
    assert!(message.contains("matched nothing"), "{message}");

    let pending =
        super::review::pending(&super::review::FsPendingStore::new(&env.out_dir), None).unwrap();
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0].record.kind, "new");
    assert_eq!(pending[0].record.baseline, target.baseline);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn update_always_writes_the_baseline_and_clears_old_failures() {
    let root = scratch("update");
    let env = env_at(&root, UpdateMode::Always, false);
    let target = Target::new(&env, "reader", &Variant::new()).unwrap();
    std::fs::create_dir_all(&target.failed).unwrap();
    std::fs::write(target.failed.join("actual.png"), b"stale").unwrap();
    let actual = frame(2, 2, [9, 9, 9, 255], ScaleFactor::ONE);
    finish_with(&target, Verdict::New, &actual, None, UpdateMode::Always).unwrap();
    let written = read_baseline(&target.baseline).unwrap().unwrap();
    assert_eq!(written.frame, actual);
    assert_eq!(written.metadata.get(PngMetadata::FONTS), Some("aaaa"));
    assert!(!target.failed.exists());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_changed_snapshot_writes_expected_actual_and_diff_and_leads_with_fonts() {
    let root = scratch("changed");
    let env = env_at(&root, UpdateMode::Review, false);
    let target = Target::new(&env, "reader", &Variant::new()).unwrap();
    let expected = frame(3, 3, [255; 4], ScaleFactor::ONE);
    let actual = with_pixel(&expected, 1, 1, [255, 0, 0, 255]);
    let old_fonts = PngMetadata::new().with(PngMetadata::FONTS, "bbbb");
    std::fs::create_dir_all(target.baseline.parent().unwrap()).unwrap();
    std::fs::write(&target.baseline, encode_png(&expected, &old_fonts).unwrap()).unwrap();
    let baseline = read_baseline(&target.baseline).unwrap().unwrap();
    let verdict = judge(Some(&baseline.frame), &actual, &DiffOptions::default());
    let Err(crate::Error::Snapshot(SnapshotError::Visual(failure))) = finish_with(
        &target,
        verdict,
        &actual,
        Some(&baseline),
        UpdateMode::Review,
    ) else {
        panic!("a changed snapshot should fail");
    };
    assert!(failure.fonts_changed);
    assert!(
        failure
            .to_string()
            .starts_with("the baseline was drawn with another font database")
    );
    for file in ["expected.png", "actual.png", "diff.png", "pending.json"] {
        assert!(target.failed.join(file).exists(), "{file}");
    }
    let (diff, _) = decode_png(&std::fs::read(target.failed.join("diff.png")).unwrap()).unwrap();
    assert_eq!(diff.pixel(1, 1), Some(Rgba::CHANGED.0));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_missing_baseline_reads_as_none() {
    assert!(
        read_baseline(Path::new("/definitely/not/here.png"))
            .unwrap()
            .is_none()
    );
}

#[test]
fn caret_handling_follows_what_the_tree_knows() {
    let tree = TreeBuilder::window("Form")
        .child(role::TextBox, "Name", |t| {
            t.focused(true).bounds(10.0, 10.0, 100.0, 20.0)
        })
        .child(role::TextBox, "Notes", |t| {
            t.prop("caret-clock", "probe")
                .bounds(10.0, 40.0, 100.0, 20.0)
        })
        .build();
    let field = tree
        .iter()
        .find(|n| n.name.as_deref() == Some("Name"))
        .cloned()
        .unwrap();
    assert_eq!(caret_kind(&field), CaretKind::Unknown);

    let mut inferred = field.clone();
    inferred.kind = Kind::Inferred(OperationKind::TextInput);
    assert_eq!(caret_kind(&inferred), CaretKind::Unfocus);
    let mut annotated = field.clone();
    annotated.sources.inferred = true;
    assert_eq!(caret_kind(&annotated), CaretKind::Unfocus);
    let mut component = field.clone();
    component.kind = Kind::Component("iced_cube::rich_text_editor".into());
    component.sources.inferred = true;
    component.sources.component = true;
    assert_eq!(caret_kind(&component), CaretKind::Unknown);
    let mut wraps_iced = component.clone();
    wraps_iced.kind = Kind::Component("iced_cube::input".into());
    wraps_iced.props.insert("caret-clock".into(), "iced".into());
    assert_eq!(caret_kind(&wraps_iced), CaretKind::Unfocus);
    let probe = tree
        .iter()
        .find(|n| n.name.as_deref() == Some("Notes"))
        .unwrap();
    assert_eq!(caret_kind(probe), CaretKind::VirtualClock);

    let hidden = caret_plan(&tree, Caret::Hide).unwrap();
    assert!(!hidden.unfocus);
    assert_eq!(hidden.masks.len(), 1, "the unknown field is masked");
    assert!(hidden.masks[0].1.contains("masked"));
    assert!(matches!(
        caret_plan(&tree, Caret::Show),
        Err(SnapshotError::CaretOnRealClock { .. })
    ));
}

#[test]
fn a_probe_clock_field_may_show_its_caret() {
    let tree = TreeBuilder::window("Form")
        .child(role::TextBox, "Notes", |t| {
            t.focused(true)
                .prop("caret-clock", "probe")
                .bounds(10.0, 40.0, 100.0, 20.0)
        })
        .build();
    let plan = caret_plan(&tree, Caret::Show).unwrap();
    assert!(!plan.unfocus && plan.masks.is_empty());
}

#[test]
fn an_outline_marks_the_element_edges_at_the_scale_factor() {
    let white = frame(8, 8, [255; 4], ScaleFactor::TWO);
    let region = Logical(Rect::new(
        icedwright_types::Point::new(1.0, 1.0),
        Size::new(2.0, 2.0),
    ));
    let outlined = outline(&white, region, Rgba::MASK).unwrap();
    assert_eq!(outlined.pixel(2, 2), Some(Rgba::MASK.0));
    assert_eq!(outlined.pixel(5, 5), Some(Rgba::MASK.0));
    assert_eq!(outlined.pixel(3, 3), Some([255; 4]), "inside stays");
    assert_eq!(outlined.pixel(0, 0), Some([255; 4]), "outside stays");
}
