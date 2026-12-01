//! Moving a slider to a value: the range a node reports, and the keys that walk a focusable
//! slider there, Home or End for an end and otherwise an arrow at a time towards the value,
//! with the slider read again after each press.
//!
//! The keyboard is what lands on the value when the steps are not spread evenly along the
//! track, such as a timeline placing steps by time, where the point a value maps to evenly is
//! another step's. The harness and the remote client drive the same [`KeyWalk`].

use icedwright_semantics::{Node, Value};
use icedwright_types::input::NamedKey;

/// A numeric range as a node reports it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Range {
    /// The value now.
    pub now: f64,
    /// The lowest value.
    pub min: f64,
    /// The highest value.
    pub max: f64,
    /// The annotated step, if any.
    pub step: Option<f64>,
}

impl Range {
    /// The range `node` reports, when it reports both ends.
    #[must_use]
    pub fn of(node: &Node) -> Option<Self> {
        let Some(Value::Number {
            now,
            min: Some(min),
            max: Some(max),
            step,
        }) = node.value
        else {
            return None;
        };
        Some(Self {
            now,
            min,
            max,
            step,
        })
    }

    /// Whether `value` lies inside the range and on its step.
    #[must_use]
    pub fn admits(&self, value: f64) -> bool {
        if !value.is_finite() || value < self.min || value > self.max {
            return false;
        }
        let Some(step) = self.step.filter(|s| *s > 0.0) else {
            return true;
        };
        let steps = (value - self.min) / step;
        (steps - steps.round()).abs() < 1e-9
    }

    /// How far along the range `value` is, from 0 to 1, as if the values were spread evenly
    /// along the track.
    #[must_use]
    pub fn fraction(&self, value: f64) -> f32 {
        let span = self.max - self.min;
        if span <= 0.0 {
            return 0.0;
        }
        ((value - self.min) / span).clamp(0.0, 1.0) as f32
    }
}

/// What to do next on the way to the value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Walk {
    /// The slider reads the value.
    Reached,
    /// Press this key, then read the slider again.
    Press(NamedKey),
    /// The keys cannot reach the value: the last press did nothing, moved away from it or
    /// passed it, or the presses its step allows ran out.
    Stuck,
}

/// A walk from a slider's value to a target, one key press at a time.
///
/// The number of presses is bounded by the distance over the step: the annotated one, or
/// the distance the first arrow press moved when the slider reports none.
#[derive(Debug, Clone, Copy, PartialEq)]
#[must_use = "a walk does nothing until it is asked for the next key"]
pub struct KeyWalk {
    target: f64,
    min: f64,
    max: f64,
    last: Option<f64>,
    presses: u32,
    budget: Option<u32>,
}

impl KeyWalk {
    /// A walk from the value `range` reads now to `target`.
    pub fn new(range: &Range, target: f64) -> Self {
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
    #[must_use]
    pub fn next(&mut self, now: f64) -> Walk {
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
#[must_use]
pub fn reads(now: f64, wanted: f64) -> bool {
    (now - wanted).abs() <= 1e-9 * wanted.abs().max(1.0)
}

/// How many presses of `step` it takes to cover the distance, counting a part step as one.
pub(crate) fn presses_for(from: f64, to: f64, step: f64) -> u32 {
    let steps = (to - from).abs() / step;
    // Saturates for a huge distance, which only raises the bound.
    (steps - 1e-9).ceil().max(0.0) as u32
}
