---
title: Snapshots
description: Snapshot types and the template grammar with its state names.
---

# Snapshots

`icedwright::snapshot` holds the visual and semantic snapshot calls, their options and the PNG format; the pure halves (pixel diffs, masks, crops and the template matcher) are in `icedwright-check`, and the YAML writer is `icedwright_semantics::yaml`. The [Snapshots guide](../guides/snapshots.md) shows them in use. The full API is on [docs.rs](https://docs.rs/icedwright/latest/icedwright/snapshot/).

## Calls

| Call | What it does |
|---|---|
| `Harness::to_match_image(name, &Screenshot)` | compares a whole window, the focused one unless `Screenshot::window` names another, with its baseline |
| `Handle::to_match_image(name, &Screenshot)` | the same, cropped to the element's visible bounds |
| `Harness::capture(&Screenshot)`, `Handle::screenshot(&Screenshot)` | the settled, masked `Frame` without comparing it |
| `Handle::semantic_yaml(&YamlOptions)` | the subtree as YAML, once |
| `Handle::stable_semantic_yaml(&YamlOptions)` | the YAML once two consecutive frames agree, or `NeverStableYaml` |
| `Handle::to_match_semantic(template)`, `to_match_semantic_with(template, &SemanticOptions)` | retries a partial template until it matches or the timeout passes |
| `assert_semantic_snapshot!(handle)`, `assert_semantic_snapshot!("name", handle)`, `assert_semantic_snapshot!(handle, &options)`, `assert_semantic_snapshot!(handle, @"..")` for an inline snapshot | the stable YAML as an `insta` snapshot, named after the window size; uses `?`, so the test returns `icedwright::Result` |

A snapshot name is letters, digits, `-`, `_` and `.`; anything else is `SnapshotError::InvalidName`. Baselines live at `tests/screenshots/<test binary>/<module path>/<test>/<name>[@variant].png` in the test crate.

## `Screenshot`

`Screenshot::new()` is the default: a perceptual threshold of 0.1, no changed pixels allowed, anti-aliased pixels ignored, masks painted `#ff00ff`, the caret hidden, element screenshots cropped, and the harness's own timeout. Its builder methods are `threshold(Ratio)`, `max_diff_pixels(u32)`, `max_diff_ratio(Ratio)`, `include_anti_aliased(bool)`, `mask(locator)` (repeatable), `mask_colour(Rgba)`, `caret(Caret)`, `full_frame(bool)` (the whole window with the element outlined, instead of a crop), `clip(Logical<Rect>)` for part of a window, `window(id)`, `timeout(..)`, `only(fn(&Variant) -> bool)`, which skips the comparison in combinations the function rejects, and `scale(ScaleFactor)`, which rasterises at that factor instead of the run's, with the layout unchanged and nothing sent to the app. A scaled snapshot is named after its own scale in place of the variant's, so `reader@2x.png` sits beside the variant's baseline. Either diff limit set alone is the only limit; set both and both must hold. Options are taken by reference, so one value serves several calls.

`Caret` is `Hide` (the default: iced's inputs draw as if unfocused, and other focused fields are masked) or `Show`, refused with `CaretOnRealClock` for a caret on the real clock. `RenderOptions` carries the same choice for `Harness::render_with`.

`SemanticOptions` has `yaml(YamlOptions)`, `timeout(..)` and `per_theme(bool)`, which adds the theme to the snapshot's name. Without it, two harnesses in one test whose themes give different YAML for one snapshot fail with a suggestion to use `per_theme`, and each snapshot's YAML is recorded per theme under `<out>/semantic-themes/`, where `themes::disagreements(out_dir)` compares the records of a whole run and returns each `Disagreement`; `themes::compare` is the pure half and `themes::DIR` the directory name. `YamlOptions` chooses what the writer includes: `include_bounds`, `include_ids`, `include_ignored` (unnamed containers instead of hoisting their children), `mask_props`, `depth`, `max_lines` and `refs` (`[ref=eN]` on interactive nodes).

## Variants

`Variant` is the combination a snapshot belongs to: an optional `matrix::Theme`, `matrix::Size` and `ScaleFactor`, set with `theme`, `size` and `scale`. `HarnessConfig::variant` or `Variant::apply` puts it on a harness, which also sets the system theme, window size and scale factor, and `Harness::variant()` reads it back. A dimension that is `None` is left out of file names, so a test with no variant writes `reader.png` and one in the dark, scale-two combination `reader@dark-2x.png`. `theme_name`, `size_name` and `scale_name` give each part (`dark`, `phone` or `w1024h700`, `2x`).

## Failures and the environment

`SnapshotError` is every way a snapshot can fail: `NeedsProcessPerTest`, `FontsNeedProcessPerTest`, `FontSetChanged`, `CaretOnRealClock`, `NeverStable` (with the last two frames written out), `NeverStableYaml`, `Visual`, `Semantic` (holding the `MatchReport`), `Template`, `Crop`, `Png`, `InvalidName` and `Location`. A `Visual` failure holds a `VisualFailure`: the snapshot's stem, a `VisualKind` (`New`, `Changed` with its `DiffResult`, or `Resized`), whether the baseline was drawn with another font set, the baseline path, the files written for review and notes such as a mask that matched nothing.

`SnapshotEnv` is what the process environment says: the `Runner` (`ProcessPerTest` under nextest's default mode, `Shared` otherwise), the `UpdateMode` (`Review`, or `Always` from `ICEDWRIGHT_UPDATE=always`), whether `CI` is set, the output directory and the test's crate, binary and path. The pending-snapshot store behind `cargo icedwright review` is on the [Command line](command-line.md) page.

## Pixels

`Frame` is RGBA at physical pixels with its `ScaleFactor`: `Frame::new` checks the buffer's length, `rgba` and `into_rgba` give the bytes, `size` the physical size, `logical_size` the logical one, `scale` the factor, `pixel(x, y)` one pixel, and `crop` a logical region, failing with `FrameError`. `encode_png(&frame, &PngMetadata)` and `decode_png` write and read baselines; `PngMetadata` is a sorted map of text chunks with named keys for the icedwright version, renderer, theme, logical size, scale factor, font fingerprint and variant, and decoding gives back an equal `Frame`.

The pure functions under them are in `icedwright_check::snapshot`. `diff(expected, actual, &DiffOptions)` returns a `DiffResult` (changed, anti-aliased, masked and total pixels, whether it passed, and the diff image) or `DiffError::SizeMismatch` when the sizes or scales differ. `DiffOptions` holds the threshold, the anti-aliasing switch, both limits, a `PixelMask` and the mask colour. `mask(frame, regions, origin, colour)` paints logical regions and returns `Masked`, whose `missed` lists regions that covered no pixel. `crop_to_node(frame, node)` returns a `Crop` with its region, origin and a `clamped` flag, or `CropError` for a node with no visible part. `Rgba` is one colour, built with `Rgba::rgb`.

## Template grammar

A template is the semantic YAML with three additions: a regular expression between slashes wherever a name or text may go, bare state names meaning true, and `- /children: <mode>` as the first entry of a level.

```yaml
- /children: equal
- listitem:
  - checkbox "Water the beans" [checked=false]
- listitem /Sow( the)? leeks/
- textbox "New item": Sow the leeks
```

Each entry is a role, an optional quoted name or `/regex/`, attributes in brackets, and an optional text or value after a colon. An entry matches a node when the role is equal and every name, state, attribute and text it lists matches; what it leaves out is not checked. Top-level entries match the subject or anything below it, each strictly later in document order than the one before. Below that, an entry's children match a subsequence of the node's children, in order. `/children: equal` makes that level exact, `deep-equal` makes every level below exact, and `contain` turns exactness off again under a `deep-equal`. A quoted name is the whole text after collapsing whitespace. Besides states, the attributes are `level`, `position`, `set-size`, `description`, `placeholder`, `tooltip`, `value`, `min`, `max`, `step` and `prop:<name>`. Text after a colon on a node that is not text matches its value, or else the text of the text nodes below it.

`Template::parse` reads a template, ignoring indentation common to every line, and `Template::source` gives it back; a template that does not parse is a `TemplateError` with its line, column and a caret under the problem. `Template::matches(&tree, node)` returns a `MatchReport` with the template and the actual YAML, and `is_match` says whether it matched. Otherwise its `Mismatch` names the template line, the expected entry, the nearest actual line, the YAML of the level it was looked in, and a `Reason`: missing, role, name, state, attribute, text, out of order, an extra child under `equal`, or YAML that could not be read.

The matcher writes the subject with `yaml::write` and reads it back with `yaml::read` before matching, so it sees exactly what a snapshot shows.

## State names

The YAML writer, the template reader and selector strings use these names, in this order, from `yaml::STATE_NAMES`. A state prints bare when true (`[disabled]`) and with its value otherwise (`[expanded=false]`, `[checked=mixed]`); the last five are flags that print only when set.

<!-- generated:yaml:start -->
| State | Name |
|---|---|
| `StateName::Disabled` | `disabled` |
| `StateName::Readonly` | `readonly` |
| `StateName::Checked` | `checked` |
| `StateName::Pressed` | `pressed` |
| `StateName::Expanded` | `expanded` |
| `StateName::Selected` | `selected` |
| `StateName::Focused` | `focused` |
| `StateName::Current` | `current` |
| `StateName::Busy` | `busy` |
| `StateName::Required` | `required` |
| `StateName::Invalid` | `invalid` |
| `StateName::Multiline` | `multiline` |
| `StateName::Multiselectable` | `multiselectable` |
| `StateName::Modal` | `modal` |
| `StateName::Focusable` | `focusable` |
| `StateName::Hidden` | `hidden` |
| `StateName::Offscreen` | `offscreen` |
| `StateName::Inert` | `inert` |
<!-- generated:yaml:end -->

`yaml::write(&tree, node, &YamlOptions)` always produces valid YAML: awkward keys are single-quoted, awkward values double-quoted with YAML's escapes, and a key longer than 1024 characters becomes an explicit `? key` entry. `yaml::normalise` folds those forms back into one line per entry, and `yaml::read` parses YAML back into a tree, so a write after a read gives the same text.

## Fonts

`fonts::ensure_loaded()` runs before every harness boots and replaces cosmic-text's font system with iced's built-in faces plus the bundled set, with a fixed `en-US` locale, so face ids and fallback order are the same on every machine. The bundled set is `fonts::BUNDLED`: `INTER_REGULAR`, `INTER_MEDIUM`, `INTER_SEMIBOLD` and `INTER_BOLD` from Inter 4.1, and `JETBRAINS_MONO_REGULAR` and `JETBRAINS_MONO_BOLD` from JetBrains Mono 2.304. `SANS` and `MONO` are their family names; `generic_family` maps iced's generic families onto them, cursive and fantasy included. `faces()` lists every loaded face, and `fingerprint()` is an FNV-1a hash over their bytes, which each baseline's metadata records so a failure can say the font set changed. The bundled set is behind the default `bundled-fonts` feature. `HarnessConfig::system_fonts(true)` keeps the machine's fonts instead, under nextest only, and `fonts::mode()` returns the process's `FontMode`: `FontMode::Bundled`, or `FontMode::System`, whose `is_unreliable` is true, so every visual snapshot's report says its pixels may differ between machines. `FontMode::default_mode()` is the mode the feature selects. `fonts::uncovered(text)` lists the characters no loaded face covers; a visual snapshot records them as an `UncoveredGlyphs` warning diagnostic and a note in its report.
