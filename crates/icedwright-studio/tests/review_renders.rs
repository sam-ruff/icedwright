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

/// Shoots scenes `chunk * PER_TEST` onwards of `scenes`. The last test of a list also checks
/// no scene is left after it, and a test with no scene fails, so the tests match the lists
/// exactly and each one boots studio.
fn render(scenes: &[Scene], chunk: usize, last: bool) -> icedwright::Result {
    let start = chunk * PER_TEST;
    assert!(
        start < scenes.len(),
        "render test {chunk} has no scene; remove it"
    );
    if last {
        assert!(
            scenes.len() <= start + PER_TEST,
            "{} scenes, more than the render tests cover; add one",
            scenes.len()
        );
    }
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

macro_rules! renders {
    ($($test:ident: $list:ident $chunk:literal $last:literal;)*) => {
        $(
            // milestone: Traces and studio
            #[test]
            fn $test() -> icedwright::Result {
                render(&scenes::$list(), $chunk, $last)
            }
        )*
    };
}

renders! {
    trace_0: trace 0 false;
    trace_1: trace 1 false;
    trace_2: trace 2 false;
    trace_3: trace 3 false;
    trace_4: trace 4 false;
    trace_5: trace 5 false;
    trace_6: trace 6 false;
    trace_7: trace 7 false;
    trace_8: trace 8 false;
    trace_9: trace 9 false;
    trace_10: trace 10 true;
    trace_tabs_0: trace_tabs 0 false;
    trace_tabs_1: trace_tabs 1 false;
    trace_tabs_2: trace_tabs 2 false;
    trace_tabs_3: trace_tabs 3 false;
    trace_tabs_4: trace_tabs 4 true;
    headed_0: headed 0 false;
    headed_1: headed 1 false;
    headed_2: headed 2 false;
    headed_3: headed 3 false;
    headed_4: headed 4 true;
    others_0: others 0 false;
    others_1: others 1 false;
    others_2: others 2 false;
    others_3: others 3 false;
    others_4: others 4 false;
    others_5: others 5 true;
}
