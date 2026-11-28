//! The undo stack. One step is a burst of typing in one field.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UndoStack<T> {
    steps: Vec<T>,
}

impl<T> Default for UndoStack<T> {
    fn default() -> Self {
        Self { steps: Vec::new() }
    }
}

impl<T> UndoStack<T> {
    /// Keeps `before` as the state to return to.
    pub fn record(&mut self, before: T) {
        self.steps.push(before);
    }

    /// The state before the latest step, or `None` at the start.
    pub fn undo(&mut self) -> Option<T> {
        self.steps.pop()
    }

    pub fn len(&self) -> usize {
        self.steps.len()
    }

    pub fn is_empty(&self) -> bool {
        self.steps.is_empty()
    }

    pub fn clear(&mut self) {
        self.steps.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn undo_after_two_steps_restores_the_first_then_the_start() {
        let mut stack = UndoStack::default();
        stack.record("start");
        stack.record("first");
        assert_eq!(stack.len(), 2);
        assert_eq!(stack.undo(), Some("first"));
        assert_eq!(stack.undo(), Some("start"));
    }

    #[test]
    fn undo_past_the_start_does_nothing() {
        let mut stack: UndoStack<&str> = UndoStack::default();
        assert_eq!(stack.undo(), None);
        assert!(stack.is_empty());
    }

    #[test]
    fn clearing_forgets_every_step() {
        let mut stack = UndoStack::default();
        stack.record(1);
        stack.clear();
        assert_eq!(stack.undo(), None);
    }
}
