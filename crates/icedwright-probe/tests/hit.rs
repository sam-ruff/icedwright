//! `HitProbe` reads the cursor each layer is handed and marks overlays for the recorder.

#![cfg(feature = "semantics")]

mod common;

use std::any::Any;

use iced_core::layout::{self, Layout};
use iced_core::widget::{Id, Operation, Tree, tree};
use iced_core::{
    Clipboard, Element, Event, Length, Point, Rectangle, Shell, Size, Vector, Widget, mouse,
    overlay, renderer,
};
use icedwright_probe::{HitProbe, LayerCursor, RawRecorder};
use icedwright_protocol::RawCall;
use icedwright_types::CursorSeen;

use common::{El, Leaf};

/// A widget with an overlay that reports one text.
struct Popup;

struct Menu;

impl overlay::Overlay<(), (), ()> for Menu {
    fn layout(&mut self, _renderer: &(), _bounds: Size) -> layout::Node {
        layout::Node::new(Size::new(30.0, 30.0))
    }

    fn draw(
        &self,
        _renderer: &mut (),
        _theme: &(),
        _style: &renderer::Style,
        _layout: Layout<'_>,
        _cursor: mouse::Cursor,
    ) {
    }

    fn operate(&mut self, layout: Layout<'_>, _renderer: &(), operation: &mut dyn Operation) {
        operation.text(None, layout.bounds(), "Open");
    }
}

impl Widget<(), (), ()> for Popup {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fixed(40.0), Length::Fixed(20.0))
    }

    fn layout(
        &mut self,
        _tree: &mut Tree,
        _renderer: &(),
        _limits: &layout::Limits,
    ) -> layout::Node {
        layout::Node::new(Size::new(40.0, 20.0))
    }

    fn draw(
        &self,
        _tree: &Tree,
        _renderer: &mut (),
        _theme: &(),
        _style: &renderer::Style,
        _layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
    }

    fn tag(&self) -> tree::Tag {
        tree::Tag::stateless()
    }

    fn overlay<'a>(
        &'a mut self,
        _tree: &'a mut Tree,
        _layout: Layout<'a>,
        _renderer: &(),
        _viewport: &Rectangle,
        _translation: Vector,
    ) -> Option<overlay::Element<'a, (), (), ()>> {
        Some(overlay::Element::new(Box::new(Menu)))
    }
}

/// Records the layer readings and the order of markers.
#[derive(Default)]
struct Readings(Vec<LayerCursor>);

impl Operation for Readings {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
        operate(self);
    }

    fn custom(&mut self, _id: Option<&Id>, _bounds: Rectangle, state: &mut dyn Any) {
        if let Some(reading) = state.downcast_ref::<LayerCursor>() {
            self.0.push(*reading);
        }
    }
}

fn node() -> layout::Node {
    layout::Node::new(Size::new(40.0, 20.0))
}

fn mouse_event() -> Event {
    Event::Mouse(mouse::Event::CursorMoved {
        position: Point::new(1.0, 1.0),
    })
}

/// Runs `operation` over the root and then its overlay, as `UserInterface::operate` does.
fn operate_all(probe: &mut El<'_>, tree: &mut Tree, operation: &mut dyn Operation) {
    let node = node();
    probe
        .as_widget_mut()
        .operate(tree, Layout::new(&node), &(), operation);
    let viewport = Rectangle::with_size(Size::INFINITE);
    if let Some(mut menu) =
        probe
            .as_widget_mut()
            .overlay(tree, Layout::new(&node), &(), &viewport, Vector::ZERO)
    {
        let menu_node = menu.as_overlay_mut().layout(&(), Size::INFINITE);
        menu.as_overlay_mut()
            .operate(Layout::new(&menu_node), &(), operation);
    }
}

#[test]
fn layers_report_nothing_before_a_mouse_event() {
    let mut probe: El<'_> = HitProbe::new(Element::new(Popup)).into();
    let mut tree = Tree::new(probe.as_widget());
    let mut readings = Readings::default();
    operate_all(&mut probe, &mut tree, &mut readings);
    assert_eq!(
        readings.0,
        [
            LayerCursor {
                depth: 0,
                seen: None
            },
            LayerCursor {
                depth: 1,
                seen: None
            },
        ]
    );
}

#[test]
fn each_layer_keeps_the_cursor_it_was_handed() {
    let mut probe: El<'_> = HitProbe::new(Element::new(Popup)).into();
    let mut tree = Tree::new(probe.as_widget());
    let node = node();
    let viewport = Rectangle::with_size(Size::INFINITE);
    let mut messages = Vec::new();
    let mut shell = Shell::new(&mut messages);
    let mut clipboard = iced_core::clipboard::Null;

    // The overlay claims the pointer, so the base layer is updated with an unavailable cursor.
    if let Some(mut menu) =
        probe
            .as_widget_mut()
            .overlay(&mut tree, Layout::new(&node), &(), &viewport, Vector::ZERO)
    {
        let menu_node = menu.as_overlay_mut().layout(&(), Size::INFINITE);
        menu.as_overlay_mut().update(
            &mouse_event(),
            Layout::new(&menu_node),
            mouse::Cursor::Available(Point::new(1.0, 1.0)),
            &(),
            &mut clipboard,
            &mut shell,
        );
    }
    probe.as_widget_mut().update(
        &mut tree,
        &mouse_event(),
        Layout::new(&node),
        mouse::Cursor::Unavailable,
        &(),
        &mut clipboard as &mut dyn Clipboard,
        &mut shell,
        &viewport,
    );

    let mut readings = Readings::default();
    operate_all(&mut probe, &mut tree, &mut readings);
    assert_eq!(
        readings.0,
        [
            LayerCursor {
                depth: 0,
                seen: Some(CursorSeen::Unavailable)
            },
            LayerCursor {
                depth: 1,
                seen: Some(CursorSeen::Available)
            },
        ]
    );
}

#[test]
fn the_recorder_sees_each_overlay_as_a_layer() {
    let mut probe: El<'_> = HitProbe::new(Element::new(Popup)).into();
    let mut tree = Tree::new(probe.as_widget());
    let mut recorder = RawRecorder::new();
    operate_all(&mut probe, &mut tree, &mut recorder);
    let tree = recorder.into_tree();
    let root = &tree.windows[0].root;
    assert_eq!(root.children.len(), 1);
    assert_eq!(root.children[0].call, RawCall::Overlay { depth: 1 });
    assert_eq!(
        root.children[0].children[0].call,
        RawCall::Text {
            content: "Open".to_owned()
        }
    );
}

#[test]
fn the_probe_forwards_its_content() {
    let mut probe: El<'_> = HitProbe::new(Leaf::new("Save")).into();
    let tree = Tree::new(probe.as_widget());
    assert_eq!(tree.tag, tree::Tag::of::<u32>());
    let mut recorder = RawRecorder::new();
    common::operate(&mut probe, &mut recorder);
    let raw = recorder.into_tree();
    assert_eq!(raw.windows[0].root.children[0].call, RawCall::Container);
    assert_eq!(
        common::interaction(&probe, &tree, mouse::Cursor::Unavailable),
        mouse::Interaction::Pointer
    );
}
