---
title: Sizes, scale factors and themes
description: Window sizes, scale factors, light and dark, and the run matrix.
---

# Sizes, scale factors and themes

One `#[icedwright::test]` with a `matrix(..)` becomes one test per combination of window size, system theme, scale factor and locale, each with its own harness, and a visual snapshot in each combination is compared with its own baseline. The `notes` example's reader test below runs four times, as `the_reader_looks_right::light_x1`, `light_x2`, `dark_x1` and `dark_x2`:

```rust
--8<-- "notes/tests/looks.rs:matrix"
```

The axes are typed values from `icedwright::matrix` and `icedwright::units`, and the macro checks each one while it expands. `themes(Theme::Dim)`, `scales(ScaleFactor::new(0.2))`, a locale that is not a BCP 47 tag or a value of one axis given to another (`themes(Size::Phone)`) are compile errors pointing at the value. A failing combination is reported under its own name, so `cargo nextest run reader_looks_right::dark_x2` reruns only that one.

## The axes

| Axis | Values | What the harness does with it |
|---|---|---|
| `sizes(..)` | `Size::Phone` (360 by 780), `Size::Tablet` (768 by 1024), `Size::Desktop` (1280 by 800), `Size::Custom(w, h)`, all logical pixels | sets the main window's logical size |
| `themes(..)` | `Theme::Light`, `Theme::Dark` | answers `system::theme()` and `system::theme_changes()`; a program whose `theme()` returns `None` follows it |
| `scales(..)` | `ScaleFactor::ONE`, `X1_25`, `X1_5`, `TWO`, `THREE`, or `ScaleFactor::new(f)` from 0.5 to 4.0 | sets the system scale factor, which the app's own `scale_factor` still multiplies |
| `locales(..)` | `Locale::EN_GB`, `EN_US`, `DE`, `FR`, `ES`, `AR`, `HE`, `JA`, or `Locale::parse("pt-BR")` | nothing: iced has no locale, so the app's launch function reads it from the `Environment` fixture |

`Size::dimensions` gives the width and height of a size. `Locale::parse` is a `const fn` that refuses a malformed tag with `InvalidLocale`, and `Locale::tag` gives the tag back. An axis you do not list keeps its default: the program's own window size, the light theme, scale one and `en-GB`.

Combination names join the axes that have more than one value, in the order size, theme, scale, locale (`phone_dark_x1_25_ar`). When every listed axis has one value, the name uses all of them. The same axes name snapshot files, `reader@dark-2x.png`, with sizes written `phone` or `w1024h700` and scales `1x`, `1.25x` or `2x`.

## Fewer combinations

A full product grows fast: four sizes, two themes, three scales and three locales is 72 tests. `exclude(Size::Phone, ScaleFactor::TWO)` drops every combination holding both values, and `pairwise` asks for a set in which every pair of values from two axes appears at least once, which for that example is in the low teens. The pairwise set is built by a greedy all-pairs construction at compile time, so it is the same on every build, and the generated module's doc comment states how many tests it holds.

## Reusing a matrix

`icedwright::matrix!` names a matrix once, and tests refer to it with `matrix = name`. A test can also take the current combination as an `&Environment` parameter:

```rust
--8<-- "notes/tests/looks.rs:named-matrix"
```

`#[icedwright::suite(app = launch, matrix(..))]` on an inline module gives every `#[icedwright::test]` inside it the same settings. It works only on inline modules, because attributes on file modules are unstable in Rust.

## Without the macro

The axes are ordinary harness settings, so a plain `#[test]` sets them on a `HarnessConfig` or a `HarnessBuilder`: `.size(..)` takes a logical size, `.scale_factor(ScaleFactor::TWO)` the system factor and `.system_theme(..)` iced's `theme::Mode`. A visual snapshot names its file from the harness's `Variant`, which `HarnessConfig::variant` sets together with those three; a test that sets only the size keeps the plain file name. The [Multiple windows](multiple-windows.md) guide covers a scale factor per window.

One caveat holds whichever way you set the theme. Nothing in icedwright sets the `ICED_THEME` variable, because iced reads it once per process into a `OnceLock`, and one test would then decide the theme for every other test in the binary. An app that hard-codes `Theme::Light` in its `theme()` renders light in a `dark` combination; the harness cannot change that, and the test's snapshot shows it.

The [Test macro reference](../reference/test-macro.md) lists every key the attribute takes, and [Snapshots](snapshots.md) covers what a combination's baseline holds.
