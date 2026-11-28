//! A zero-delay `tooltip` opens in the event that hovers it, so hovering it is the same in
//! every fresh harness and the pointer is never moved off it.

mod common;

use icedwright::Frame;
use icedwright::units::Rect;
use widget_zoo::Page;

/// The pixels that differ between two frames of one size, outside `area`.
fn changed_outside(before: &Frame, after: &Frame, area: Rect) -> usize {
    let width = before.size().get().width;
    let inside = |index: usize| {
        let x = (index as u32 % width) as f32;
        let y = (index as u32 / width) as f32;
        x >= area.x && x < area.x + area.width && y >= area.y && y < area.y + area.height
    };
    before
        .rgba()
        .chunks(4)
        .zip(after.rgba().chunks(4))
        .enumerate()
        .filter(|(index, (a, b))| a != b && !inside(*index))
        .count()
}

// milestone: Core
#[test]
fn a_zero_delay_tooltip_opens_the_same_way_in_twenty_harnesses() -> icedwright::Result {
    let mut opened: Vec<Vec<u8>> = Vec::new();
    for _ in 0..20 {
        let mut h = common::harness(Page::Widgets)?;
        let window = h.main_window()?.id();
        let resolved = h.get_by_text("Tooltip").resolve()?;
        let trigger = resolved
            .node()
            .and_then(|node| node.parent)
            .and_then(|parent| resolved.tree.get(parent))
            .map(|button| button.bounds)
            .ok_or_else(|| icedwright::Error::other(std::io::Error::other("no trigger")))?;
        let before = h.render(window)?;
        let done = h.get_by_text("Tooltip").hover()?;
        assert!(!done.report.cursor_left, "{:?}", done.report);
        assert_eq!(h.real_clock_deadline(window)?.tooltip_leaves, 0);
        let after = h.render(window)?;
        assert!(
            changed_outside(&before, &after, trigger) > 0,
            "the bubble is drawn outside its trigger"
        );
        opened.push(after.into_rgba());
    }
    assert!(opened.windows(2).all(|pair| pair[0] == pair[1]));
    Ok(())
}
