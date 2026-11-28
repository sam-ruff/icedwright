//! `HitProbe`, the root wrapper a harness puts around each window's view to learn which layer
//! iced handed the cursor to.

use iced_core::layout::{self, Layout};
use iced_core::widget::{Operation, Tree, tree};
use iced_core::{
    Clipboard, Element, Event, Length, Rectangle, Shell, Size, Vector, mouse, overlay, renderer,
};
use icedwright_types::CursorSeen;

use crate::recorder::OverlayMarker;

/// Overlay layers deeper than this are still drawn and operated, but not read.
const DEPTHS: usize = 8;

/// Reported through `Operation::custom` by [`HitProbe`] for each layer: the kind of cursor the
/// layer was handed for its last mouse event, or `None` when it has had none since the
/// interface was built. Depth 0 is the base layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LayerCursor {
    /// 0 for the base layer, then the overlay nesting depth.
    pub depth: u16,
    /// What the layer was handed.
    pub seen: Option<CursorSeen>,
}

/// Wraps a window's root element. It forwards everything to the content, records the cursor
/// kind each layer is handed in `update` for mouse events, and reports one [`LayerCursor`] per
/// layer, plus an [`OverlayMarker`] before each overlay's content, when an operation runs.
///
/// It records in `update` only: `stack` asks every layer for its `mouse_interaction` with the
/// unlevitated cursor, which would overwrite a correct reading.
#[must_use = "a HitProbe does nothing until it is converted into an Element"]
pub struct HitProbe<'a, Message, Theme, Renderer> {
    content: Element<'a, Message, Theme, Renderer>,
    seen: [Option<CursorSeen>; DEPTHS],
}

impl<Message, Theme, Renderer> std::fmt::Debug for HitProbe<'_, Message, Theme, Renderer> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HitProbe")
            .field("seen", &self.seen)
            .finish_non_exhaustive()
    }
}

impl<'a, Message, Theme, Renderer> HitProbe<'a, Message, Theme, Renderer> {
    /// Wraps `content`.
    pub fn new(content: impl Into<Element<'a, Message, Theme, Renderer>>) -> Self {
        Self {
            content: content.into(),
            seen: [None; DEPTHS],
        }
    }
}

impl<'a, Message, Theme, Renderer> From<HitProbe<'a, Message, Theme, Renderer>>
    for Element<'a, Message, Theme, Renderer>
where
    Message: 'a,
    Theme: 'a,
    Renderer: iced_core::Renderer + 'a,
{
    fn from(probe: HitProbe<'a, Message, Theme, Renderer>) -> Self {
        Element::new(probe)
    }
}

fn seen(cursor: mouse::Cursor) -> CursorSeen {
    match cursor {
        mouse::Cursor::Available(_) => CursorSeen::Available,
        mouse::Cursor::Levitating(_) => CursorSeen::Levitating,
        mouse::Cursor::Unavailable => CursorSeen::Unavailable,
    }
}

fn depth_of(index: usize) -> u16 {
    u16::try_from(index).unwrap_or(u16::MAX)
}

impl<Message, Theme, Renderer> iced_core::Widget<Message, Theme, Renderer>
    for HitProbe<'_, Message, Theme, Renderer>
where
    Renderer: iced_core::Renderer,
{
    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn size_hint(&self) -> Size<Length> {
        self.content.as_widget().size_hint()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.content.as_widget_mut().layout(tree, renderer, limits)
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
        self.content
            .as_widget()
            .draw(tree, renderer, theme, style, layout, cursor, viewport);
    }

    fn tag(&self) -> tree::Tag {
        self.content.as_widget().tag()
    }

    fn state(&self) -> tree::State {
        self.content.as_widget().state()
    }

    fn children(&self) -> Vec<Tree> {
        self.content.as_widget().children()
    }

    fn diff(&self, tree: &mut Tree) {
        self.content.as_widget().diff(tree);
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        let mut reading = LayerCursor {
            depth: 0,
            seen: self.seen[0],
        };
        operation.custom(None, layout.bounds(), &mut reading);
        self.content
            .as_widget_mut()
            .operate(tree, layout, renderer, operation);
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
        if matches!(event, Event::Mouse(_)) {
            self.seen[0] = Some(seen(cursor));
        }
        self.content.as_widget_mut().update(
            tree, event, layout, cursor, renderer, clipboard, shell, viewport,
        );
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        self.content
            .as_widget()
            .mouse_interaction(tree, layout, cursor, viewport, renderer)
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        let [_, deeper @ ..] = &mut self.seen;
        let content =
            self.content
                .as_widget_mut()
                .overlay(tree, layout, renderer, viewport, translation)?;
        Some(ProbeOverlay::wrap(content, deeper, 1))
    }
}

/// Wraps one overlay layer, recording into its slot of the root probe's readings.
struct ProbeOverlay<'a, Message, Theme, Renderer> {
    content: overlay::Element<'a, Message, Theme, Renderer>,
    slots: &'a mut [Option<CursorSeen>],
    depth: usize,
}

impl<'a, Message, Theme, Renderer> ProbeOverlay<'a, Message, Theme, Renderer>
where
    Renderer: iced_core::Renderer,
{
    fn wrap(
        content: overlay::Element<'a, Message, Theme, Renderer>,
        slots: &'a mut [Option<CursorSeen>],
        depth: usize,
    ) -> overlay::Element<'a, Message, Theme, Renderer>
    where
        Message: 'a,
        Theme: 'a,
        Renderer: 'a,
    {
        overlay::Element::new(Box::new(ProbeOverlay {
            content,
            slots,
            depth,
        }))
    }
}

impl<Message, Theme, Renderer> overlay::Overlay<Message, Theme, Renderer>
    for ProbeOverlay<'_, Message, Theme, Renderer>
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
        self.content
            .as_overlay()
            .draw(renderer, theme, style, layout, cursor);
    }

    fn operate(&mut self, layout: Layout<'_>, renderer: &Renderer, operation: &mut dyn Operation) {
        let depth = depth_of(self.depth);
        let mut reading = LayerCursor {
            depth,
            seen: self.slots.first().copied().flatten(),
        };
        operation.custom(None, layout.bounds(), &mut reading);
        operation.custom(None, layout.bounds(), &mut OverlayMarker { depth });
        let content = &mut self.content;
        operation.traverse(&mut |operation| {
            content
                .as_overlay_mut()
                .operate(layout, renderer, operation);
        });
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
        if matches!(event, Event::Mouse(_))
            && let Some(slot) = self.slots.first_mut()
        {
            *slot = Some(seen(cursor));
        }
        self.content
            .as_overlay_mut()
            .update(event, layout, cursor, renderer, clipboard, shell);
    }

    fn mouse_interaction(
        &self,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        self.content
            .as_overlay()
            .mouse_interaction(layout, cursor, renderer)
    }

    fn overlay<'b>(
        &'b mut self,
        layout: Layout<'b>,
        renderer: &Renderer,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        let depth = self.depth + 1;
        let deeper: &'b mut [Option<CursorSeen>] = match &mut *self.slots {
            [_, rest @ ..] => rest,
            [] => &mut [],
        };
        let nested = self.content.as_overlay_mut().overlay(layout, renderer)?;
        Some(ProbeOverlay::wrap(nested, deeper, depth))
    }

    fn index(&self) -> f32 {
        self.content.as_overlay().index()
    }
}
