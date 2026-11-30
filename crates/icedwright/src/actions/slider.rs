//! The keys that move a focusable slider to a value: Home or End for an end, otherwise an
//! arrow at a time towards the value, re-reading the slider after each press.

use icedwright_types::input::NamedKey;

use super::pointer::Range;

/// What to do next on the way to the value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Walk {
    /// The slider reads the value.
    Reached,
    /// Press this key, then read the slider again.
    Press(NamedKey),
    /// The keys cannot reach the value: the last press did nothing, moved away from it or
    /// passed it, or the presses its step allows ran out.
    Stuck,
}

/// A walk from a slider's value to `target`, one key press at a time.
///
/// The number of presses is bounded by the distance over the step: the annotated one, or
/// the distance the first arrow press moved when the slider reports none.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct KeyWalk {
    target: f64,
    min: f64,
    max: f64,
    last: Option<f64>,
    presses: u32,
    budget: Option<u32>,
}

impl KeyWalk {
    pub(crate) fn new(range: &Range, target: f64) -> Self {
        let step = range.step.filter(|step| step.is_finite() && *step > 0.0);
        Self {
            target,
            min: range.min,
            max: range.max,
            last: None,
            presses: 0,
            budget: step.map(|step| presses_for(range.now, target, step)),
        }
    }

    /// The next step, given what the slider reads now.
    pub(crate) fn next(&mut self, now: f64) -> Walk {
        if reads(now, self.target) {
            return Walk::Reached;
        }
        if let Some(last) = self.last {
            let toward = (self.target - last).signum();
            let moved = now - last;
            if moved == 0.0 || moved.signum() != toward || (self.target - now).signum() != toward {
                return Walk::Stuck;
            }
            if self.budget.is_none() {
                self.budget = Some(self.presses + presses_for(now, self.target, moved.abs()));
            }
        }
        if self.budget.is_some_and(|budget| self.presses >= budget) {
            return Walk::Stuck;
        }
        let key = match self.presses {
            0 if reads(self.target, self.min) => NamedKey::Home,
            0 if reads(self.target, self.max) => NamedKey::End,
            _ if self.target > now => NamedKey::ArrowRight,
            _ => NamedKey::ArrowLeft,
        };
        self.presses += 1;
        self.last = Some(now);
        Walk::Press(key)
    }
}

/// Whether a value read back is `wanted`, allowing for rounding in the app.
pub(crate) fn reads(now: f64, wanted: f64) -> bool {
    (now - wanted).abs() <= 1e-9 * wanted.abs().max(1.0)
}

/// How many presses of `step` it takes to cover the distance, counting a part step as one.
fn presses_for(from: f64, to: f64, step: f64) -> u32 {
    let steps = (to - from).abs() / step;
    // Saturates for a huge distance, which only raises the bound.
    (steps - 1e-9).ceil().max(0.0) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn range(now: f64, step: Option<f64>) -> Range {
        Range {
            now,
            min: 0.0,
            max: 10.0,
            step,
        }
    }

    /// Runs a walk against a slider whose keys move it by `step` and Home and End to the ends,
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
}
