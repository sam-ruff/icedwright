//! Running an audit on a live harness: recording what the active rules need through an
//! [`AuditDriver`], then evaluating it.
//!
//! The recording is a pure function over the driver, so its order of steps (the focus walk
//! of `focusables + 1` steps that leaves focus where it found it, the Tab press and the walk
//! back, frames either side of each focus step, the pointer probe and putting the cursor
//! back) is tested against a fake driver, and [`Harness`] is the real one.

use std::sync::Arc;

use iced_core::mouse::Interaction;
use iced_core::widget::operation::focusable::{self, Focusable};
use iced_core::widget::operation::{Operation, Outcome};
use iced_core::{Event, Rectangle, mouse, window};
use icedwright::{Harness, RenderOptions, TestProgram};
use icedwright_check::actionability::visible_part;
use icedwright_check::input::{Gesture, gesture_events};
use icedwright_check::{KeyboardLayout, LayerCursors};
use icedwright_semantics::{NodePath, SemanticTree, WindowId};
use icedwright_types::{Frame, Logical, Point, Rect, Size};

use crate::audit::Audit;
use crate::error::AuditError;
use crate::input::{AuditInput, FocusFrames, FocusWalk, PointerReading, TabPress};
use crate::report::{AuditReport, HoverMessage};
use crate::rule::Needs;
use crate::rules::{chain_nodes, hover_targets, walk_length};

/// What an audit needs from the app it audits. [`Harness`] implements it; the audit's own
/// tests use a fake.
pub trait AuditDriver {
    /// Runs the app until nothing is left to do.
    fn settle(&mut self) -> Result<(), AuditError>;
    /// The tree of every window.
    fn tree(&mut self) -> Result<Arc<SemanticTree>, AuditError>;
    /// Every open window.
    fn windows(&self) -> Vec<WindowId>;
    /// The focused window, where keyboard input goes.
    fn focused_window(&self) -> Option<WindowId>;
    /// The window drawn with the caret hidden.
    fn render(&mut self, window: WindowId) -> Result<Frame, AuditError>;
    /// How many widgets in the window can take focus.
    fn focusables(&mut self, window: WindowId) -> Result<usize, AuditError>;
    /// The bounds of the focused widget, if any.
    fn focused_bounds(&mut self, window: WindowId) -> Result<Option<Logical<Rect>>, AuditError>;
    /// Applies iced's `focus_next` operation, publishing no messages.
    fn focus_next(&mut self, window: WindowId) -> Result<(), AuditError>;
    /// Presses and releases Tab, as a person would.
    fn press_tab(&mut self, window: WindowId) -> Result<(), AuditError>;
    /// Where the pointer is, or `None` when it is outside the window.
    fn pointer(&self, window: WindowId) -> Result<Option<Logical<Point>>, AuditError>;
    /// Moves the pointer to `at` and returns the interaction the window then asks for.
    fn hover(&mut self, window: WindowId, at: Logical<Point>) -> Result<Interaction, AuditError>;
    /// Moves the pointer to `at` and returns the cursor each layer was handed for that move.
    fn layer_readings(
        &mut self,
        window: WindowId,
        at: Logical<Point>,
    ) -> Result<LayerCursors, AuditError>;
    /// Moves the pointer back to `to`, or out of the window.
    fn put_pointer(
        &mut self,
        window: WindowId,
        to: Option<Logical<Point>>,
    ) -> Result<(), AuditError>;
    /// How many messages the app has received so far.
    fn message_count(&self) -> usize;
    /// The `Debug` text of every message after the first `from`.
    fn messages_since(&self, from: usize) -> Vec<String>;
}

/// Everything one audit recorded, owned, so an [`AuditInput`] can borrow it.
#[derive(Debug, Clone)]
pub struct Recording {
    /// The tree the rules read.
    pub tree: Arc<SemanticTree>,
    /// A frame per window.
    pub frames: Vec<(WindowId, Frame)>,
    /// The focus walk.
    pub walk: Option<FocusWalk>,
    /// The Tab press.
    pub tab: Option<TabPress>,
    /// The frames either side of each step of the walk that landed on a node.
    pub focus_frames: Option<Vec<(NodePath, Frame, Frame)>>,
    /// The pointer probe's readings.
    pub pointer: Option<Vec<PointerReading>>,
    /// The layer readings with the pointer over the focused node.
    pub cursors: Option<LayerCursors>,
    /// The messages the pointer probe and the layer readings caused.
    pub hover_messages: Vec<HoverMessage>,
}

impl Recording {
    /// Evaluates `audit` over the recording.
    pub fn evaluate(&self, audit: &Audit) -> Result<AuditReport, AuditError> {
        let focus_frames: Option<Vec<FocusFrames<'_>>> = self.focus_frames.as_ref().map(|pairs| {
            pairs
                .iter()
                .map(|(node, before, after)| FocusFrames {
                    node,
                    before,
                    after,
                })
                .collect()
        });
        let mut input = AuditInput::new(&self.tree);
        for (window, frame) in &self.frames {
            input = input.frame(*window, frame);
        }
        if let Some(walk) = &self.walk {
            input = input.focus_walk(walk);
        }
        if let Some(tab) = self.tab {
            input = input.tab_press(tab);
        }
        if let Some(frames) = &focus_frames {
            input = input.focus_frames(frames);
        }
        if let Some(readings) = &self.pointer {
            input = input.pointer_readings(readings);
        }
        if let Some(cursors) = &self.cursors {
            input = input.cursors(cursors);
        }
        let mut report = audit.evaluate(&input)?;
        report.hover_messages.clone_from(&self.hover_messages);
        Ok(report)
    }
}

/// Records what `needs` asks for, leaving focus and the pointer where they were.
pub fn record(driver: &mut impl AuditDriver, needs: &[Needs]) -> Result<Recording, AuditError> {
    driver.settle()?;
    let tree = driver.tree()?;
    let wants = |need: Needs| needs.contains(&need);
    let mut recording = Recording {
        tree: tree.clone(),
        frames: Vec::new(),
        walk: None,
        tab: None,
        focus_frames: None,
        pointer: None,
        cursors: None,
        hover_messages: Vec::new(),
    };
    if wants(Needs::Frame) {
        for window in driver.windows() {
            let frame = driver.render(window)?;
            recording.frames.push((window, frame));
        }
    }
    let keyboard = wants(Needs::FocusWalk) || wants(Needs::TabPress) || wants(Needs::FocusFrames);
    if let (true, Some(window)) = (keyboard, driver.focused_window()) {
        let (walk, frames) = walk(driver, window, &tree, wants(Needs::FocusFrames))?;
        if wants(Needs::TabPress) {
            recording.tab = Some(tab(driver, window, &walk)?);
        }
        recording.focus_frames = frames;
        recording.walk = Some(walk);
    }
    if wants(Needs::PointerReadings) {
        let (readings, messages) = probe_pointer(driver, &tree)?;
        recording.pointer = Some(readings);
        recording.hover_messages = messages;
    }
    if wants(Needs::LayerReadings) {
        let (cursors, messages) = read_layers(driver, &tree)?;
        recording.cursors = Some(cursors);
        recording.hover_messages.extend(messages);
    }
    driver.settle()?;
    Ok(recording)
}

/// Hovers the focused node, in the focused window when it has one, and reads which layers
/// were handed the cursor, then puts the pointer back. No focused node reads nothing.
fn read_layers(
    driver: &mut impl AuditDriver,
    tree: &SemanticTree,
) -> Result<(LayerCursors, Vec<HoverMessage>), AuditError> {
    let focused_window = driver.focused_window();
    let focused: Vec<_> = tree
        .iter()
        .filter(|n| n.states.focused == Some(true))
        .collect();
    let node = focused
        .iter()
        .find(|n| Some(n.window) == focused_window)
        .or_else(|| focused.first())
        .copied();
    let Some((node, visible)) = node.and_then(|n| Some((n, visible_part(n)?))) else {
        return Ok((LayerCursors::new(), Vec::new()));
    };
    let window = node.window;
    let back = driver.pointer(window)?;
    let from = driver.message_count();
    let cursors = driver.layer_readings(window, Logical(visible.center()))?;
    let mut messages = caused(driver, Some(&node.path), from);
    let from = driver.message_count();
    driver.put_pointer(window, back)?;
    messages.extend(caused(driver, None, from));
    Ok((cursors, messages))
}

type Walked = (FocusWalk, Option<Vec<(NodePath, Frame, Frame)>>);

/// Walks `focus_next` once round the chain and back to the starting focus, rendering either
/// side of each step when `frames` is on.
fn walk(
    driver: &mut impl AuditDriver,
    window: WindowId,
    tree: &SemanticTree,
    frames: bool,
) -> Result<Walked, AuditError> {
    let count = driver.focusables(window)?;
    let start = driver.focused_bounds(window)?;
    let mut steps = Vec::with_capacity(walk_length(count));
    let mut pairs = frames.then(Vec::new);
    for _ in 0..walk_length(count) {
        let before = match pairs {
            Some(_) => Some(driver.render(window)?),
            None => None,
        };
        driver.focus_next(window)?;
        let bounds = driver.focused_bounds(window)?;
        steps.push(bounds);
        let (Some(pairs), Some(before), Some(bounds)) = (pairs.as_mut(), before, bounds) else {
            continue;
        };
        let one = FocusWalk {
            window: Some(window),
            start: None,
            steps: vec![Some(bounds)],
        };
        let Some(node) = chain_nodes(tree, &one)
            .first()
            .and_then(|id| tree.get(*id))
            .map(|node| node.path.clone())
        else {
            continue;
        };
        let after = driver.render(window)?;
        pairs.push((node, before, after));
    }
    let walk = FocusWalk {
        window: Some(window),
        start,
        steps,
    };
    Ok((walk, pairs))
}

/// Presses Tab once, then walks back to the focus the press started from.
fn tab(
    driver: &mut impl AuditDriver,
    window: WindowId,
    walk: &FocusWalk,
) -> Result<TabPress, AuditError> {
    let before = driver.focused_bounds(window)?;
    driver.press_tab(window)?;
    let after = driver.focused_bounds(window)?;
    let mut now = after;
    for _ in 0..walk.steps.len() {
        if now == before {
            break;
        }
        driver.focus_next(window)?;
        now = driver.focused_bounds(window)?;
    }
    Ok(TabPress { before, after })
}

/// Hovers each roleless leaf container and reads the interaction it asks for, then puts the
/// pointer back in every window it moved in, listing the messages each move caused.
fn probe_pointer(
    driver: &mut impl AuditDriver,
    tree: &SemanticTree,
) -> Result<(Vec<PointerReading>, Vec<HoverMessage>), AuditError> {
    let mut readings = Vec::new();
    let mut messages = Vec::new();
    let mut moved: Vec<(WindowId, Option<Logical<Point>>)> = Vec::new();
    for target in hover_targets(tree) {
        let Some(node) = tree.get(target.node) else {
            continue;
        };
        let window = node.window;
        if !moved.iter().any(|(w, _)| *w == window) {
            moved.push((window, driver.pointer(window)?));
        }
        let from = driver.message_count();
        let interaction = driver.hover(window, target.at)?;
        messages.extend(caused(driver, Some(&node.path), from));
        readings.push(PointerReading {
            node: target.node,
            interaction,
        });
    }
    for (window, to) in moved {
        let from = driver.message_count();
        driver.put_pointer(window, to)?;
        messages.extend(caused(driver, None, from));
    }
    Ok((readings, messages))
}

/// The messages after the first `from`, each tagged with the node being hovered.
fn caused(driver: &impl AuditDriver, hovered: Option<&NodePath>, from: usize) -> Vec<HoverMessage> {
    driver
        .messages_since(from)
        .into_iter()
        .map(|message| HoverMessage {
            hovered: hovered.cloned(),
            message,
        })
        .collect()
}

impl Audit {
    /// Settles the harness, records what the active rules need (frames, the focus walk, a
    /// Tab press, frames around focus, pointer readings), and evaluates. Focus and the pointer
    /// are left where they were; the Tab press and the pointer probe are real input, so the
    /// app sees them.
    #[must_use = "the report is the audit's result; use `assert` to fail on errors"]
    pub fn run(&self, harness: &mut Harness<impl TestProgram>) -> Result<AuditReport, AuditError> {
        record(harness, &self.needs())?.evaluate(self)
    }

    /// [`run`](Audit::run), failing with [`AuditError::Failed`] when any error-level finding
    /// is left after allows.
    pub fn assert(&self, harness: &mut Harness<impl TestProgram>) -> Result<(), AuditError> {
        self.run(harness)?.into_result().map(|_| ())
    }
}

impl From<icedwright::Error> for AuditError {
    fn from(error: icedwright::Error) -> Self {
        AuditError::Harness(Box::new(error))
    }
}

impl From<AuditError> for icedwright::Error {
    fn from(error: AuditError) -> Self {
        match error {
            AuditError::Harness(error) => *error,
            other => icedwright::Error::other(other),
        }
    }
}

/// The bounds of the first focused widget an operation visits.
struct FocusedBounds {
    found: Option<Rectangle>,
}

impl Operation<Option<Rectangle>> for FocusedBounds {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<Option<Rectangle>>)) {
        operate(self);
    }

    fn focusable(
        &mut self,
        _id: Option<&iced_core::widget::Id>,
        bounds: Rectangle,
        state: &mut dyn Focusable,
    ) {
        if self.found.is_none() && state.is_focused() {
            self.found = Some(bounds);
        }
    }

    fn finish(&self) -> Outcome<Option<Rectangle>> {
        Outcome::Some(self.found)
    }
}

fn window_id<P: TestProgram>(
    harness: &Harness<P>,
    window: WindowId,
) -> Result<window::Id, AuditError> {
    harness
        .window_of(window)
        .ok_or_else(|| AuditError::Harness(Box::new(icedwright::HarnessError::NoWindow.into())))
}

fn logical(rect: Rectangle) -> Logical<Rect> {
    Logical(Rect::new(
        Point::new(rect.x, rect.y),
        Size::new(rect.width, rect.height),
    ))
}

impl<P: TestProgram> AuditDriver for Harness<P> {
    fn settle(&mut self) -> Result<(), AuditError> {
        Ok(Harness::settle(self)?)
    }

    fn tree(&mut self) -> Result<Arc<SemanticTree>, AuditError> {
        Ok(Harness::tree(self)?)
    }

    fn windows(&self) -> Vec<WindowId> {
        Harness::windows(self)
            .into_iter()
            .filter_map(|id| self.tree_window(id).ok())
            .collect()
    }

    fn focused_window(&self) -> Option<WindowId> {
        self.focused().and_then(|id| self.tree_window(id).ok())
    }

    fn render(&mut self, window: WindowId) -> Result<Frame, AuditError> {
        let id = window_id(self, window)?;
        Ok(self.render_with(id, &RenderOptions::default())?)
    }

    fn focusables(&mut self, window: WindowId) -> Result<usize, AuditError> {
        let id = window_id(self, window)?;
        Ok(self
            .operate(id, focusable::count())?
            .map_or(0, |count| count.total))
    }

    fn focused_bounds(&mut self, window: WindowId) -> Result<Option<Logical<Rect>>, AuditError> {
        let id = window_id(self, window)?;
        let found = self.operate(id, FocusedBounds { found: None })?;
        Ok(found.flatten().map(logical))
    }

    fn focus_next(&mut self, window: WindowId) -> Result<(), AuditError> {
        let id = window_id(self, window)?;
        let _ = self.operate(id, focusable::focus_next::<()>())?;
        Ok(())
    }

    fn press_tab(&mut self, window: WindowId) -> Result<(), AuditError> {
        let id = window_id(self, window)?;
        let tab = Gesture::Chord(icedwright::chord!(Tab));
        let held = self.keyboard().held();
        for batch in gesture_events(&tab, None, held, &KeyboardLayout::uk()) {
            let _ = self.send_to(id, &batch)?;
        }
        Ok(())
    }

    fn pointer(&self, window: WindowId) -> Result<Option<Logical<Point>>, AuditError> {
        let id = window_id(self, window)?;
        Ok(match self.cursor(id)? {
            mouse::Cursor::Available(point) => Some(Logical(Point::new(point.x, point.y))),
            _ => None,
        })
    }

    fn hover(&mut self, window: WindowId, at: Logical<Point>) -> Result<Interaction, AuditError> {
        let id = window_id(self, window)?;
        let position = iced_core::Point::new(at.0.x, at.0.y);
        let _ = self.send_to(id, &[Event::Mouse(mouse::Event::CursorMoved { position })])?;
        Ok(self.mouse_interaction(id)?)
    }

    fn layer_readings(
        &mut self,
        window: WindowId,
        at: Logical<Point>,
    ) -> Result<LayerCursors, AuditError> {
        let id = window_id(self, window)?;
        let position = iced_core::Point::new(at.0.x, at.0.y);
        let moved = Event::Mouse(mouse::Event::CursorMoved { position });
        Ok(self.send_probed(id, &[moved])?.cursors)
    }

    fn put_pointer(
        &mut self,
        window: WindowId,
        to: Option<Logical<Point>>,
    ) -> Result<(), AuditError> {
        let id = window_id(self, window)?;
        let event = match to {
            Some(at) => mouse::Event::CursorMoved {
                position: iced_core::Point::new(at.0.x, at.0.y),
            },
            None => mouse::Event::CursorLeft,
        };
        let _ = self.send_to(id, &[Event::Mouse(event)])?;
        Ok(())
    }

    fn message_count(&self) -> usize {
        self.messages().len()
    }

    fn messages_since(&self, from: usize) -> Vec<String> {
        self.messages()
            .get(from..)
            .unwrap_or_default()
            .iter()
            .map(|record| record.debug.clone())
            .collect()
    }
}
