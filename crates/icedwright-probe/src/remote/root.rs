//! `Root`, the widget the endpoint puts around every window's view to deliver synthetic
//! events, report the window to the recorder, and keep real input out while a client drives.

use std::any::Any;
use std::sync::atomic::Ordering;

use iced_core::layout::{self, Layout};
use iced_core::overlay::{self, Nested};
use iced_core::widget::{Id, Operation, Tree, tree};
use iced_core::{
    Clipboard, Element, Event, Length, Point, Rectangle, Shell, Size, Vector, event, mouse,
    renderer, window,
};
use icedwright_protocol::{CursorReading, WireStatus};

use super::dispatch::FeedView;
use super::program::ProbeMessage;
use crate::{HitProbe, LayerCursor, WindowMarker};

#[derive(Debug, Default)]
struct RootState {
    delivered: u64,
    cursor: Option<Point>,
}

fn synthetic(position: Option<Point>) -> mouse::Cursor {
    position.map_or(mouse::Cursor::Unavailable, mouse::Cursor::Available)
}

/// Wraps one window's content. On every redraw it delivers the window's queued synthetic
/// events, routing each to the overlay first as `UserInterface` does, and publishes what it
/// delivered. While a client drives the window, the content sees the synthetic cursor, and
/// real keyboard input (and, when exclusive, real pointer input) is dropped.
#[must_use = "a Root does nothing until it is converted into an Element"]
pub struct Root<'a, Message, Theme, Renderer> {
    window: window::Id,
    feed: FeedView<'a>,
    content: Element<'a, Message, Theme, Renderer>,
    on_probe: fn(ProbeMessage) -> Message,
}

impl<Message, Theme, Renderer> std::fmt::Debug for Root<'_, Message, Theme, Renderer> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Root")
            .field("window", &self.window)
            .field("queued", &self.feed.events.len())
            .finish_non_exhaustive()
    }
}

impl<'a, Message, Theme, Renderer> Root<'a, Message, Theme, Renderer>
where
    Message: 'a,
    Theme: 'a,
    Renderer: iced_core::Renderer + 'a,
{
    /// Wraps `content` for `window`, reading its queue from `feed`.
    pub fn new(
        window: window::Id,
        feed: FeedView<'a>,
        content: impl Into<Element<'a, Message, Theme, Renderer>>,
        on_probe: fn(ProbeMessage) -> Message,
    ) -> Self {
        Self {
            window,
            feed,
            content: HitProbe::new(content).into(),
            on_probe,
        }
    }
}

impl<'a, Message, Theme, Renderer> From<Root<'a, Message, Theme, Renderer>>
    for Element<'a, Message, Theme, Renderer>
where
    Message: 'a,
    Theme: 'a,
    Renderer: iced_core::Renderer + 'a,
{
    fn from(root: Root<'a, Message, Theme, Renderer>) -> Self {
        Element::new(root)
    }
}

fn status(status: event::Status) -> WireStatus {
    match status {
        event::Status::Captured => WireStatus::Captured,
        event::Status::Ignored => WireStatus::Ignored,
    }
}

fn is_pointer(event: &Event) -> bool {
    matches!(event, Event::Mouse(_) | Event::Touch(_))
}

fn is_keyboard(event: &Event) -> bool {
    matches!(event, Event::Keyboard(_) | Event::InputMethod(_))
}

/// Collects the [`LayerCursor`] readings the [`HitProbe`] reports.
#[derive(Default)]
struct CursorReader(Vec<CursorReading>);

impl Operation for CursorReader {
    fn traverse(&mut self, _operate: &mut dyn FnMut(&mut dyn Operation)) {}

    fn container(&mut self, _id: Option<&Id>, _bounds: Rectangle) {}

    fn custom(&mut self, _id: Option<&Id>, _bounds: Rectangle, state: &mut dyn Any) {
        let Some(reading) = state.downcast_ref::<LayerCursor>() else {
            return;
        };
        if let Some(seen) = reading.seen {
            self.0.push(CursorReading {
                layer: reading.depth,
                seen,
            });
        }
    }
}

struct Delivery<'r, 'c, 's, Message, Renderer> {
    layout: Layout<'r>,
    renderer: &'r Renderer,
    clipboard: &'c mut dyn Clipboard,
    shell: &'c mut Shell<'s, Message>,
    viewport: &'r Rectangle,
}

impl<Message, Theme, Renderer> Root<'_, Message, Theme, Renderer>
where
    Renderer: iced_core::Renderer,
{
    /// Offers `event` to the content's overlay and returns the cursor the base layer gets.
    fn route_overlay(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        cursor: mouse::Cursor,
        at: &mut Delivery<'_, '_, '_, Message, Renderer>,
    ) -> mouse::Cursor {
        let Some(overlay) = self.content.as_widget_mut().overlay(
            tree,
            at.layout,
            at.renderer,
            at.viewport,
            Vector::ZERO,
        ) else {
            return cursor;
        };
        let mut nested = Nested::new(overlay);
        let node = nested.layout(at.renderer, at.viewport.size());
        nested.update(
            event,
            Layout::new(&node),
            cursor,
            at.renderer,
            at.clipboard,
            at.shell,
        );
        let interaction = cursor
            .position()
            .map(|position| {
                nested.mouse_interaction(
                    Layout::new(&node),
                    mouse::Cursor::Available(position),
                    at.renderer,
                )
            })
            .unwrap_or_default();
        if interaction == mouse::Interaction::None {
            cursor
        } else {
            mouse::Cursor::Unavailable
        }
    }

    fn read_cursors(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        viewport: &Rectangle,
    ) -> Vec<CursorReading> {
        let mut reader = CursorReader::default();
        self.content
            .as_widget_mut()
            .operate(tree, layout, renderer, &mut reader);
        if let Some(overlay) =
            self.content
                .as_widget_mut()
                .overlay(tree, layout, renderer, viewport, Vector::ZERO)
        {
            let mut nested = Nested::new(overlay);
            let node = nested.layout(renderer, viewport.size());
            nested.operate(Layout::new(&node), renderer, &mut reader);
        }
        reader.0
    }

    fn deliver(
        &mut self,
        state: &mut RootState,
        tree: &mut Tree,
        at: Delivery<'_, '_, '_, Message, Renderer>,
    ) {
        let feed = self.feed;
        let mut statuses = Vec::new();
        let mut through = state.delivered;
        for (seq, event) in feed.events.iter().filter(|(seq, _)| *seq > state.delivered) {
            match event {
                Event::Mouse(mouse::Event::CursorMoved { position }) => {
                    state.cursor = Some(*position);
                }
                Event::Mouse(mouse::Event::CursorLeft) => state.cursor = None,
                _ => {}
            }
            let cursor = synthetic(state.cursor);
            let mut messages = Vec::new();
            let mut shell = Shell::new(&mut messages);
            let base_cursor = {
                let mut inner = Delivery {
                    layout: at.layout,
                    renderer: at.renderer,
                    clipboard: &mut *at.clipboard,
                    shell: &mut shell,
                    viewport: at.viewport,
                };
                self.route_overlay(tree, event, cursor, &mut inner)
            };
            if !shell.is_event_captured() {
                self.content.as_widget_mut().update(
                    tree,
                    event,
                    at.layout,
                    base_cursor,
                    at.renderer,
                    at.clipboard,
                    &mut shell,
                    at.viewport,
                );
            }
            statuses.push((*seq, status(shell.event_status())));
            let invalid = shell.is_layout_invalid();
            at.shell.merge(shell, |message| message);
            through = *seq;
            if invalid {
                // Later events meet a fresh layout on the next redraw.
                at.shell.request_redraw();
                break;
            }
        }
        if through == state.delivered {
            return;
        }
        state.delivered = through;
        let cursors = self.read_cursors(tree, at.layout, at.renderer, at.viewport);
        at.shell.publish((self.on_probe)(ProbeMessage::Delivered {
            window: self.window,
            through,
            statuses,
            cursors,
        }));
    }
}

impl<Message, Theme, Renderer> iced_core::Widget<Message, Theme, Renderer>
    for Root<'_, Message, Theme, Renderer>
where
    Renderer: iced_core::Renderer,
{
    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn size_hint(&self) -> Size<Length> {
        self.content.as_widget().size_hint()
    }

    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<RootState>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(RootState::default())
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let Some(child) = tree.children.first_mut() else {
            return layout::Node::new(limits.max());
        };
        self.content.as_widget_mut().layout(child, renderer, limits)
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let Some(child) = tree.children.first() else {
            return;
        };
        let cursor = if self.feed.driven {
            synthetic(tree.state.downcast_ref::<RootState>().cursor)
        } else {
            cursor
        };
        self.content
            .as_widget()
            .draw(child, renderer, theme, style, layout, cursor, viewport);
        if let Some(bounds) = self.feed.highlight {
            outline(renderer, bounds, *viewport);
        }
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        operation.custom(None, layout.bounds(), &mut WindowMarker(self.window));
        let Some(child) = tree.children.first_mut() else {
            return;
        };
        self.content
            .as_widget_mut()
            .operate(child, layout, renderer, operation);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        let Tree {
            state, children, ..
        } = tree;
        let state = state.downcast_mut::<RootState>();
        let Some(child) = children.first_mut() else {
            return;
        };
        if let Event::Window(window::Event::RedrawRequested(_)) = event {
            self.feed.frames.fetch_add(1, Ordering::Relaxed);
            let at = Delivery {
                layout,
                renderer,
                clipboard: &mut *clipboard,
                shell: &mut *shell,
                viewport,
            };
            self.deliver(state, child, at);
        }
        let filter = Filter {
            pointer: self.feed.exclusive,
            keyboard: self.feed.driven && !self.feed.os_keyboard,
            cursor: None,
        };
        if filter.drops(event) {
            return;
        }
        if self.feed.inspect && picks(self.window, event, cursor, shell, self.on_probe) {
            return;
        }
        let cursor = if self.feed.driven {
            synthetic(state.cursor)
        } else {
            cursor
        };
        self.content.as_widget_mut().update(
            child, event, layout, cursor, renderer, clipboard, shell, viewport,
        );
        if self.feed.record && is_input(event) {
            shell.publish((self.on_probe)(ProbeMessage::Observed {
                window: self.window,
                event: event.clone(),
                status: status(shell.event_status()),
            }));
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        let Some(child) = tree.children.first() else {
            return mouse::Interaction::None;
        };
        let cursor = if self.feed.driven {
            synthetic(tree.state.downcast_ref::<RootState>().cursor)
        } else {
            cursor
        };
        self.content
            .as_widget()
            .mouse_interaction(child, layout, cursor, viewport, renderer)
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        let Tree {
            state, children, ..
        } = tree;
        let filter = Filter {
            pointer: self.feed.exclusive,
            keyboard: self.feed.driven && !self.feed.os_keyboard,
            cursor: self
                .feed
                .driven
                .then(|| synthetic(state.downcast_ref::<RootState>().cursor)),
        };
        let observe = Observe {
            window: self.window,
            on_probe: self.on_probe,
            inspect: self.feed.inspect,
            record: self.feed.record,
        };
        let child = children.first_mut()?;
        let content =
            self.content
                .as_widget_mut()
                .overlay(child, layout, renderer, viewport, translation)?;
        Some(FilterOverlay::wrap(content, filter, observe))
    }
}

#[derive(Debug, Clone, Copy)]
struct Filter {
    pointer: bool,
    keyboard: bool,
    cursor: Option<mouse::Cursor>,
}

impl Filter {
    fn drops(&self, event: &Event) -> bool {
        (self.pointer && is_pointer(event)) || (self.keyboard && is_keyboard(event))
    }
}

/// What an overlay layer reports to the probe in pick mode and while recording.
struct Observe<Message> {
    window: window::Id,
    on_probe: fn(ProbeMessage) -> Message,
    inspect: bool,
    record: bool,
}

impl<Message> Clone for Observe<Message> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<Message> Copy for Observe<Message> {}

/// The pick-mode outline, in a layer above the window's content.
fn outline<Renderer: iced_core::Renderer>(
    renderer: &mut Renderer,
    bounds: icedwright_types::Rect,
    viewport: Rectangle,
) {
    let bounds = Rectangle::new(
        Point::new(bounds.x, bounds.y),
        Size::new(bounds.width, bounds.height),
    );
    renderer.with_layer(viewport, |renderer| {
        renderer.fill_quad(
            renderer::Quad {
                bounds,
                border: iced_core::Border {
                    color: iced_core::Color::from_rgb(0.95, 0.35, 0.1),
                    width: 2.0,
                    radius: 2.0.into(),
                },
                ..renderer::Quad::default()
            },
            iced_core::Color::TRANSPARENT,
        );
    });
}

fn is_input(event: &Event) -> bool {
    is_pointer(event) || is_keyboard(event)
}

/// In pick mode: reports where the real pointer is, and swallows the left click that picks
/// the node under it. True when the event was swallowed.
fn picks<Message>(
    window: window::Id,
    event: &Event,
    cursor: mouse::Cursor,
    shell: &mut Shell<'_, Message>,
    on_probe: fn(ProbeMessage) -> Message,
) -> bool {
    match event {
        Event::Mouse(mouse::Event::CursorMoved { position }) => {
            shell.publish(on_probe(ProbeMessage::Pointed {
                window,
                position: *position,
                pick: false,
            }));
            false
        }
        Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
            if let Some(position) = cursor.position() {
                shell.publish(on_probe(ProbeMessage::Pointed {
                    window,
                    position,
                    pick: true,
                }));
            }
            shell.capture_event();
            true
        }
        Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
            shell.capture_event();
            true
        }
        _ => false,
    }
}

/// An overlay layer that sees the same filtering and synthetic cursor as the root.
struct FilterOverlay<'a, Message, Theme, Renderer> {
    content: overlay::Element<'a, Message, Theme, Renderer>,
    filter: Filter,
    observe: Observe<Message>,
}

impl<'a, Message, Theme, Renderer> FilterOverlay<'a, Message, Theme, Renderer>
where
    Renderer: iced_core::Renderer,
{
    fn wrap(
        content: overlay::Element<'a, Message, Theme, Renderer>,
        filter: Filter,
        observe: Observe<Message>,
    ) -> overlay::Element<'a, Message, Theme, Renderer>
    where
        Message: 'a,
        Theme: 'a,
        Renderer: 'a,
    {
        overlay::Element::new(Box::new(FilterOverlay {
            content,
            filter,
            observe,
        }))
    }
}

impl<Message, Theme, Renderer> overlay::Overlay<Message, Theme, Renderer>
    for FilterOverlay<'_, Message, Theme, Renderer>
where
    Renderer: iced_core::Renderer,
{
    fn layout(&mut self, renderer: &Renderer, bounds: Size) -> layout::Node {
        self.content.as_overlay_mut().layout(renderer, bounds)
    }

    fn draw(
        &self,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
    ) {
        let cursor = self.filter.cursor.unwrap_or(cursor);
        self.content
            .as_overlay()
            .draw(renderer, theme, style, layout, cursor);
    }

    fn operate(&mut self, layout: Layout<'_>, renderer: &Renderer, operation: &mut dyn Operation) {
        self.content
            .as_overlay_mut()
            .operate(layout, renderer, operation);
    }

    fn update(
        &mut self,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
    ) {
        if self.filter.drops(event) {
            return;
        }
        let observe = self.observe;
        let over = cursor
            .position()
            .is_some_and(|position| layout.bounds().contains(position));
        if observe.inspect && over && picks(observe.window, event, cursor, shell, observe.on_probe)
        {
            return;
        }
        let cursor = self.filter.cursor.unwrap_or(cursor);
        self.content
            .as_overlay_mut()
            .update(event, layout, cursor, renderer, clipboard, shell);
        // The root reports events the overlay leaves, since only those reach it.
        if observe.record && is_input(event) && shell.is_event_captured() {
            shell.publish((observe.on_probe)(ProbeMessage::Observed {
                window: observe.window,
                event: event.clone(),
                status: WireStatus::Captured,
            }));
        }
    }

    fn mouse_interaction(
        &self,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        let cursor = self.filter.cursor.unwrap_or(cursor);
        self.content
            .as_overlay()
            .mouse_interaction(layout, cursor, renderer)
    }

    fn overlay<'b>(
        &'b mut self,
        layout: Layout<'b>,
        renderer: &Renderer,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        let (filter, observe) = (self.filter, self.observe);
        let nested = self.content.as_overlay_mut().overlay(layout, renderer)?;
        Some(FilterOverlay::wrap(nested, filter, observe))
    }

    fn index(&self) -> f32 {
        self.content.as_overlay().index()
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use iced_core::clipboard;
    use icedwright_protocol::{
        Hello, Input, PROTOCOL, Request, RequestId, WindowOrdinal, WireButton, WireEvent,
    };
    use serde_json::Value;

    use super::super::dispatch::{ClientId, ProbeState, dispatch};
    use super::super::tasks::TaskHub;
    use super::*;

    type Seen = Arc<Mutex<Vec<(Event, mouse::Cursor)>>>;

    /// Records what it is handed; captures presses and can invalidate the layout on them.
    struct Recorder {
        seen: Seen,
        invalidate_on_press: bool,
    }

    impl iced_core::Widget<ProbeMessage, (), ()> for Recorder {
        fn size(&self) -> Size<Length> {
            Size::new(Length::Fill, Length::Fill)
        }

        fn layout(&mut self, _: &mut Tree, _: &(), limits: &layout::Limits) -> layout::Node {
            layout::Node::new(limits.max())
        }

        fn draw(
            &self,
            _: &Tree,
            _: &mut (),
            _: &(),
            _: &renderer::Style,
            _: Layout<'_>,
            _: mouse::Cursor,
            _: &Rectangle,
        ) {
        }

        fn update(
            &mut self,
            _: &mut Tree,
            event: &Event,
            _: Layout<'_>,
            cursor: mouse::Cursor,
            _: &(),
            _: &mut dyn Clipboard,
            shell: &mut Shell<'_, ProbeMessage>,
            _: &Rectangle,
        ) {
            if matches!(event, Event::Window(_)) {
                return;
            }
            if let Ok(mut seen) = self.seen.lock() {
                seen.push((event.clone(), cursor));
            }
            if matches!(event, Event::Mouse(mouse::Event::ButtonPressed(_))) {
                shell.capture_event();
                if self.invalidate_on_press {
                    shell.invalidate_layout();
                }
            }
        }
    }

    fn driven_state(events: Vec<WireEvent>) -> (ProbeState, window::Id) {
        let mut state = ProbeState::new("t", 1, Arc::new(TaskHub::new()), false);
        let window = window::Id::unique();
        let _ = state.window_opened(window, icedwright_types::Size::new(100.0, 100.0));
        let call = |state: &mut ProbeState, id, method, params| {
            dispatch(state, ClientId(1), RequestId(id), method, params)
        };
        let hello = Hello {
            protocol: PROTOCOL,
            client: "t".to_owned(),
            os_keyboard: false,
        };
        let _ = call(
            &mut state,
            0,
            Hello::METHOD,
            serde_json::to_value(hello).unwrap_or(Value::Null),
        );
        let input = Input {
            window: WindowOrdinal(0),
            events,
            guard: None,
        };
        let _ = call(
            &mut state,
            1,
            Input::METHOD,
            serde_json::to_value(input).unwrap_or(Value::Null),
        );
        (state, window)
    }

    fn click_events() -> Vec<WireEvent> {
        vec![
            WireEvent::CursorMoved {
                position: icedwright_types::Point::new(10.0, 20.0),
            },
            WireEvent::ButtonPressed {
                button: WireButton::Left,
            },
            WireEvent::ButtonReleased {
                button: WireButton::Left,
            },
        ]
    }

    /// Runs one event through a root over `state`'s feed, returning what was published and
    /// whether the layout was invalidated.
    fn pass(
        state: &ProbeState,
        window: window::Id,
        tree: &mut Option<Tree>,
        recorder: Recorder,
        event: &Event,
        cursor: mouse::Cursor,
    ) -> (Vec<ProbeMessage>, bool) {
        let mut element: Element<'_, ProbeMessage, (), ()> =
            Root::new(window, state.feed(window), Element::new(recorder), |m| m).into();
        let tree = tree.get_or_insert_with(|| Tree::new(&element));
        tree.diff(&element);
        let limits = layout::Limits::new(Size::ZERO, Size::new(100.0, 100.0));
        let node = element.as_widget_mut().layout(tree, &(), &limits);
        let mut messages = Vec::new();
        let mut shell = Shell::new(&mut messages);
        let viewport = Rectangle::with_size(Size::new(100.0, 100.0));
        element.as_widget_mut().update(
            tree,
            event,
            Layout::new(&node),
            cursor,
            &(),
            &mut clipboard::Null,
            &mut shell,
            &viewport,
        );
        let invalid = shell.is_layout_invalid();
        (messages, invalid)
    }

    fn redraw() -> Event {
        Event::Window(window::Event::RedrawRequested(crate::time::now()))
    }

    #[test]
    fn a_redraw_delivers_the_queue_with_the_synthetic_cursor() {
        let (state, window) = driven_state(click_events());
        let seen: Seen = Arc::default();
        let recorder = Recorder {
            seen: Arc::clone(&seen),
            invalidate_on_press: false,
        };
        let mut tree = None;
        let (messages, _) = pass(
            &state,
            window,
            &mut tree,
            recorder,
            &redraw(),
            mouse::Cursor::Unavailable,
        );
        let Some(ProbeMessage::Delivered {
            through, statuses, ..
        }) = messages.into_iter().next()
        else {
            panic!("nothing delivered");
        };
        assert_eq!(through, 3);
        assert_eq!(
            statuses,
            vec![
                (1, WireStatus::Ignored),
                (2, WireStatus::Captured),
                (3, WireStatus::Ignored)
            ]
        );
        let seen = seen.lock().map(|s| s.clone()).unwrap_or_default();
        assert_eq!(seen.len(), 3);
        assert_eq!(seen[1].1, mouse::Cursor::Available(Point::new(10.0, 20.0)));
        assert_eq!(state.frame().0, 1);
    }

    #[test]
    fn delivered_events_are_not_delivered_again() {
        let (state, window) = driven_state(click_events());
        let seen: Seen = Arc::default();
        let mut tree = None;
        let make = || Recorder {
            seen: Arc::clone(&seen),
            invalidate_on_press: false,
        };
        let _ = pass(
            &state,
            window,
            &mut tree,
            make(),
            &redraw(),
            mouse::Cursor::Unavailable,
        );
        let (again, _) = pass(
            &state,
            window,
            &mut tree,
            make(),
            &redraw(),
            mouse::Cursor::Unavailable,
        );
        assert!(again.is_empty());
        assert_eq!(seen.lock().map(|s| s.len()).unwrap_or(0), 3);
    }

    #[test]
    fn an_event_that_invalidates_layout_defers_the_rest() {
        let (state, window) = driven_state(click_events());
        let seen: Seen = Arc::default();
        let mut tree = None;
        let make = || Recorder {
            seen: Arc::clone(&seen),
            invalidate_on_press: true,
        };
        let (first, invalid) = pass(
            &state,
            window,
            &mut tree,
            make(),
            &redraw(),
            mouse::Cursor::Unavailable,
        );
        assert!(invalid);
        assert!(matches!(
            first[..],
            [ProbeMessage::Delivered { through: 2, .. }]
        ));
        let (second, _) = pass(
            &state,
            window,
            &mut tree,
            make(),
            &redraw(),
            mouse::Cursor::Unavailable,
        );
        assert!(matches!(
            second[..],
            [ProbeMessage::Delivered { through: 3, .. }]
        ));
        assert_eq!(seen.lock().map(|s| s.len()).unwrap_or(0), 3);
    }

    #[test]
    fn real_pointer_and_keys_are_dropped_while_driven_exclusively() {
        let (state, window) = driven_state(Vec::new());
        let seen: Seen = Arc::default();
        let mut tree = None;
        let make = || Recorder {
            seen: Arc::clone(&seen),
            invalidate_on_press: false,
        };
        let real = Event::Mouse(mouse::Event::CursorMoved {
            position: Point::new(1.0, 1.0),
        });
        let _ = pass(
            &state,
            window,
            &mut tree,
            make(),
            &real,
            mouse::Cursor::Available(Point::ORIGIN),
        );
        assert_eq!(seen.lock().map(|s| s.len()).unwrap_or(9), 0);
    }

    #[test]
    fn real_input_passes_through_when_nobody_drives() {
        let mut state = ProbeState::new("t", 1, Arc::new(TaskHub::new()), false);
        let window = window::Id::unique();
        let _ = state.window_opened(window, icedwright_types::Size::new(100.0, 100.0));
        let seen: Seen = Arc::default();
        let mut tree = None;
        let recorder = Recorder {
            seen: Arc::clone(&seen),
            invalidate_on_press: false,
        };
        let real = Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left));
        let cursor = mouse::Cursor::Available(Point::new(3.0, 3.0));
        let (messages, _) = pass(&state, window, &mut tree, recorder, &real, cursor);
        assert!(messages.is_empty());
        let seen = seen.lock().map(|s| s.clone()).unwrap_or_default();
        assert_eq!(seen, vec![(real, cursor)]);
    }
}
