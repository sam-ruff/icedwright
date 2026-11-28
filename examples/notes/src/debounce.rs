//! Autosave waits until typing has stopped for [`DELAY`].

use std::time::Duration;

pub const DELAY: Duration = Duration::from_millis(500);

/// Which edit is the latest. Each edit starts a wait that carries its generation; when a wait
/// ends, only the one for the latest edit counts.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Debounce {
    generation: u64,
}

impl Debounce {
    /// Records an edit and returns the generation its wait carries.
    pub fn bump(&mut self) -> u64 {
        self.generation += 1;
        self.generation
    }

    /// Whether a wait that just ended belongs to the latest edit.
    pub fn is_current(&self, generation: u64) -> bool {
        generation == self.generation
    }
}

// --8<-- [start:wait]
/// Waits out the delay and hands the generation back. Runs on the harness's paused clock in
/// tests and on tokio's clock in the app.
#[expect(
    clippy::disallowed_methods,
    reason = "the autosave debounce is a tokio timer, which the harness's virtual clock moves"
)]
pub async fn wait(generation: u64) -> u64 {
    tokio::time::sleep(DELAY).await;
    generation
}
// --8<-- [end:wait]

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_latest_edit_is_current() {
        let mut debounce = Debounce::default();
        let first = debounce.bump();
        assert!(debounce.is_current(first));
        let second = debounce.bump();
        assert!(!debounce.is_current(first));
        assert!(debounce.is_current(second));
    }

    #[test]
    fn nothing_is_current_before_the_first_edit_has_ended() {
        let debounce = Debounce::default();
        assert!(!debounce.is_current(1));
    }

    #[tokio::test(start_paused = true)]
    async fn the_wait_takes_exactly_the_delay() {
        let started = tokio::time::Instant::now();
        assert_eq!(wait(7).await, 7);
        assert_eq!(started.elapsed(), DELAY);
    }
}
