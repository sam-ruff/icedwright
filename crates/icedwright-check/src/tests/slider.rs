use icedwright_types::Role;
use icedwright_types::input::NamedKey;

use super::{annotated, annotated_with, path, rect, tree};
use crate::slider::{KeyWalk, Range, Walk, presses_for, reads};

fn range(now: f64, step: Option<f64>) -> Range {
    Range {
        now,
        min: 0.0,
        max: 10.0,
        step,
    }
}

/// Runs a walk against a slider whose keys move it by `moves` and Home and End to the ends,
/// returning the keys pressed and how it ended.
fn run(start: f64, annotated: Option<f64>, moves: f64, target: f64) -> (Vec<NamedKey>, Walk) {
    let mut walk = KeyWalk::new(&range(start, annotated), target);
    let mut now = start;
    let mut keys = Vec::new();
    loop {
        match walk.next(now) {
            Walk::Press(key) => {
                keys.push(key);
                now = match key {
                    NamedKey::Home => 0.0,
                    NamedKey::End => 10.0,
                    NamedKey::ArrowRight => (now + moves).min(10.0),
                    _ => (now - moves).max(0.0),
                };
            }
            end => return (keys, end),
        }
    }
}

#[test]
fn a_range_admits_values_inside_it_and_on_its_step() {
    let range = Range {
        now: 0.0,
        min: 0.0,
        max: 10.0,
        step: Some(0.5),
    };
    assert!(range.admits(0.0) && range.admits(10.0) && range.admits(2.5));
    assert!(!range.admits(2.6), "off the step");
    assert!(!range.admits(10.5) && !range.admits(-1.0) && !range.admits(f64::NAN));
    let free = Range {
        step: None,
        ..range
    };
    assert!(free.admits(2.6));
}

#[test]
fn a_fraction_maps_the_range_evenly_and_clamps() {
    let range = range(0.0, None);
    assert_eq!(range.fraction(2.5), 0.25);
    assert_eq!(range.fraction(-1.0), 0.0);
    assert_eq!(range.fraction(11.0), 1.0);
    let empty = Range { max: 0.0, ..range };
    assert_eq!(empty.fraction(0.0), 0.0);
}

#[test]
fn a_range_is_read_from_a_node_that_reports_both_ends() {
    let tree = tree(vec![
        annotated_with(Role::Slider, "Level", rect(0.0, 0.0, 200.0, 20.0), |a| {
            a.value = Some(icedwright_protocol::RawValue::Number {
                now: 2.0,
                min: Some(0.0),
                max: Some(5.0),
                step: Some(1.0),
            });
        }),
        annotated(Role::Slider, "Bare", rect(0.0, 40.0, 200.0, 20.0)),
    ]);
    let level = tree.node_at(&path(&tree, Role::Slider, "Level"));
    assert_eq!(
        level.and_then(Range::of),
        Some(Range {
            now: 2.0,
            min: 0.0,
            max: 5.0,
            step: Some(1.0),
        })
    );
    let bare = tree.node_at(&path(&tree, Role::Slider, "Bare"));
    assert_eq!(bare.and_then(Range::of), None);
}

#[test]
fn the_ends_take_home_and_end() {
    assert_eq!(
        run(4.0, Some(1.0), 1.0, 0.0),
        (vec![NamedKey::Home], Walk::Reached)
    );
    assert_eq!(
        run(4.0, Some(1.0), 1.0, 10.0),
        (vec![NamedKey::End], Walk::Reached)
    );
}

#[test]
fn arrows_move_one_step_at_a_time_in_either_direction() {
    assert_eq!(
        run(4.0, Some(1.0), 1.0, 7.0),
        (vec![NamedKey::ArrowRight; 3], Walk::Reached)
    );
    assert_eq!(
        run(4.0, Some(1.0), 1.0, 2.0),
        (vec![NamedKey::ArrowLeft; 2], Walk::Reached)
    );
}

#[test]
fn a_value_already_read_needs_no_keys() {
    assert_eq!(run(3.0, Some(1.0), 1.0, 3.0), (vec![], Walk::Reached));
}

#[test]
fn without_a_step_the_first_press_sets_the_bound() {
    assert_eq!(
        run(0.5, None, 0.5, 2.0),
        (vec![NamedKey::ArrowRight; 3], Walk::Reached)
    );
}

#[test]
fn a_press_past_the_value_is_stuck() {
    let (keys, end) = run(0.0, None, 5.0, 4.0);
    assert_eq!((keys.len(), end), (1, Walk::Stuck));
}

#[test]
fn keys_that_do_nothing_are_stuck_after_one_press() {
    let (keys, end) = run(4.0, Some(1.0), 0.0, 7.0);
    assert_eq!((keys.len(), end), (1, Walk::Stuck));
}

#[test]
fn a_press_away_from_the_value_is_stuck() {
    let mut walk = KeyWalk::new(&range(4.0, Some(1.0)), 7.0);
    assert_eq!(walk.next(4.0), Walk::Press(NamedKey::ArrowRight));
    assert_eq!(walk.next(3.0), Walk::Stuck);
}

#[test]
fn keys_moving_less_than_the_annotated_step_run_out_of_presses() {
    let (keys, end) = run(4.0, Some(1.0), 0.25, 6.0);
    assert_eq!((keys.len(), end), (2, Walk::Stuck));
}

#[test]
fn a_start_off_the_step_still_reaches_the_value() {
    let mut walk = KeyWalk::new(&range(2.5, Some(1.0)), 5.0);
    assert_eq!(walk.next(2.5), Walk::Press(NamedKey::ArrowRight));
    assert_eq!(walk.next(4.0), Walk::Press(NamedKey::ArrowRight));
    assert_eq!(walk.next(5.0), Walk::Reached);
}

#[test]
fn presses_count_a_part_step_as_one() {
    assert_eq!(presses_for(0.0, 3.0, 1.0), 3);
    assert_eq!(presses_for(0.0, 0.3 * 3.0, 0.3), 3);
    assert_eq!(presses_for(2.5, 5.0, 1.0), 3);
    assert_eq!(presses_for(5.0, 5.0, 1.0), 0);
}

#[test]
fn reading_allows_for_rounding() {
    assert!(reads(0.1 + 0.2, 0.3));
    assert!(!reads(0.31, 0.3));
}
