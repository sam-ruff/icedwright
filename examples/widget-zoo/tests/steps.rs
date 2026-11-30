//! `set_value` on the steps page, whose focusable sliders place their steps unevenly, so a
//! value mapped evenly along the track would land on the wrong step.

mod common;

use icedwright::ActionFailure;
use icedwright::prelude::*;
use widget_zoo::{Message, PLACES, Page, StepsMessage};

fn moments() -> Locator<role::Slider> {
    get_by_role(role::Slider).name("Moments")
}

fn frames() -> Locator<role::Slider> {
    get_by_role(role::Slider).name("Frames")
}

/// The step nearest the point `value` maps to when the track is read as even.
fn evenly_mapped(value: f64) -> usize {
    let last = (PLACES.len() - 1) as f32;
    let fraction = value as f32 / last;
    PLACES
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| (*a - fraction).abs().total_cmp(&(*b - fraction).abs()))
        .map_or(0, |(index, _)| index)
}

// --8<-- [start:stepped]
// milestone: Core
#[test]
fn set_value_lands_on_a_step_placed_unevenly() -> icedwright::Result {
    let mut h = common::harness(Page::Steps)?;
    let done = h.locate(moments()).set_value(3.0)?;
    expect(h.locate(moments())).to_have_value(3.0)?;
    assert_eq!(h.state().steps().moment(), 3);
    assert!(
        done.report.warnings.is_empty(),
        "{:?}",
        done.report.warnings
    );
    h.expect_messages()
        .to_match(message!(Message::Steps(StepsMessage::Moment(3))))?;
    Ok(())
}
// --8<-- [end:stepped]

// milestone: Core
#[test]
fn an_even_track_would_put_the_value_on_another_step() -> icedwright::Result {
    let mut h = common::harness(Page::Steps)?;
    h.locate(moments()).set_value(3.0)?;
    assert_ne!(evenly_mapped(3.0), h.state().steps().moment());
    Ok(())
}

// milestone: Core
#[test]
fn set_value_goes_back_and_to_both_ends() -> icedwright::Result {
    let mut h = common::harness(Page::Steps)?;
    for value in [4.0, 1.0, 5.0, 0.0, 2.0] {
        h.locate(moments()).set_value(value)?;
        expect(h.locate(moments())).to_have_value(value)?;
    }
    assert_eq!(h.state().steps().moment(), 2);
    Ok(())
}

// milestone: Core
#[test]
fn a_focusable_slider_without_a_step_is_walked_with_the_keyboard_too() -> icedwright::Result {
    let mut h = common::harness(Page::Steps)?;
    let done = h.locate(frames()).set_value(4.0)?;
    assert!(
        done.report.warnings.is_empty(),
        "{:?}",
        done.report.warnings
    );
    h.locate(frames()).set_value(1.0)?;
    expect(h.locate(frames())).to_have_value(1.0)?;
    assert_eq!(h.state().steps().frame(), 1);
    assert_eq!(
        h.state().steps().moment(),
        0,
        "the other slider is untouched"
    );
    Ok(())
}

// milestone: Core
#[test]
fn only_the_annotated_slider_reports_a_step() -> icedwright::Result {
    let mut h = common::harness(Page::Steps)?;
    let yaml = common::window_yaml(&mut h)?;
    assert!(
        yaml.contains(
            "slider \"Moments\" [focused=false] [focusable] [value=0] [min=0] [max=5] [step=1]"
        ),
        "{yaml}"
    );
    assert!(
        yaml.contains("slider \"Frames\" [focused=false] [focusable] [value=0] [min=0] [max=5]\n"),
        "{yaml}"
    );
    Ok(())
}

// milestone: Core
#[test]
fn a_value_off_the_annotated_step_is_refused() -> icedwright::Result {
    let mut h = common::harness(Page::Steps)?;
    let error = common::action_error(h.locate(moments()).set_value(2.5))?;
    assert!(
        matches!(
            common::reason(&error),
            ActionFailure::ValueOutOfRange {
                step: Some(1.0),
                ..
            }
        ),
        "{error}"
    );
    assert_eq!(h.state().steps().moment(), 0);
    Ok(())
}
