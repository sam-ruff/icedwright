//! Renderers from closed windows, kept for the next window on the same thread. A new
//! tiny-skia renderer scans every system font the first time it measures an SVG, which is
//! most of the cost of booting an app with icons.

use std::any::{Any, TypeId};
use std::cell::RefCell;

use iced_core::renderer::Headless;
use iced_core::{Color, Font, Pixels, Rectangle, Size};

/// Renderers kept per thread; any more are dropped.
const KEPT: usize = 4;

#[derive(PartialEq)]
struct Key {
    renderer: TypeId,
    font: Font,
    text_size: Pixels,
}

impl Key {
    fn of<R: 'static>(font: Font, text_size: Pixels) -> Self {
        Self {
            renderer: TypeId::of::<R>(),
            font,
            text_size,
        }
    }
}

thread_local! {
    static KEPT_RENDERERS: RefCell<Vec<(Key, Box<dyn Any>)>> = const { RefCell::new(Vec::new()) };
}

/// A kept renderer made with `font` and `text_size`, if this thread has one.
pub(crate) fn take<R: 'static>(font: Font, text_size: Pixels) -> Option<R> {
    let key = Key::of::<R>(font, text_size);
    KEPT_RENDERERS
        .try_with(|kept| {
            let mut kept = kept.borrow_mut();
            let index = kept.iter().position(|(k, _)| *k == key)?;
            let (_, renderer) = kept.swap_remove(index);
            renderer.downcast::<R>().ok().map(|renderer| *renderer)
        })
        .ok()
        .flatten()
}

/// Keeps `renderer` for the next window, after drawing an empty frame so its caches drop
/// everything the last app drew.
pub(crate) fn keep<R: Headless + iced_core::Renderer + 'static>(
    mut renderer: R,
    font: Font,
    text_size: Pixels,
) {
    renderer.reset(Rectangle::with_size(Size::new(1.0, 1.0)));
    let _ = renderer.screenshot(Size::new(1, 1), 1.0, Color::TRANSPARENT);
    let key = Key::of::<R>(font, text_size);
    let _ = KEPT_RENDERERS.try_with(|kept| {
        let mut kept = kept.borrow_mut();
        if kept.len() < KEPT {
            kept.push((key, Box::new(renderer)));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    type Renderer = iced_renderer::Renderer;

    fn new_renderer() -> Result<Renderer, Box<dyn std::error::Error>> {
        let runtime = tokio::runtime::Builder::new_current_thread().build()?;
        runtime
            .block_on(<Renderer as Headless>::new(
                Font::DEFAULT,
                Pixels(16.0),
                Some("tiny-skia"),
            ))
            .ok_or_else(|| "no tiny-skia renderer".into())
    }

    #[test]
    fn a_kept_renderer_goes_only_to_a_window_with_the_same_font_and_size()
    -> Result<(), Box<dyn std::error::Error>> {
        keep(new_renderer()?, Font::DEFAULT, Pixels(16.0));
        assert!(take::<Renderer>(Font::MONOSPACE, Pixels(16.0)).is_none());
        assert!(take::<Renderer>(Font::DEFAULT, Pixels(14.0)).is_none());
        assert!(take::<Renderer>(Font::DEFAULT, Pixels(16.0)).is_some());
        assert!(take::<Renderer>(Font::DEFAULT, Pixels(16.0)).is_none());
        Ok(())
    }

    #[test]
    fn at_most_a_few_renderers_are_kept() -> Result<(), Box<dyn std::error::Error>> {
        for _ in 0..KEPT + 2 {
            keep(new_renderer()?, Font::DEFAULT, Pixels(16.0));
        }
        let mut taken = 0;
        while take::<Renderer>(Font::DEFAULT, Pixels(16.0)).is_some() {
            taken += 1;
        }
        assert_eq!(taken, KEPT);
        Ok(())
    }
}
