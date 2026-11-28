use icedwright_semantics::{SemanticTree, TreeBuilder};
use icedwright_types::{Frame, Logical, Physical, Point, Ratio, Rect, ScaleFactor, Size, role};
use proptest::prelude::*;
use proptest::test_runner::{Config, RngSeed};

use super::*;

fn seeded(name: &str) -> Config {
    let seed = name.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    });
    Config {
        rng_seed: RngSeed::Fixed(seed),
        cases: 256,
        failure_persistence: None,
        ..Config::default()
    }
}

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// A frame of `width` by `height` where `paint` gives each pixel's colour.
fn frame_with(width: u32, height: u32, paint: impl Fn(u32, u32) -> Rgba) -> Frame {
    let mut rgba = Vec::new();
    for y in 0..height {
        for x in 0..width {
            rgba.extend_from_slice(&paint(x, y).0);
        }
    }
    let size = Physical::new(Size::new(width, height));
    match Frame::new(rgba, size, ScaleFactor::ONE) {
        Ok(frame) => frame,
        Err(error) => panic!("test frame: {error}"),
    }
}

fn plain(width: u32, height: u32, colour: Rgba) -> Frame {
    frame_with(width, height, |_, _| colour)
}

fn ratio(value: f32) -> Ratio {
    match Ratio::new(value) {
        Ok(ratio) => ratio,
        Err(error) => panic!("test ratio: {error:?}"),
    }
}

fn logical(x: f32, y: f32, width: f32, height: f32) -> Logical<Rect> {
    Logical(Rect::new(Point::new(x, y), Size::new(width, height)))
}

fn grey_level(value: u8) -> Rgba {
    Rgba::rgb(value, value, value)
}

#[test]
fn identical_frames_pass() -> TestResult {
    let frame = frame_with(4, 3, |x, y| Rgba::rgb(x as u8 * 60, y as u8 * 80, 7));
    let result = diff(&frame, &frame, &DiffOptions::default())?;
    assert_eq!(result.changed, 0);
    assert_eq!(result.anti_aliased, 0);
    assert_eq!(result.total, 12);
    assert!(result.passed);
    assert_eq!(
        result.to_string(),
        "0 of 12 pixels changed (0.000%), 0 anti-aliased, 0 masked"
    );
    Ok(())
}

#[test]
fn one_changed_pixel_fails_and_is_red() -> TestResult {
    let expected = plain(5, 5, Rgba::WHITE);
    let actual = frame_with(5, 5, |x, y| {
        if (x, y) == (2, 2) {
            Rgba::BLACK
        } else {
            Rgba::WHITE
        }
    });
    let result = diff(&expected, &actual, &DiffOptions::default())?;
    assert_eq!(result.changed, 1);
    assert!(!result.passed);
    assert_eq!(result.image.pixel(2, 2), Some(Rgba::CHANGED.0));
    assert_eq!(result.image.pixel(0, 0), Some([255, 255, 255, 255]));
    Ok(())
}

#[test]
fn the_diff_image_fades_the_expected_image() -> TestResult {
    let expected = plain(2, 2, Rgba::BLACK);
    let result = diff(&expected, &expected, &DiffOptions::default())?;
    assert_eq!(result.image.pixel(1, 1), Some([229, 229, 229, 255]));
    Ok(())
}

#[test]
fn the_threshold_decides_a_small_change() -> TestResult {
    // A grey difference of d gives a YIQ distance of 0.5053 d², and the default threshold of
    // 0.1 allows 352.15: 26 levels is 341.6 and passes, 27 is 368.4 and fails.
    let expected = plain(3, 3, Rgba::WHITE);
    let close = plain(3, 3, grey_level(255 - 26));
    let far = plain(3, 3, grey_level(255 - 27));
    let options = DiffOptions::default();
    assert_eq!(diff(&expected, &close, &options)?.changed, 0);
    assert_eq!(diff(&expected, &far, &options)?.changed, 9);

    let strict = DiffOptions {
        threshold: ratio(0.0),
        ..DiffOptions::default()
    };
    assert_eq!(
        diff(&expected, &plain(3, 3, grey_level(254)), &strict)?.changed,
        9
    );
    Ok(())
}

/// Black on the left, white on the right, with column 4 softened to `edge` in the actual
/// image, as anti-aliasing on another CPU would.
fn soft_edge(edge: Rgba) -> (Frame, Frame) {
    let hard = |x: u32, _| if x < 4 { Rgba::BLACK } else { Rgba::WHITE };
    let expected = frame_with(8, 8, hard);
    let actual = frame_with(8, 8, |x, y| if x == 4 { edge } else { hard(x, y) });
    (expected, actual)
}

#[test]
fn an_anti_aliased_edge_is_not_counted_unless_asked() -> TestResult {
    let (expected, actual) = soft_edge(grey_level(128));
    let result = diff(&expected, &actual, &DiffOptions::default())?;
    assert_eq!(result.changed, 0);
    assert_eq!(result.anti_aliased, 8);
    assert!(result.passed);
    assert_eq!(result.image.pixel(4, 3), Some(Rgba::ANTI_ALIASED.0));

    let counted = DiffOptions {
        include_anti_aliased: true,
        ..DiffOptions::default()
    };
    let result = diff(&expected, &actual, &counted)?;
    assert_eq!(result.changed, 8);
    assert_eq!(result.anti_aliased, 0);
    assert!(!result.passed);
    Ok(())
}

#[test]
fn a_change_inside_flat_colour_is_not_anti_aliasing() -> TestResult {
    let expected = plain(6, 6, Rgba::WHITE);
    let actual = frame_with(6, 6, |x, y| {
        if (2..4).contains(&x) && (2..4).contains(&y) {
            grey_level(128)
        } else {
            Rgba::WHITE
        }
    });
    let result = diff(&expected, &actual, &DiffOptions::default())?;
    assert_eq!(result.changed, 4);
    assert_eq!(result.anti_aliased, 0);
    Ok(())
}

#[test]
fn limits_allow_some_changed_pixels() -> TestResult {
    let expected = plain(10, 10, Rgba::WHITE);
    let actual = frame_with(10, 10, |x, y| {
        if (x, y) == (5, 5) {
            Rgba::BLACK
        } else {
            Rgba::WHITE
        }
    });
    let by_count = DiffOptions {
        max_diff_pixels: 1,
        max_diff_ratio: Ratio::ONE,
        ..DiffOptions::default()
    };
    assert!(diff(&expected, &actual, &by_count)?.passed);

    let by_ratio = DiffOptions {
        max_diff_pixels: u32::MAX,
        max_diff_ratio: ratio(0.005),
        ..DiffOptions::default()
    };
    let result = diff(&expected, &actual, &by_ratio)?;
    assert!(!result.passed);
    assert!((result.changed_ratio() - 0.01).abs() < 1e-9);

    let loose = DiffOptions {
        max_diff_pixels: u32::MAX,
        max_diff_ratio: ratio(0.01),
        ..DiffOptions::default()
    };
    assert!(diff(&expected, &actual, &loose)?.passed);
    Ok(())
}

#[test]
fn a_size_or_scale_mismatch_is_refused_before_comparing() -> TestResult {
    let small = plain(2, 2, Rgba::WHITE);
    let wide = plain(3, 2, Rgba::WHITE);
    let error = diff(&small, &wide, &DiffOptions::default()).err();
    assert!(matches!(error, Some(DiffError::SizeMismatch { .. })));
    assert_eq!(
        error.map(|e| e.to_string()).as_deref(),
        Some("the frames differ in size: expected 2x2 at scale 1, actual 3x2 at scale 1")
    );

    let rescaled = Frame::new(small.rgba().to_vec(), small.size(), ScaleFactor::TWO)?;
    assert!(matches!(
        diff(&small, &rescaled, &DiffOptions::default()),
        Err(DiffError::SizeMismatch { .. })
    ));
    Ok(())
}

#[test]
fn masked_pixels_are_never_compared() -> TestResult {
    let expected = plain(6, 6, Rgba::WHITE);
    let actual = frame_with(6, 6, |x, y| {
        if (x, y) == (1, 1) {
            Rgba::BLACK
        } else {
            Rgba::WHITE
        }
    });
    let regions = [logical(0.5, 0.5, 1.0, 1.0)];
    let origin = Physical::new(Point::new(0, 0));
    let masked_expected = mask(&expected, &regions, origin, Rgba::MASK)?;
    let masked_actual = mask(&actual, &regions, origin, Rgba::MASK)?;
    // Widened outwards: 0.5..1.5 covers pixels 0 and 1 on each axis.
    assert_eq!(masked_actual.mask.count(), 4);
    assert_eq!(masked_actual.frame.pixel(1, 1), Some(Rgba::MASK.0));
    assert!(masked_actual.missed.is_empty());

    let options = DiffOptions {
        mask: masked_actual.mask,
        ..DiffOptions::default()
    };
    let result = diff(&masked_expected.frame, &masked_actual.frame, &options)?;
    assert_eq!(result.changed, 0);
    assert_eq!(result.masked, 4);
    assert!(result.passed);
    assert_eq!(result.image.pixel(0, 0), Some(Rgba::MASK.0));
    assert_eq!(result.image.pixel(3, 3), Some([255, 255, 255, 255]));
    Ok(())
}

#[test]
fn a_mask_for_another_size_is_refused() -> TestResult {
    let frame = plain(4, 4, Rgba::WHITE);
    let other = mask(
        &plain(2, 2, Rgba::WHITE),
        &[logical(0.0, 0.0, 1.0, 1.0)],
        Physical::new(Point::new(0, 0)),
        Rgba::MASK,
    )?;
    let options = DiffOptions {
        mask: other.mask,
        ..DiffOptions::default()
    };
    assert!(matches!(
        diff(&frame, &frame, &options),
        Err(DiffError::MaskMismatch { .. })
    ));
    Ok(())
}

#[test]
fn a_mask_that_misses_the_frame_is_listed() -> TestResult {
    let frame = plain(4, 4, Rgba::WHITE);
    let masked = mask(
        &frame,
        &[logical(10.0, 10.0, 2.0, 2.0), logical(0.0, 0.0, 1.0, 1.0)],
        Physical::new(Point::new(0, 0)),
        Rgba::MASK,
    )?;
    assert_eq!(masked.missed, vec![0]);
    assert_eq!(masked.mask.count(), 1);
    Ok(())
}

fn tree_with_card(x: f32, y: f32, width: f32, height: f32) -> SemanticTree {
    TreeBuilder::window("Cards")
        .size(10.0, 10.0)
        .child(role::Region, "Card", |r| r.bounds(x, y, width, height))
        .build()
}

fn card(tree: &SemanticTree) -> Result<&icedwright_semantics::Node, String> {
    tree.iter()
        .find(|n| n.role == icedwright_types::Role::Region)
        .ok_or_else(|| "no card".to_owned())
}

#[test]
fn a_crop_takes_the_node_and_masks_use_window_coordinates() -> TestResult {
    let frame = frame_with(10, 10, |x, y| Rgba::rgb(x as u8, y as u8, 0));
    let tree = tree_with_card(2.0, 3.0, 4.0, 3.0);
    let crop = crop_to_node(&frame, card(&tree)?)?;
    assert_eq!(crop.frame.size(), Physical::new(Size::new(4, 3)));
    assert_eq!(crop.origin, Physical::new(Point::new(2, 3)));
    assert!(!crop.clamped);
    assert_eq!(crop.frame.pixel(0, 0), Some([2, 3, 0, 255]));

    // A mask at window (3, 4) lands at (1, 1) inside the crop.
    let masked = mask(
        &crop.frame,
        &[logical(3.0, 4.0, 1.0, 1.0)],
        crop.origin,
        Rgba::MASK,
    )?;
    assert_eq!(masked.mask.count(), 1);
    assert!(masked.mask.contains(1, 1));
    assert_eq!(masked.frame.pixel(1, 1), Some(Rgba::MASK.0));
    assert_eq!(masked.frame.pixel(0, 0), Some([2, 3, 0, 255]));
    Ok(())
}

#[test]
fn a_crop_past_the_frame_is_clamped_and_says_so() -> TestResult {
    let frame = plain(10, 10, Rgba::WHITE);
    let small = plain(6, 6, Rgba::WHITE);
    let tree = tree_with_card(4.0, 4.0, 4.0, 4.0);
    let node = card(&tree)?;
    assert!(!crop_to_node(&frame, node)?.clamped);
    let crop = crop_to_node(&small, node)?;
    assert!(crop.clamped);
    assert_eq!(crop.frame.size(), Physical::new(Size::new(2, 2)));
    Ok(())
}

#[test]
fn a_node_with_no_visible_part_cannot_be_cropped() {
    let frame = plain(10, 10, Rgba::WHITE);
    let tree = TreeBuilder::window("Cards")
        .size(10.0, 10.0)
        .child(role::Region, "Card", |r| r.bounds(2.0, 2.0, 0.0, 0.0))
        .build();
    let Ok(node) = card(&tree) else {
        panic!("no card");
    };
    assert!(matches!(
        crop_to_node(&frame, node),
        Err(CropError::NotVisible { .. })
    ));
}

#[test]
fn colours_print_as_hex() {
    assert_eq!(Rgba::rgb(0x76, 0x76, 0x76).to_string(), "#767676");
    assert_eq!(Rgba([1, 2, 3, 4]).to_string(), "#01020304");
}

const PALETTE: [Rgba; 4] = [
    Rgba::WHITE,
    Rgba::BLACK,
    Rgba([128, 128, 128, 255]),
    Rgba([200, 30, 30, 128]),
];

fn frames() -> impl Strategy<Value = (Frame, Frame)> {
    (1_u32..7, 1_u32..7).prop_flat_map(|(width, height)| {
        let count = (width * height) as usize;
        (
            prop::collection::vec(0_usize..PALETTE.len(), count),
            prop::collection::vec(0_usize..PALETTE.len(), count),
        )
            .prop_map(move |(first, second)| {
                let paint = |indices: &[usize]| {
                    let indices = indices.to_vec();
                    frame_with(width, height, move |x, y| {
                        let index = indices[(y * width + x) as usize];
                        PALETTE[index]
                    })
                };
                (paint(&first), paint(&second))
            })
    })
}

proptest! {
    #![proptest_config(seeded("the_diff_is_symmetric"))]

    #[test]
    fn the_diff_is_symmetric((first, second) in frames(), include in any::<bool>()) {
        let options = DiffOptions {
            include_anti_aliased: include,
            ..DiffOptions::default()
        };
        let forward = diff(&first, &second, &options);
        let backward = diff(&second, &first, &options);
        let (Ok(forward), Ok(backward)) = (forward, backward) else {
            return Err(TestCaseError::fail("same-sized frames must compare"));
        };
        prop_assert_eq!(forward.changed, backward.changed);
        prop_assert_eq!(forward.anti_aliased, backward.anti_aliased);
        prop_assert_eq!(forward.passed, backward.passed);
    }
}
