//! Renders of every studio view and state, light and dark, at a desktop and a narrow size, for
//! people reviewing the design. Each render drives studio through icedwright the way a person
//! would. With `STUDIO_REVIEW_DIR` set the PNGs are written there; `cargo xtask studio-review`
//! sets it. Without it the renders are only checked to be drawn, at one theme and size, so
//! the suite stays quick. Each test shoots two scenes, so none runs long under load.

mod common;
mod scenes;

use icedwright_studio::Appearance;

use scenes::Scene;

/// How many scenes one test shoots.
const PER_TEST: usize = 2;

/// Shoots scenes `chunk * PER_TEST` onwards of `scenes`.
fn render(scenes: &[Scene], chunk: usize) -> icedwright::Result {
    let writing = std::env::var_os("STUDIO_REVIEW_DIR").is_some();
    let appearances: &[Appearance] = if writing {
        &[Appearance::Light, Appearance::Dark]
    } else {
        &[Appearance::Light]
    };
    for scene in scenes.iter().skip(chunk * PER_TEST).take(PER_TEST) {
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

/// The scene lists and how many tests cover each.
fn lists() -> [(&'static str, Vec<Scene>, usize); 4] {
    [
        ("trace", scenes::trace(), 12),
        ("trace tabs", scenes::trace_tabs(), 8),
        ("headed", scenes::headed(), 8),
        ("others", scenes::others(), 8),
    ]
}

// milestone: Traces and studio
#[test]
fn the_render_tests_cover_every_scene() {
    for (name, scenes, tests) in lists() {
        assert!(
            scenes.len() <= tests * PER_TEST,
            "{} {name} scenes, but tests cover {}; add render tests",
            scenes.len(),
            tests * PER_TEST
        );
    }
}

macro_rules! renders {
    ($($test:ident: $list:ident $chunk:literal;)*) => {
        $(
            // milestone: Traces and studio
            #[test]
            fn $test() -> icedwright::Result {
                render(&scenes::$list(), $chunk)
            }
        )*
    };
}

renders! {
    trace_0: trace 0;
    trace_1: trace 1;
    trace_2: trace 2;
    trace_3: trace 3;
    trace_4: trace 4;
    trace_5: trace 5;
    trace_6: trace 6;
    trace_7: trace 7;
    trace_8: trace 8;
    trace_9: trace 9;
    trace_10: trace 10;
    trace_11: trace 11;
    trace_tabs_0: trace_tabs 0;
    trace_tabs_1: trace_tabs 1;
    trace_tabs_2: trace_tabs 2;
    trace_tabs_3: trace_tabs 3;
    trace_tabs_4: trace_tabs 4;
    trace_tabs_5: trace_tabs 5;
    trace_tabs_6: trace_tabs 6;
    trace_tabs_7: trace_tabs 7;
    headed_0: headed 0;
    headed_1: headed 1;
    headed_2: headed 2;
    headed_3: headed 3;
    headed_4: headed 4;
    headed_5: headed 5;
    headed_6: headed 6;
    headed_7: headed 7;
    others_0: others 0;
    others_1: others 1;
    others_2: others 2;
    others_3: others 3;
    others_4: others 4;
    others_5: others 5;
    others_6: others 6;
    others_7: others 7;
}
