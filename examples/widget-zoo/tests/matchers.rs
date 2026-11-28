//! Expectations beyond the built-in matchers: a custom node matcher, soft expectations with a
//! message, and the message log, on the clicks page's counter.

mod common;

use std::borrow::Cow;

use icedwright::prelude::*;
use widget_zoo::{ClicksMessage, Message, Page};

// --8<-- [start:custom-matcher]
/// Passes when the node's text ends in a number no smaller than the one it holds.
struct CountAtLeast(u32);

impl NodeMatcher for CountAtLeast {
    fn name(&self) -> Cow<'static, str> {
        Cow::Borrowed("to_count_at_least")
    }

    fn check(&self, view: &NodeView<'_>) -> Outcome {
        let count = view
            .text()
            .rsplit(' ')
            .next()
            .and_then(|last| last.parse::<u32>().ok());
        let received = count.map_or_else(|| format!("{:?}", view.text()), |n| n.to_string());
        Outcome::new(
            count.is_some_and(|n| n >= self.0),
            format!("at least {}", self.0),
            received,
        )
    }
}

// milestone: Core
#[test]
fn a_custom_matcher_reads_the_counter() -> icedwright::Result {
    let mut h = common::harness(Page::Clicks)?;
    for _ in 0..3 {
        h.get_by_text("Count").click()?;
    }
    expect(h.get_by_text(TextMatch::contains("Clicks:"))).to_satisfy(CountAtLeast(3))?;
    Ok(())
}
// --8<-- [end:custom-matcher]

// --8<-- [start:soft]
// milestone: Core
#[test]
fn soft_expectations_are_reported_together_at_the_end() -> icedwright::Result {
    let mut h = common::harness(Page::Clicks)?;
    h.get_by_text("Count").click()?;
    expect(h.get_by_text("Clicks: 1")).soft().to_be_visible()?;
    expect(h.get_by_text("Count"))
        .message("a plain iced button is inferred as its label's text")
        .soft()
        .to_have_role(Role::Text)?;
    h.finish()
}
// --8<-- [end:soft]

// --8<-- [start:messages]
// milestone: Core
#[test]
fn the_message_log_shows_each_click() -> icedwright::Result {
    let mut h = common::harness(Page::Clicks)?;
    let before = h.mark();
    h.get_by_text("Count").click()?;
    h.get_by_text("Count").click()?;
    h.expect_messages()
        .since(before)
        .to_match_count(message!(Message::Clicks(ClicksMessage::Count)), 2)?;
    let after = h.mark();
    h.expect_messages()
        .since(after)
        .not()
        .during(VirtualDuration::from_secs(1))
        .to_match(message!(Message::Clicks(_)))?;
    Ok(())
}
// --8<-- [end:messages]
