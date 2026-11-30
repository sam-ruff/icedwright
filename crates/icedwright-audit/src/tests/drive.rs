//! The recording order, against a fake app with a row of focusable buttons.

use std::sync::Arc;

use iced_core::mouse::Interaction;
use icedwright_check::{LayerCursors, Rgba};
use icedwright_semantics::{Layer, SemanticTree, TreeBuilder, WindowId};
use icedwright_types::{CursorSeen, Frame, Logical, Point, Rect, role};

use super::{TestResult, frame, rect, window};
use crate::drive::{AuditDriver, record};
use crate::error::AuditError;
use crate::rule::Needs;
use crate::rules::next_focus;
use crate::{Audit, HoverMessage, Rule};

/// A fake app: buttons in a row, iced's focus rules, Tab wired or not, a pointer that reads
/// `Pointer` over one container, and a log of every call.
struct FakeApp {
    tree: Arc<SemanticTree>,
    chain: Vec<Logical<Rect>>,
    focused: Option<usize>,
    tab_wired: bool,
    ring: bool,
    pointer: Option<Logical<Point>>,
    clickable: Logical<Rect>,
    log: Vec<String>,
    /// Messages the app received: one each time the pointer enters `clickable`.
    messages: Vec<String>,
}

impl FakeApp {
    fn new(tab_wired: bool, ring: bool, focused: Option<usize>) -> Self {
        let tree = TreeBuilder::window("Fake")
            .child(role::Button, "One", |b| b.bounds(0.0, 0.0, 30.0, 30.0))
            .child(role::Button, "Two", |b| b.bounds(40.0, 0.0, 30.0, 30.0))
            .child(role::Button, "Three", |b| b.bounds(80.0, 0.0, 30.0, 30.0))
            .build();
        let chain = [0.0, 40.0, 80.0]
            .iter()
            .map(|x| Logical(rect(*x, 0.0, 30.0, 30.0)))
            .collect();
        Self {
            tree: Arc::new(tree),
            chain,
            focused,
            tab_wired,
            ring,
            pointer: Some(Logical(Point::new(5.0, 5.0))),
            clickable: Logical(rect(0.0, 0.0, 40.0, 20.0)),
            log: Vec::new(),
            messages: Vec::new(),
        }
    }

    fn over_clickable(&self, at: Logical<Point>) -> bool {
        let inside = self.clickable.get();
        at.0.x >= inside.x
            && at.0.x < inside.x + inside.width
            && at.0.y >= inside.y
            && at.0.y < inside.y + inside.height
    }

    /// Moves the pointer, sending `Entered` when it comes into `clickable` from outside.
    fn move_pointer(&mut self, to: Option<Logical<Point>>) {
        let was = self.pointer.is_some_and(|at| self.over_clickable(at));
        let is = to.is_some_and(|at| self.over_clickable(at));
        if is && !was {
            self.messages.push("Entered".to_owned());
        }
        self.pointer = to;
    }
}

impl AuditDriver for FakeApp {
    fn settle(&mut self) -> Result<(), AuditError> {
        Ok(())
    }

    fn tree(&mut self) -> Result<Arc<SemanticTree>, AuditError> {
        Ok(self.tree.clone())
    }

    fn windows(&self) -> Vec<WindowId> {
        vec![window(&self.tree)]
    }

    fn focused_window(&self) -> Option<WindowId> {
        Some(window(&self.tree))
    }

    fn render(&mut self, _window: WindowId) -> Result<Frame, AuditError> {
        self.log.push("render".to_owned());
        let ring = self
            .focused
            .filter(|_| self.ring)
            .and_then(|i| self.chain.get(i).copied());
        Ok(frame(120, 80, |x, y| {
            let on_ring = ring.is_some_and(|r| {
                let r = r.get();
                x as f32 >= r.x && (x as f32) < r.x + r.width && y == 30
            });
            if on_ring { Rgba::BLACK } else { Rgba::WHITE }
        }))
    }

    fn focusables(&mut self, _window: WindowId) -> Result<usize, AuditError> {
        Ok(self.chain.len())
    }

    fn focused_bounds(&mut self, _window: WindowId) -> Result<Option<Logical<Rect>>, AuditError> {
        Ok(self.focused.and_then(|i| self.chain.get(i).copied()))
    }

    fn focus_next(&mut self, _window: WindowId) -> Result<(), AuditError> {
        self.log.push("focus_next".to_owned());
        self.focused = next_focus(self.chain.len(), self.focused);
        Ok(())
    }

    fn press_tab(&mut self, window: WindowId) -> Result<(), AuditError> {
        self.log.push("tab".to_owned());
        if self.tab_wired {
            self.focused = next_focus(self.chain.len(), self.focused);
        }
        let _ = window;
        Ok(())
    }

    fn pointer(&self, _window: WindowId) -> Result<Option<Logical<Point>>, AuditError> {
        Ok(self.pointer)
    }

    fn hover(&mut self, _window: WindowId, at: Logical<Point>) -> Result<Interaction, AuditError> {
        self.log.push("hover".to_owned());
        self.move_pointer(Some(at));
        Ok(if self.over_clickable(at) {
            Interaction::Pointer
        } else {
            Interaction::None
        })
    }

    fn layer_readings(
        &mut self,
        _window: WindowId,
        at: Logical<Point>,
    ) -> Result<LayerCursors, AuditError> {
        self.log.push(format!("layers at {},{}", at.0.x, at.0.y));
        self.move_pointer(Some(at));
        Ok(LayerCursors::new().with(Layer::Base, CursorSeen::Unavailable))
    }

    fn put_pointer(
        &mut self,
        _window: WindowId,
        to: Option<Logical<Point>>,
    ) -> Result<(), AuditError> {
        self.log.push("put_pointer".to_owned());
        self.move_pointer(to);
        Ok(())
    }

    fn message_count(&self) -> usize {
        self.messages.len()
    }

    fn messages_since(&self, from: usize) -> Vec<String> {
        self.messages.get(from..).unwrap_or_default().to_vec()
    }
}

#[test]
fn the_walk_takes_count_plus_one_steps_and_leaves_focus_where_it_was() -> TestResult {
    for start in [None, Some(0), Some(2)] {
        let mut app = FakeApp::new(true, true, start);
        let recording = record(&mut app, &[Needs::FocusWalk])?;
        let walk = recording.walk.ok_or("no walk")?;
        assert_eq!(walk.steps.len(), 4);
        assert!(walk.restored(), "from {start:?}");
        assert_eq!(app.focused, start);
        assert_eq!(walk.chain().len(), 3);
        assert!(recording.frames.is_empty(), "no frame was asked for");
    }
    Ok(())
}

#[test]
fn a_tab_press_is_undone_by_walking_on() -> TestResult {
    let mut app = FakeApp::new(true, true, Some(1));
    let recording = record(&mut app, &[Needs::FocusWalk, Needs::TabPress])?;
    let tab = recording.tab.ok_or("no tab press")?;
    assert_ne!(tab.before, tab.after);
    assert_eq!(app.focused, Some(1), "focus is back where it started");
    assert!(app.log.contains(&"tab".to_owned()));

    let mut unwired = FakeApp::new(false, true, None);
    let recording = record(&mut unwired, &[Needs::FocusWalk, Needs::TabPress])?;
    let report = recording.evaluate(&Audit::wcag22_aa().only(&[Rule::TabMovesFocus]))?;
    assert_eq!(report.findings.len(), 1);
    assert_eq!(
        report.findings[0].rule,
        crate::RuleRef::Builtin(Rule::TabMovesFocus)
    );
    Ok(())
}

#[test]
fn frames_are_taken_either_side_of_each_focus_step() -> TestResult {
    let mut app = FakeApp::new(true, false, None);
    let recording = record(&mut app, &[Needs::FocusWalk, Needs::FocusFrames])?;
    let pairs = recording.focus_frames.as_ref().ok_or("no frames")?;
    assert_eq!(pairs.len(), 3, "one pair for each button");
    let report = recording.evaluate(&Audit::wcag22_aa().only(&[Rule::FocusVisible]))?;
    assert_eq!(report.findings.len(), 3, "no ring is drawn");

    let mut ringed = FakeApp::new(true, true, None);
    let recording = record(&mut ringed, &[Needs::FocusWalk, Needs::FocusFrames])?;
    let report = recording.evaluate(&Audit::wcag22_aa().only(&[Rule::FocusVisible]))?;
    assert!(report.findings.is_empty(), "{report}");
    Ok(())
}

#[test]
fn the_pointer_probe_puts_the_pointer_back() -> TestResult {
    let mut app = FakeApp::new(true, true, None);
    app.tree = Arc::new(super::pointer::tree());
    let recording = record(&mut app, &[Needs::PointerReadings])?;
    let readings = recording.pointer.as_ref().ok_or("no readings")?;
    assert_eq!(readings.len(), 2, "both bare containers are hovered");
    assert_eq!(
        app.log,
        ["hover", "hover", "put_pointer"].map(str::to_owned),
        "one move back, after every hover"
    );
    assert_eq!(app.pointer, Some(Logical(Point::new(5.0, 5.0))));
    let report = recording.evaluate(
        &Audit::wcag22_aa()
            .probe_pointer(true)
            .only(&[Rule::UnannotatedControl]),
    )?;
    assert_eq!(
        report.findings.len(),
        1,
        "only the container that shows a pointer"
    );
    Ok(())
}

#[test]
fn the_messages_hovering_caused_are_listed_with_the_node_hovered() -> TestResult {
    let mut app = FakeApp::new(true, true, None);
    app.tree = Arc::new(super::pointer::tree());
    app.pointer = None;
    let recording = record(&mut app, &[Needs::PointerReadings])?;
    let readings = recording.pointer.as_ref().ok_or("no readings")?;
    let first = readings.first().ok_or("no first reading")?;
    let hovered = app.tree.get(first.node).map(|node| node.path.clone());
    assert_eq!(
        recording.hover_messages,
        vec![HoverMessage {
            hovered: hovered.clone(),
            message: "Entered".to_owned(),
        }]
    );
    let report = recording.evaluate(&Audit::wcag22_aa().only(&[Rule::UnannotatedControl]))?;
    assert_eq!(report.hover_messages, recording.hover_messages);
    let text = report.to_string();
    let hovered = hovered.ok_or("the hovered node has no path")?;
    assert!(
        text.contains(&format!(
            "the pointer probe caused 1 message, which the app received:\n  hovering {hovered}: Entered"
        )),
        "{text}"
    );
    Ok(())
}

#[test]
fn messages_from_putting_the_pointer_back_are_listed_too() -> TestResult {
    let mut app = FakeApp::new(true, true, None);
    app.tree = Arc::new(super::pointer::tree());
    app.pointer = Some(Logical(Point::new(100.0, 100.0)));
    app.clickable = Logical(rect(90.0, 90.0, 20.0, 20.0));
    let recording = record(&mut app, &[Needs::PointerReadings])?;
    assert_eq!(
        recording.hover_messages,
        vec![HoverMessage {
            hovered: None,
            message: "Entered".to_owned(),
        }]
    );
    let report = recording.evaluate(&Audit::wcag22_aa().only(&[Rule::UnannotatedControl]))?;
    assert!(
        report
            .to_string()
            .contains("  putting the pointer back: Entered"),
        "{report}"
    );
    Ok(())
}

#[test]
fn a_probe_that_causes_nothing_lists_nothing() -> TestResult {
    let mut app = FakeApp::new(true, true, None);
    app.tree = Arc::new(super::pointer::tree());
    app.clickable = Logical(rect(500.0, 500.0, 10.0, 10.0));
    let recording = record(&mut app, &[Needs::PointerReadings])?;
    assert!(recording.hover_messages.is_empty());
    let report = recording.evaluate(&Audit::wcag22_aa().only(&[Rule::UnannotatedControl]))?;
    assert!(
        !report.to_string().contains("pointer probe caused"),
        "{report}"
    );
    Ok(())
}

#[test]
fn layer_readings_are_taken_over_the_focused_node_and_the_pointer_put_back() -> TestResult {
    let mut app = FakeApp::new(true, true, None);
    app.tree = Arc::new(
        TreeBuilder::window("Fake")
            .child(role::TextBox, "Name", |t| {
                t.focused(true).bounds(10.0, 40.0, 100.0, 20.0)
            })
            .build(),
    );
    let recording = record(&mut app, &[Needs::LayerReadings])?;
    assert_eq!(
        recording.cursors,
        Some(LayerCursors::new().with(Layer::Base, CursorSeen::Unavailable))
    );
    assert_eq!(app.log, ["layers at 60,50", "put_pointer"]);
    assert_eq!(app.pointer, Some(Logical(Point::new(5.0, 5.0))));
    let report = recording.evaluate(&Audit::wcag22_aa().only(&[Rule::FocusNotObscured]))?;
    assert_eq!(report.findings.len(), 1, "{report}");

    let mut unfocused = FakeApp::new(true, true, None);
    let recording = record(&mut unfocused, &[Needs::LayerReadings])?;
    assert_eq!(recording.cursors, Some(LayerCursors::new()));
    assert!(unfocused.log.is_empty(), "{:?}", unfocused.log);
    Ok(())
}

#[test]
fn only_what_is_needed_is_recorded() -> TestResult {
    let mut app = FakeApp::new(true, true, None);
    let recording = record(&mut app, &[Needs::Tree])?;
    assert!(recording.walk.is_none() && recording.tab.is_none());
    assert!(recording.frames.is_empty() && recording.pointer.is_none());
    assert!(app.log.is_empty(), "{:?}", app.log);
    Ok(())
}
