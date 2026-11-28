//! `RawRecorder` driven by scripted operation calls.

#![cfg(feature = "semantics")]

use iced_core::widget::operation::scrollable::{AbsoluteOffset, RelativeOffset};
use iced_core::widget::operation::{self, Focusable, Scrollable, TextInput};
use iced_core::widget::{Id, Operation};
use iced_core::{Point, Rectangle, Size, Vector, window};
use icedwright_probe::{Annotation, OverlayMarker, RawRecorder, WindowMarker, report, role};
use icedwright_protocol::{RawCall, RawNode, RawTree, RawWindowInfo, WidgetId, WindowId};
use icedwright_types::{Rect, ScaleFactor};

struct Focus(bool);

impl Focusable for Focus {
    fn is_focused(&self) -> bool {
        self.0
    }
    fn focus(&mut self) {}
    fn unfocus(&mut self) {}
}

struct Input(&'static str);

impl TextInput for Input {
    fn text(&self) -> &str {
        self.0
    }
    fn move_cursor_to_front(&mut self) {}
    fn move_cursor_to_end(&mut self) {}
    fn move_cursor_to(&mut self, _position: usize) {}
    fn select_all(&mut self) {}
    fn select_range(&mut self, _start: usize, _end: usize) {}
}

struct Scroll;

impl Scrollable for Scroll {
    fn snap_to(&mut self, _offset: RelativeOffset<Option<f32>>) {}
    fn scroll_to(&mut self, _offset: AbsoluteOffset<Option<f32>>) {}
    fn scroll_by(&mut self, _offset: AbsoluteOffset, _bounds: Rectangle, _content: Rectangle) {}
}

fn rect(x: f32, y: f32, w: f32, h: f32) -> Rectangle {
    Rectangle::new(Point::new(x, y), Size::new(w, h))
}

fn calls(nodes: &[RawNode]) -> Vec<&RawCall> {
    nodes.iter().map(|n| &n.call).collect()
}

fn record(script: impl FnOnce(&mut dyn Operation)) -> RawTree {
    let mut recorder = RawRecorder::new();
    script(&mut recorder);
    recorder.into_tree()
}

fn text(content: &str) -> RawCall {
    RawCall::Text {
        content: content.to_owned(),
    }
}

#[test]
fn traverse_parents_inside_reports_on_the_latest_node() {
    let tree = record(|op| {
        op.container(Some(&Id::new("list")), rect(0.0, 0.0, 100.0, 50.0));
        op.traverse(&mut |op| {
            op.text(None, rect(0.0, 0.0, 100.0, 20.0), "Buy milk");
            op.text(None, rect(0.0, 20.0, 100.0, 20.0), "Walk dog");
        });
        op.text(None, rect(0.0, 60.0, 10.0, 10.0), "after");
    });
    let root = &tree.windows[0].root;
    assert_eq!(root.call, RawCall::Group);
    assert_eq!(calls(&root.children), [&RawCall::Container, &text("after")]);
    let list = &root.children[0];
    assert_eq!(list.widget_id, Some(WidgetId::Custom("list".to_owned())));
    assert_eq!(list.bounds, Rect::from(rect(0.0, 0.0, 100.0, 50.0)));
    assert_eq!(
        calls(&list.children),
        [&text("Buy milk"), &text("Walk dog")]
    );
    assert_eq!(root.bounds, Rect::from(rect(0.0, 0.0, 100.0, 70.0)));
}

#[test]
fn a_traverse_with_nothing_reported_first_makes_a_group() {
    // table.rs operates its cells with no container of its own.
    let tree = record(|op| {
        op.traverse(&mut |op| op.text(None, rect(0.0, 0.0, 1.0, 1.0), "a"));
        op.container(None, rect(0.0, 0.0, 1.0, 1.0));
        op.traverse(&mut |op| op.text(None, rect(0.0, 0.0, 1.0, 1.0), "b"));
        op.traverse(&mut |op| op.text(None, rect(0.0, 0.0, 1.0, 1.0), "c"));
    });
    let root = &tree.windows[0].root;
    assert_eq!(
        calls(&root.children),
        [&RawCall::Group, &RawCall::Container, &RawCall::Group]
    );
    assert_eq!(calls(&root.children[0].children), [&text("a")]);
    assert_eq!(calls(&root.children[1].children), [&text("b")]);
    assert_eq!(calls(&root.children[2].children), [&text("c")]);
}

#[test]
fn inputs_scrollables_and_focusables_are_recorded_with_ordinals() {
    let tree = record(|op| {
        op.scrollable(
            Some(&Id::new("feed")),
            rect(0.0, 0.0, 100.0, 100.0),
            rect(0.0, -300.0, 100.0, 900.0),
            Vector::new(0.0, 300.0),
            &mut Scroll,
        );
        op.traverse(&mut |op| {
            op.text_input(None, rect(0.0, 0.0, 100.0, 20.0), &mut Input("draft"));
            op.focusable(None, rect(0.0, 0.0, 100.0, 20.0), &mut Focus(true));
            op.focusable(None, rect(0.0, 30.0, 100.0, 20.0), &mut Focus(false));
        });
        op.scrollable(
            None,
            rect(0.0, 0.0, 1.0, 1.0),
            rect(0.0, 0.0, 1.0, 1.0),
            Vector::new(0.0, 0.0),
            &mut Scroll,
        );
    });
    let root = &tree.windows[0].root;
    assert_eq!(
        root.children[0].call,
        RawCall::Scrollable {
            content_bounds: Rect::from(rect(0.0, -300.0, 100.0, 900.0)),
            translation: icedwright_types::Vector::new(0.0, 300.0),
            ordinal: 0,
        }
    );
    assert!(matches!(
        root.children[1].call,
        RawCall::Scrollable { ordinal: 1, .. }
    ));
    assert_eq!(
        calls(&root.children[0].children),
        [
            &RawCall::TextInput {
                text: "draft".to_owned()
            },
            &RawCall::Focusable {
                focused: true,
                ordinal: 0
            },
            &RawCall::Focusable {
                focused: false,
                ordinal: 1
            },
        ]
    );
}

#[test]
fn unique_widget_ids_are_parsed() {
    let id = Id::unique();
    let printed = format!("{id:?}");
    let tree = record(|op| op.container(Some(&id), rect(0.0, 0.0, 1.0, 1.0)));
    assert_eq!(
        tree.windows[0].root.children[0].widget_id,
        WidgetId::from_debug(&printed)
    );
    assert!(matches!(
        tree.windows[0].root.children[0].widget_id,
        Some(WidgetId::Unique(_))
    ));
}

#[test]
fn annotations_arrive_through_ask_then_reply() {
    let tree = record(|op| {
        report(op, rect(0.0, 0.0, 40.0, 20.0), || {
            Annotation::new().role(role::Button).name("Save")
        });
        op.traverse(&mut |op| op.container(None, rect(0.0, 0.0, 40.0, 20.0)));
    });
    let root = &tree.windows[0].root;
    assert_eq!(root.children.len(), 1);
    let RawCall::Annotation(annotation) = &root.children[0].call else {
        panic!("{root:?}");
    };
    assert_eq!(annotation.name.as_deref(), Some("Save"));
    assert_eq!(calls(&root.children[0].children), [&RawCall::Container]);
}

#[derive(Debug, Clone, Copy, icedwright_probe::TestId)]
enum Ids {
    Save,
}

#[test]
fn typed_test_ids_carry_their_rust_path_and_strings_do_not() {
    let tree = record(|op| {
        report(op, rect(0.0, 0.0, 40.0, 20.0), || {
            Annotation::new().role(role::Button).test_id(Ids::Save)
        });
        report(op, rect(0.0, 30.0, 40.0, 20.0), || {
            Annotation::new().role(role::Button).test_id("cancel")
        });
    });
    let annotations: Vec<_> = tree.windows[0]
        .root
        .children
        .iter()
        .filter_map(|node| match &node.call {
            RawCall::Annotation(annotation) => Some(annotation),
            _ => None,
        })
        .collect();
    assert_eq!(annotations.len(), 2, "{tree:?}");
    assert_eq!(annotations[0].test_id.as_deref(), Some("save"));
    assert_eq!(
        annotations[0].rust_path.as_deref(),
        Some("recorder::Ids::Save")
    );
    assert_eq!(annotations[1].test_id.as_deref(), Some("cancel"));
    assert_eq!(annotations[1].rust_path, None);
}

#[test]
fn overlay_markers_start_a_layer_after_the_base_content() {
    let tree = record(|op| {
        op.container(None, rect(0.0, 0.0, 100.0, 100.0));
        op.traverse(&mut |op| op.text(None, rect(0.0, 0.0, 10.0, 10.0), "base"));
        op.custom(
            None,
            rect(0.0, 0.0, 100.0, 100.0),
            &mut OverlayMarker { depth: 1 },
        );
        op.traverse(&mut |op| op.text(None, rect(5.0, 5.0, 10.0, 10.0), "menu"));
    });
    let root = &tree.windows[0].root;
    assert_eq!(
        calls(&root.children),
        [&RawCall::Container, &RawCall::Overlay { depth: 1 }]
    );
    assert_eq!(calls(&root.children[1].children), [&text("menu")]);
}

#[test]
fn window_markers_split_windows_numbered_by_first_appearance() {
    let main = window::Id::unique();
    let about = window::Id::unique();
    let mut recorder = RawRecorder::new();
    recorder.custom(None, rect(0.0, 0.0, 1.0, 1.0), &mut WindowMarker(about));
    recorder.text(None, rect(0.0, 0.0, 1.0, 1.0), "About");
    recorder.custom(None, rect(0.0, 0.0, 1.0, 1.0), &mut WindowMarker(main));
    recorder.text(None, rect(0.0, 0.0, 1.0, 1.0), "Main");
    assert_eq!(recorder.window_ids().get(&about), Some(&WindowId(0)));
    assert_eq!(recorder.window_ids().get(&main), Some(&WindowId(1)));
    let tree = recorder.into_tree();
    assert_eq!(tree.windows.len(), 2);
    assert_eq!(tree.windows[0].id, Some(WindowId(0)));
    assert_eq!(calls(&tree.windows[0].root.children), [&text("About")]);
    assert_eq!(tree.windows[1].id, Some(WindowId(1)));
    assert_eq!(calls(&tree.windows[1].root.children), [&text("Main")]);
}

#[test]
fn a_known_window_carries_its_info() {
    let info = RawWindowInfo {
        id: WindowId(4),
        title: "Todo".to_owned(),
        size: icedwright_types::Size::new(800.0, 600.0),
        scale_factor: ScaleFactor::ONE,
    };
    let mut recorder = RawRecorder::for_window(info.clone());
    recorder.text(None, rect(0.0, 0.0, 1.0, 1.0), "x");
    let tree = recorder.into_tree();
    assert_eq!(tree.windows.len(), 1);
    assert_eq!(tree.windows[0].id, Some(WindowId(4)));
    assert_eq!(tree.windows[0].info, Some(info));
}

#[test]
fn an_empty_recording_still_has_one_window() {
    let tree = RawRecorder::default().into_tree();
    assert_eq!(tree.windows.len(), 1);
    assert!(tree.windows[0].root.children.is_empty());
}

#[test]
fn a_forwarding_wrapper_records_the_same_tree() {
    let script = |op: &mut dyn Operation| {
        report(op, rect(0.0, 0.0, 40.0, 20.0), || {
            Annotation::new().name("Save")
        });
        op.traverse(&mut |op| {
            op.container(None, rect(0.0, 0.0, 40.0, 20.0));
            op.traverse(&mut |op| op.text(None, rect(0.0, 0.0, 40.0, 20.0), "Save"));
        });
    };
    let direct = record(script);
    let mut recorder = RawRecorder::new();
    {
        let mut wrapped = operation::black_box::<(), ()>(&mut recorder);
        script(&mut wrapped);
    }
    assert_eq!(recorder.into_tree(), direct);
}
