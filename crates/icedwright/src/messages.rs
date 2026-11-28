//! The typed message log.

use std::collections::BTreeMap;

use iced_core::window;
use icedwright_types::{Messages, VariantPath, VirtualInstant};

use crate::effects::UntypedTaskId;

/// One message `update` received: the value, its `Debug` text, when, from where, and the
/// generation it was applied in.
#[derive(Debug, Clone)]
pub struct MessageRecord<M> {
    /// The message.
    pub message: M,
    /// Its `Debug` text.
    pub debug: String,
    /// When `update` received it.
    pub at: VirtualInstant,
    /// Where it came from.
    pub origin: MessageOrigin,
    /// The generation it was applied in.
    pub frame: u64,
}

impl<M: std::fmt::Debug> MessageRecord<M> {
    pub(crate) fn new(message: M, at: VirtualInstant, origin: MessageOrigin, frame: u64) -> Self {
        let debug = format!("{message:?}");
        Self {
            message,
            debug,
            at,
            origin,
            frame,
        }
    }
}

/// Where a message in `messages()` came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum MessageOrigin {
    /// The boot task.
    Boot,
    /// A widget, from input to this window.
    Input(window::Id),
    /// A task.
    Task(UntypedTaskId),
    /// A subscription.
    Subscription,
    /// The test, through `dispatch`.
    Test,
}

/// Which message variants a test sent through `update`, from the compile-time list that
/// `#[derive(Messages)]` generates.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MessageCoverage<M> {
    counts: BTreeMap<usize, u64>,
    message: std::marker::PhantomData<fn() -> M>,
}

impl<M: Messages> MessageCoverage<M> {
    pub(crate) fn of<'a>(messages: impl IntoIterator<Item = &'a M>) -> Self
    where
        M: 'a,
    {
        let mut counts = BTreeMap::new();
        for message in messages {
            *counts.entry(message.variant_index()).or_insert(0) += 1;
        }
        Self {
            counts,
            message: std::marker::PhantomData,
        }
    }

    /// Every variant with how often it was seen, in declaration order.
    pub fn counts(&self) -> impl Iterator<Item = (&'static VariantPath, u64)> + '_ {
        M::variants()
            .iter()
            .enumerate()
            .map(|(index, path)| (path, self.counts.get(&index).copied().unwrap_or(0)))
    }

    /// Variants never seen.
    #[must_use]
    pub fn missing(&self) -> Vec<&'static VariantPath> {
        self.counts()
            .filter(|(_, count)| *count == 0)
            .map(|(path, _)| path)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use icedwright_types::VirtualDuration;

    #[derive(Debug, Clone, PartialEq)]
    enum Message {
        Increment,
        Set(u32),
    }

    static VARIANTS: [VariantPath; 2] = [VariantPath::new("Increment"), VariantPath::new("Set")];

    impl Messages for Message {
        fn variants() -> &'static [VariantPath] {
            &VARIANTS
        }

        fn variant(&self) -> VariantPath {
            VARIANTS[self.variant_index()].clone()
        }

        fn variant_index(&self) -> usize {
            match self {
                Message::Increment => 0,
                Message::Set(_) => 1,
            }
        }
    }

    #[test]
    fn a_record_keeps_the_value_its_text_origin_and_frame() {
        let at = VirtualInstant::__from_offset(VirtualDuration::from_millis(5));
        let record = MessageRecord::new(Message::Set(3), at, MessageOrigin::Test, 2);
        assert_eq!(record.message, Message::Set(3));
        assert_eq!(record.debug, "Set(3)");
        assert_eq!(record.at, at);
        assert_eq!(record.origin, MessageOrigin::Test);
        assert_eq!(record.frame, 2);
    }

    #[test]
    fn coverage_counts_variants_in_declaration_order() {
        let seen = [Message::Set(1), Message::Set(2)];
        let coverage = MessageCoverage::of(seen.iter());
        let counts: Vec<(&str, u64)> = coverage.counts().map(|(p, c)| (p.as_str(), c)).collect();
        assert_eq!(counts, vec![("Increment", 0), ("Set", 2)]);
        assert_eq!(coverage.missing(), vec![&VARIANTS[0]]);
        let all = MessageCoverage::of([Message::Increment, Message::Set(0)].iter());
        assert!(all.missing().is_empty());
    }
}
