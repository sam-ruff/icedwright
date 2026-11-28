//! Folds real input events into gestures, following the merge rules of `iced_test`'s
//! `Interaction::merge` (a move then a press is a press there, a press and release at one
//! point is a click, typed text is joined, a key press and release is one key), plus named
//! keys and chords with modifiers, drags, scroll folding per scrollable, and fills.

use std::sync::Arc;

use icedwright_locator::{Suggestion, suggest};
use icedwright_protocol::{WireButton, WireEvent, WireKey, WireModifiers, WireScrollDelta};
use icedwright_semantics::{NodeId, NodePath, SemanticTree, StateName, Value};
use icedwright_types::input::{Chord, Keystroke, ModifierSet};
use icedwright_types::{Checked, Point, Role};

use crate::services::Observed;

/// iced's scrollables move 60 logical pixels per wheel line.
const LINE: f32 = 60.0;

/// A press and release closer than this is a click rather than a drag.
const CLICK_SLOP: f32 = 1.0;

/// The widget an input went to, as the tree it was delivered against saw it.
#[derive(Debug, Clone, PartialEq)]
pub struct TargetNode {
    /// Its stable path.
    pub path: NodePath,
    /// Its role.
    pub role: Role,
    /// The recommended locator, or `None` when no locator finds exactly this node.
    pub suggestion: Option<Suggestion>,
    /// Its checked state, for checkable roles.
    pub checked: Option<bool>,
}

/// Where an input went: always a point, and the widget there when the tree had one.
#[derive(Debug, Clone, PartialEq)]
pub struct Target {
    /// The point, in window coordinates.
    pub point: Point,
    /// The widget.
    pub node: Option<TargetNode>,
}

/// What a recorded expectation checks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Assertion {
    /// `to_be_visible()`.
    Visible,
    /// `to_have_text(..)`.
    Text(String),
}

/// One thing the person did.
#[derive(Debug, Clone, PartialEq)]
pub enum Gesture {
    /// A press and release in one place.
    Click {
        /// Where.
        target: Target,
        /// Which button.
        button: WireButton,
        /// Modifiers held.
        modifiers: ModifierSet,
        /// A note for the code, such as a likely double click.
        note: Option<&'static str>,
    },
    /// A press, moves and a release somewhere else.
    Drag {
        /// Where the press was.
        from: Target,
        /// Where the release was.
        to: Target,
    },
    /// A click into an input followed by typing that left exactly that text in it.
    Fill {
        /// The input.
        target: Target,
        /// The text.
        text: String,
    },
    /// Typed text that did not end up as an input's whole value.
    Type {
        /// The text.
        text: String,
    },
    /// A key that types nothing, or any key with Control, Alt or the logo key held.
    Press {
        /// The chord.
        chord: Chord,
    },
    /// Wheel movement over one scrollable.
    Scroll {
        /// The scrollable, or the point when there is none.
        target: Target,
        /// The total movement in logical pixels.
        delta: (f32, f32),
    },
    /// Wheel movement that brought the next gesture's widget on screen.
    ScrollIntoView {
        /// That widget.
        target: Target,
    },
    /// An expectation picked by hand.
    Expect {
        /// What it checks.
        target: Target,
        /// The check.
        assertion: Assertion,
    },
}

#[derive(Debug, Clone)]
struct Recorded {
    gesture: Gesture,
    tree: Arc<SemanticTree>,
    after: Option<Arc<SemanticTree>>,
}

#[derive(Debug, Clone)]
struct Press {
    button: WireButton,
    at: Point,
    tree: Arc<SemanticTree>,
}

/// Turns observed events into gestures.
#[derive(Debug, Clone, Default)]
pub struct Recorder {
    cursor: Option<Point>,
    modifiers: WireModifiers,
    press: Option<Press>,
    typing: Option<(String, Arc<SemanticTree>)>,
    scrolling: Option<(Target, (f32, f32), Arc<SemanticTree>)>,
    done: Vec<Recorded>,
    latest: Option<Arc<SemanticTree>>,
}

fn modifier_set(modifiers: WireModifiers) -> ModifierSet {
    let mut set = ModifierSet::NONE;
    if modifiers.control {
        set = set.union(ModifierSet::CONTROL);
    }
    if modifiers.alt {
        set = set.union(ModifierSet::ALT);
    }
    if modifiers.shift {
        set = set.union(ModifierSet::SHIFT);
    }
    if modifiers.logo {
        set = set.union(ModifierSet::META);
    }
    set
}

/// The node to name for `point`: the hit node, or its nearest ancestor that a locator can
/// find, since unnamed generics share their parent's path.
/// The node drawn on top at `point` in the first window, as `SemanticTree::hit_test` finds it
/// but passing over unnamed generics: a `stack` layer that spans the window is one, and
/// would otherwise hide everything under it.
fn hit(tree: &SemanticTree, point: Point) -> Option<NodeId> {
    let window = tree.get(*tree.roots().first()?)?.window;
    tree.iter()
        .filter(|n| n.window == window && !n.states.hidden && !n.ignored)
        .filter(|n| n.visible_bounds.is_some_and(|b| b.contains(point)))
        .max_by_key(|n| (n.layer, n.order))
        .map(|n| n.id)
}

pub(crate) fn findable_at(
    tree: &SemanticTree,
    point: Point,
) -> Option<(NodeId, Option<Suggestion>)> {
    let hit = hit(tree, point)?;
    let candidates: Vec<NodeId> = std::iter::once(hit)
        .chain(tree.ancestors(hit))
        .filter(|id| {
            tree.get(*id)
                .is_some_and(|n| !n.ignored && n.role != Role::Window)
        })
        .collect();
    let interactive = candidates
        .iter()
        .copied()
        .find(|id| tree.get(*id).is_some_and(|n| n.role.is_interactive()));
    let chosen = match interactive {
        Some(id) => Some(id),
        None => candidates.iter().copied().find(|id| {
            tree.get(*id)
                .is_some_and(|n| !suggest(tree, &n.path).is_empty())
        }),
    }
    .or_else(|| candidates.first().copied())?;
    let suggestion = tree
        .get(chosen)
        .and_then(|n| suggest(tree, &n.path).into_iter().next());
    Some((chosen, suggestion))
}

/// The target at `point` in `tree`.
#[must_use]
pub fn target_at(tree: &SemanticTree, point: Point) -> Target {
    let node =
        findable_at(tree, point).and_then(|(id, suggestion)| target_node(tree, id, suggestion));
    Target { point, node }
}

/// The target for a node picked by hand, such as for an expectation.
#[must_use]
pub fn target_of(tree: &SemanticTree, id: NodeId) -> Target {
    let point = tree
        .get(id)
        .map(|n| {
            Point::new(
                n.bounds.x + n.bounds.width / 2.0,
                n.bounds.y + n.bounds.height / 2.0,
            )
        })
        .unwrap_or(Point::new(0.0, 0.0));
    let suggestion = tree
        .get(id)
        .and_then(|n| suggest(tree, &n.path).into_iter().next());
    Target {
        point,
        node: target_node(tree, id, suggestion),
    }
}

fn target_node(
    tree: &SemanticTree,
    id: NodeId,
    suggestion: Option<Suggestion>,
) -> Option<TargetNode> {
    let node = tree.get(id)?;
    let checked = node
        .states
        .get(StateName::Checked)
        .map(|value| value.as_checked() == Checked::True);
    Some(TargetNode {
        path: node.path.clone(),
        role: node.role,
        suggestion,
        checked,
    })
}

fn scroll_target(tree: &SemanticTree, point: Point) -> Target {
    let scrollable = (|| {
        let window = tree.get(*tree.roots().first()?)?.window;
        let hit = tree.hit_test(window, point)?;
        std::iter::once(hit)
            .chain(tree.ancestors(hit))
            .find(|id| tree.get(*id).is_some_and(|n| n.scroll.is_some()))
    })();
    match scrollable {
        Some(id) => {
            let suggestion = tree
                .get(id)
                .and_then(|n| suggest(tree, &n.path).into_iter().next());
            Target {
                point,
                node: target_node(tree, id, suggestion),
            }
        }
        None => Target { point, node: None },
    }
}

fn pixels(delta: WireScrollDelta) -> (f32, f32) {
    match delta {
        WireScrollDelta::Lines { x, y } => (x * LINE, y * LINE),
        WireScrollDelta::Pixels { x, y } => (x, y),
    }
}

impl Recorder {
    /// A recorder with nothing seen yet.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    fn finish_gesture(&mut self, gesture: Gesture, tree: Arc<SemanticTree>) {
        self.done.push(Recorded {
            gesture,
            tree,
            after: None,
        });
    }

    /// Typing and scrolling end when another event arrives, so the tree that event was
    /// delivered against is the one after them.
    fn end_typing(&mut self) {
        if let Some((text, tree)) = self.typing.take() {
            self.done.push(Recorded {
                gesture: Gesture::Type { text },
                tree,
                after: self.latest.clone(),
            });
        }
    }

    fn end_scrolling(&mut self) {
        if let Some((target, delta, tree)) = self.scrolling.take() {
            self.done.push(Recorded {
                gesture: Gesture::Scroll { target, delta },
                tree,
                after: self.latest.clone(),
            });
        }
    }

    /// Adds one observed event.
    pub fn push(&mut self, observed: &Observed) {
        let tree = Arc::clone(&observed.tree);
        for recorded in self.done.iter_mut().rev() {
            if recorded.after.is_some() {
                break;
            }
            recorded.after = Some(Arc::clone(&tree));
        }
        self.latest = Some(Arc::clone(&tree));
        match &observed.event {
            WireEvent::CursorMoved { position } => self.cursor = Some(*position),
            WireEvent::ModifiersChanged { modifiers } => self.modifiers = *modifiers,
            WireEvent::ButtonPressed { button } => {
                self.end_typing();
                self.end_scrolling();
                self.press = Some(Press {
                    button: *button,
                    at: self.cursor.unwrap_or(Point::new(0.0, 0.0)),
                    tree,
                });
            }
            WireEvent::ButtonReleased { button } => self.release(*button, tree),
            WireEvent::WheelScrolled { delta } => self.wheel(*delta, tree),
            WireEvent::KeyPressed {
                key,
                modifiers,
                text,
                ..
            } => self.key(key, *modifiers, text.as_deref(), tree),
            _ => {}
        }
    }

    fn release(&mut self, button: WireButton, tree: Arc<SemanticTree>) {
        let Some(press) = self.press.take() else {
            return;
        };
        if press.button != button {
            return;
        }
        let at = self.cursor.unwrap_or(press.at);
        let moved = (at.x - press.at.x).hypot(at.y - press.at.y);
        let gesture = if moved < CLICK_SLOP {
            Gesture::Click {
                target: target_at(&press.tree, press.at),
                button,
                modifiers: modifier_set(self.modifiers),
                note: None,
            }
        } else {
            Gesture::Drag {
                from: target_at(&press.tree, press.at),
                to: target_at(&tree, at),
            }
        };
        self.finish_gesture(gesture, press.tree);
    }

    fn wheel(&mut self, delta: WireScrollDelta, tree: Arc<SemanticTree>) {
        self.end_typing();
        let point = self.cursor.unwrap_or(Point::new(0.0, 0.0));
        let target = scroll_target(&tree, point);
        let (dx, dy) = pixels(delta);
        if let Some((current, total, _)) = &mut self.scrolling
            && current.node.as_ref().map(|n| &n.path) == target.node.as_ref().map(|n| &n.path)
        {
            *total = (total.0 + dx, total.1 + dy);
            return;
        }
        self.end_scrolling();
        self.scrolling = Some((target, (dx, dy), tree));
    }

    fn key(
        &mut self,
        key: &WireKey,
        modifiers: WireModifiers,
        text: Option<&str>,
        tree: Arc<SemanticTree>,
    ) {
        self.end_scrolling();
        let chorded = modifiers.control || modifiers.alt || modifiers.logo;
        let typed = text.filter(|t| !t.is_empty() && !t.chars().any(char::is_control));
        if let (Some(text), false) = (typed, chorded) {
            match &mut self.typing {
                Some((so_far, _)) => so_far.push_str(text),
                None => self.typing = Some((text.to_owned(), tree)),
            }
            return;
        }
        let keystroke = match key {
            WireKey::Named(named) => Keystroke::Named(*named),
            WireKey::Character(c) => match c.chars().next() {
                Some(c) => Keystroke::Character(c.to_ascii_lowercase()),
                None => return,
            },
            WireKey::Unidentified => return,
        };
        self.end_typing();
        self.finish_gesture(
            Gesture::Press {
                chord: Chord::new(modifier_set(modifiers), keystroke),
            },
            tree,
        );
    }

    /// Adds an expectation on node `id` of `tree`, the tree it was picked in.
    pub fn expect(&mut self, tree: Arc<SemanticTree>, id: NodeId, assertion: Assertion) {
        self.end_typing();
        self.end_scrolling();
        let target = target_of(&tree, id);
        self.finish_gesture(Gesture::Expect { target, assertion }, tree);
    }

    /// Whether anything has been recorded.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.done.is_empty() && self.typing.is_none() && self.scrolling.is_none()
    }

    /// The gestures so far, with the rules that look at what came after applied.
    #[must_use]
    pub fn gestures(&self) -> Vec<Gesture> {
        let mut this = self.clone();
        this.end_typing();
        this.end_scrolling();
        let latest = this.latest.clone();
        for recorded in &mut this.done {
            if recorded.after.is_none() {
                recorded.after.clone_from(&latest);
            }
        }
        refine(this.done)
    }
}

fn value_of(tree: &SemanticTree, path: &NodePath) -> Option<String> {
    match &tree.node_at(path)?.value {
        Some(Value::Text(text)) => Some(text.clone()),
        _ => None,
    }
}

fn visible(tree: &SemanticTree, path: &NodePath) -> bool {
    tree.node_at(path)
        .is_some_and(|n| n.visible_bounds.is_some() && !n.states.offscreen)
}

/// Fills, scrolls into view and possible double clicks, which need the gestures around them.
fn refine(done: Vec<Recorded>) -> Vec<Gesture> {
    let mut out: Vec<Gesture> = Vec::with_capacity(done.len());
    let mut iter = done.into_iter().peekable();
    while let Some(recorded) = iter.next() {
        match recorded.gesture {
            Gesture::Click {
                target,
                button: WireButton::Left,
                modifiers,
                note,
            } if modifiers.is_empty()
                && target.node.as_ref().is_some_and(|n| {
                    n.role
                        .capabilities()
                        .contains(icedwright_types::role::Capabilities::EDITABLE)
                }) =>
            {
                let typed = iter.next_if(|next| matches!(next.gesture, Gesture::Type { .. }));
                let Some(typed) = typed else {
                    out.push(Gesture::Click {
                        target,
                        button: WireButton::Left,
                        modifiers,
                        note,
                    });
                    continue;
                };
                let Gesture::Type { text } = typed.gesture else {
                    continue;
                };
                let path = target.node.as_ref().map(|n| n.path.clone());
                let after = typed.after.as_deref();
                let filled = path
                    .as_ref()
                    .zip(after)
                    .and_then(|(path, after)| value_of(after, path))
                    .is_some_and(|value| value == text);
                if filled {
                    out.push(Gesture::Fill { target, text });
                } else {
                    out.push(Gesture::Click {
                        target,
                        button: WireButton::Left,
                        modifiers,
                        note,
                    });
                    out.push(Gesture::Type { text });
                }
            }
            Gesture::Scroll { target, delta } => {
                let revealed = iter.peek().and_then(|next| {
                    let next_target = match &next.gesture {
                        Gesture::Click { target, .. }
                        | Gesture::Fill { target, .. }
                        | Gesture::Expect { target, .. } => target,
                        Gesture::Drag { from, .. } => from,
                        _ => return None,
                    };
                    let path = &next_target.node.as_ref()?.path;
                    let after = recorded.after.as_deref()?;
                    (!visible(&recorded.tree, path) && visible(after, path))
                        .then(|| next_target.clone())
                });
                match revealed {
                    Some(target) => out.push(Gesture::ScrollIntoView { target }),
                    None => out.push(Gesture::Scroll { target, delta }),
                }
            }
            Gesture::Click {
                target,
                button,
                modifiers,
                note,
            } => {
                let repeated = matches!(
                    out.last(),
                    Some(Gesture::Click { target: previous, button: b, .. })
                        if *b == button && previous.point == target.point
                );
                let note = if repeated {
                    Some(
                        "this may have been a double click; the harness refuses those on widgets that count clicks themselves",
                    )
                } else {
                    note
                };
                out.push(Gesture::Click {
                    target,
                    button,
                    modifiers,
                    note,
                });
            }
            other => out.push(other),
        }
    }
    out
}

#[cfg(test)]
pub(crate) mod tests {
    use icedwright_protocol::{WireLocation, WirePhysicalKey};
    use icedwright_semantics::TreeBuilder;
    use icedwright_types::input::NamedKey;
    use icedwright_types::role;

    use super::*;

    pub(crate) fn tree(value: &str, checked: bool) -> Arc<SemanticTree> {
        let builder = TreeBuilder::window("Todo")
            .size(400.0, 300.0)
            .child(role::TextBox, "New todo", |t| {
                t.value(value).bounds(10.0, 10.0, 200.0, 24.0)
            })
            .child(role::Button, "Add", |b| b.bounds(220.0, 10.0, 60.0, 24.0))
            .child(role::CheckBox, "Buy milk", |c| {
                c.checked(checked).bounds(10.0, 50.0, 120.0, 20.0)
            })
            .child(role::Button, "Delete", |b| {
                b.bounds(300.0, 50.0, 60.0, 20.0)
            })
            .child(role::Button, "Delete", |b| {
                b.bounds(300.0, 80.0, 60.0, 20.0)
            });
        Arc::new(builder.build())
    }

    fn at(event: WireEvent, tree: &Arc<SemanticTree>) -> Observed {
        Observed {
            generation: 0,
            event,
            tree: Arc::clone(tree),
        }
    }

    fn click(recorder: &mut Recorder, x: f32, y: f32, tree: &Arc<SemanticTree>) {
        for event in [
            WireEvent::CursorMoved {
                position: Point::new(x, y),
            },
            WireEvent::ButtonPressed {
                button: WireButton::Left,
            },
            WireEvent::ButtonReleased {
                button: WireButton::Left,
            },
        ] {
            recorder.push(&at(event, tree));
        }
    }

    pub(crate) fn key(text: Option<&str>, key: WireKey, modifiers: WireModifiers) -> WireEvent {
        WireEvent::KeyPressed {
            key: key.clone(),
            modified_key: key,
            physical_key: WirePhysicalKey::Unidentified,
            location: WireLocation::Standard,
            modifiers,
            text: text.map(str::to_owned),
            repeat: false,
        }
    }

    fn type_text(recorder: &mut Recorder, text: &str, tree: &Arc<SemanticTree>) {
        for c in text.chars() {
            let s = c.to_string();
            recorder.push(&at(
                key(
                    Some(&s),
                    WireKey::Character(s.clone()),
                    WireModifiers::default(),
                ),
                tree,
            ));
        }
    }

    fn name(target: &Target) -> String {
        target
            .node
            .as_ref()
            .and_then(|n| n.suggestion.as_ref())
            .map(|s| s.locator.to_string())
            .unwrap_or_default()
    }

    #[test]
    fn a_move_then_a_press_and_release_in_place_is_a_click_there() {
        let tree = tree("", false);
        let mut recorder = Recorder::new();
        click(&mut recorder, 230.0, 20.0, &tree);
        let gestures = recorder.gestures();
        let [Gesture::Click { target, button, .. }] = gestures.as_slice() else {
            panic!("{gestures:?}");
        };
        assert_eq!(*button, WireButton::Left);
        assert_eq!(target.point, Point::new(230.0, 20.0));
        assert_eq!(name(target), "role=button[name=\"Add\"]");
    }

    #[test]
    fn typed_text_is_joined_and_a_key_press_with_no_text_is_a_chord() {
        let tree = tree("", false);
        let mut recorder = Recorder::new();
        type_text(&mut recorder, "ab", &tree);
        recorder.push(&at(
            key(
                Some("\r"),
                WireKey::Named(NamedKey::Enter),
                WireModifiers::default(),
            ),
            &tree,
        ));
        assert_eq!(
            recorder.gestures(),
            vec![
                Gesture::Type {
                    text: "ab".to_owned()
                },
                Gesture::Press {
                    chord: Chord::from(Keystroke::Named(NamedKey::Enter))
                },
            ]
        );
    }

    #[test]
    fn modifiers_make_chords_even_for_keys_that_type() {
        let tree = tree("", false);
        let mut recorder = Recorder::new();
        let control = WireModifiers {
            control: true,
            ..WireModifiers::default()
        };
        recorder.push(&at(
            WireEvent::ModifiersChanged { modifiers: control },
            &tree,
        ));
        recorder.push(&at(
            key(Some("s"), WireKey::Character("s".to_owned()), control),
            &tree,
        ));
        let gestures = recorder.gestures();
        let [Gesture::Press { chord }] = gestures.as_slice() else {
            panic!("{gestures:?}");
        };
        assert_eq!(chord.to_string(), "Control+S");
    }

    #[test]
    fn a_click_into_an_input_and_typing_that_fills_it_is_a_fill() {
        let empty = tree("", false);
        let typed = tree("Buy milk", false);
        let mut recorder = Recorder::new();
        click(&mut recorder, 20.0, 20.0, &empty);
        type_text(&mut recorder, "Buy milk", &empty);
        recorder.push(&at(
            key(
                Some("\r"),
                WireKey::Named(NamedKey::Enter),
                WireModifiers::default(),
            ),
            &typed,
        ));
        let gestures = recorder.gestures();
        let [Gesture::Fill { target, text }, Gesture::Press { .. }] = gestures.as_slice() else {
            panic!("{gestures:?}");
        };
        assert_eq!(text, "Buy milk");
        assert_eq!(name(target), "role=textbox[name=\"New todo\"]");
    }

    #[test]
    fn typing_that_does_not_end_as_the_value_stays_typing() {
        let empty = tree("", false);
        let other = tree("Buy oat milk", false);
        let mut recorder = Recorder::new();
        click(&mut recorder, 20.0, 20.0, &empty);
        type_text(&mut recorder, "milk", &other);
        let gestures = recorder.gestures();
        assert!(
            matches!(gestures.as_slice(), [Gesture::Click { .. }, Gesture::Type { text }] if text == "milk"),
            "{gestures:?}"
        );
    }

    #[test]
    fn a_press_and_release_apart_is_a_drag_to_the_release_target() {
        let tree = tree("", false);
        let mut recorder = Recorder::new();
        for event in [
            WireEvent::CursorMoved {
                position: Point::new(20.0, 60.0),
            },
            WireEvent::ButtonPressed {
                button: WireButton::Left,
            },
            WireEvent::CursorMoved {
                position: Point::new(100.0, 40.0),
            },
            WireEvent::CursorMoved {
                position: Point::new(230.0, 20.0),
            },
            WireEvent::ButtonReleased {
                button: WireButton::Left,
            },
        ] {
            recorder.push(&at(event, &tree));
        }
        let gestures = recorder.gestures();
        let [Gesture::Drag { from, to }] = gestures.as_slice() else {
            panic!("{gestures:?}");
        };
        assert_eq!(name(from), "role=checkbox[name=\"Buy milk\"]");
        assert_eq!(name(to), "role=button[name=\"Add\"]");
    }

    #[test]
    fn wheel_movement_over_one_place_is_folded() {
        let tree = tree("", false);
        let mut recorder = Recorder::new();
        recorder.push(&at(
            WireEvent::CursorMoved {
                position: Point::new(390.0, 290.0),
            },
            &tree,
        ));
        for _ in 0..3 {
            recorder.push(&at(
                WireEvent::WheelScrolled {
                    delta: WireScrollDelta::Lines { x: 0.0, y: -1.0 },
                },
                &tree,
            ));
        }
        assert!(matches!(
            recorder.gestures().as_slice(),
            [Gesture::Scroll { delta, .. }] if *delta == (0.0, -180.0)
        ));
    }

    #[test]
    fn two_clicks_in_one_place_are_noted_as_a_possible_double_click() {
        let tree = tree("", false);
        let mut recorder = Recorder::new();
        click(&mut recorder, 230.0, 20.0, &tree);
        click(&mut recorder, 230.0, 20.0, &tree);
        let gestures = recorder.gestures();
        assert!(matches!(
            gestures.as_slice(),
            [
                Gesture::Click { note: None, .. },
                Gesture::Click { note: Some(_), .. }
            ]
        ));
    }

    #[test]
    fn a_duplicated_name_falls_back_to_a_structural_locator() {
        let tree = tree("", false);
        let mut recorder = Recorder::new();
        click(&mut recorder, 320.0, 90.0, &tree);
        let gestures = recorder.gestures();
        let [Gesture::Click { target, .. }] = gestures.as_slice() else {
            panic!("{gestures:?}");
        };
        assert_eq!(
            target
                .node
                .as_ref()
                .and_then(|n| n.suggestion.as_ref())
                .map(|s| s.rule),
            Some(icedwright_locator::SuggestRule::Structural)
        );
    }

    #[test]
    fn a_click_where_the_tree_has_nothing_keeps_its_point() {
        let tree = Arc::new(SemanticTree::default());
        let mut recorder = Recorder::new();
        click(&mut recorder, 5.0, 5.0, &tree);
        assert!(matches!(
            recorder.gestures().as_slice(),
            [Gesture::Click {
                target: Target { node: None, .. },
                ..
            }]
        ));
    }

    #[test]
    fn checked_state_is_read_from_the_tree_it_was_delivered_on() {
        let tree = tree("", true);
        let target = target_at(&tree, Point::new(20.0, 60.0));
        assert_eq!(target.node.and_then(|n| n.checked), Some(true));
    }
}
