//! Renders of every studio view and state, light and dark, at a desktop and a narrow size, for
//! people reviewing the design. Each render drives studio through icedwright the way a person
//! would. With `STUDIO_REVIEW_DIR` set the PNGs are written there; `cargo xtask studio-review`
//! sets it. Without it the renders are only checked to be drawn, so the suite stays quick.

mod common;
mod scenes;

use icedwright_studio::Appearance;

use scenes::Scene;

/// Shoots every scene. Without an output directory one theme at one size is enough to show
/// each scene draws, so the suite stays quick.
fn render_all(scenes: &[Scene]) -> icedwright::Result {
    let writing = std::env::var_os("STUDIO_REVIEW_DIR").is_some();
    for scene in scenes {
        let appearances: &[Appearance] = if writing {
            &[Appearance::Light, Appearance::Dark]
        } else {
            &[Appearance::Light]
        };
        for appearance in appearances {
            for (size_name, size) in scenes::sizes(scene) {
                if !writing && size_name != "desktop" {
                    continue;
                }
                scenes::shoot(scene, *appearance, size_name, size)?;
            }
        }
    }
    Ok(())
}

// milestone: Traces and studio
#[test]
fn trace_viewer_renders() -> icedwright::Result {
    render_all(&scenes::trace())
}

// milestone: Traces and studio
#[test]
fn trace_detail_tab_renders() -> icedwright::Result {
    render_all(&scenes::trace_tabs())
}

// milestone: Traces and studio
#[test]
fn headed_renders() -> icedwright::Result {
    render_all(&scenes::headed())
}

// milestone: Traces and studio
#[test]
fn other_mode_renders() -> icedwright::Result {
    render_all(&scenes::others())
}
