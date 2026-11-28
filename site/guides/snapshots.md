---
title: Snapshots
description: Semantic and visual snapshots, masks, fonts and cargo icedwright review.
---

# Snapshots

icedwright has two kinds of snapshot. A semantic snapshot writes a widget's subtree of the semantic tree as YAML and needs no pixels, so it runs under plain `cargo test`. A visual snapshot renders the window with tiny-skia and the bundled fonts, waits for two identical frames and compares the result with a PNG baseline under the test crate's `tests/screenshots/`.

But visual snapshots need a process per test. cosmic-text keeps one font database per process, and a font loaded by one test can change the glyphs another draws, so a visual snapshot run under plain `cargo test` fails at once with `SnapshotError::NeedsProcessPerTest`. Run them with `cargo nextest run`. The caret is hidden by default, because iced blinks it on the real clock, and a tooltip with a delay never shows, for the same reason; the [Status](../status.md) page lists both under the `clock` change.

## A whole window, an element and a partial tree

This test from the `notes` example runs in four combinations of theme and scale factor. It compares the whole window with a mask over the last-saved time, then the toolbar alone, then writes the reader's subtree as a semantic snapshot that `insta` reviews:

```rust
--8<-- "notes/tests/looks.rs:matrix"
```

`Harness::to_match_image` takes a whole window; `Handle::to_match_image` crops the frame to the element's visible bounds. The baseline's file name carries the variant, so the dark, scale-two combination compares against `reader@dark-2x.png`. `assert_semantic_snapshot!` stores its YAML as an ordinary `insta` snapshot:

```yaml
--8<-- "notes/tests/snapshots/looks__reader.snap"
```

The YAML is the same text the inspector and failure reports print, with unnamed containers hoisted away, so a refactor that moves a `column` does not change it. When a test cares about a few nodes rather than the whole subtree, a template says only those, and `to_match_semantic` retries it until it matches or the timeout passes:

```rust
--8<-- "cube/tests/semantics.rs:template"
```

`/children: equal` makes the tree's own children an exact list, and `/Read(me)?/` is a regular expression for a name. Everything a template leaves out, such as the other states and the rows' children, is not checked. [Snapshots reference](../reference/snapshots.md) has the full grammar.

## Masks and the caret

Anything that changes from run to run on its own, a clock or a timestamp, goes under a mask. `Screenshot::mask` takes any locator and paints its bounds in `#ff00ff` in both the baseline and the render, so those pixels never differ:

```rust
--8<-- "motion/tests/snapshots.rs:mask"
```

A mask that matches nothing is noted in the failure report rather than ignored. The caret follows `Caret::Hide` unless the screenshot asks otherwise: iced's text inputs and editors are drawn as if the window were unfocused, so a focused editor gives the same frame every run.

```rust
--8<-- "notes/tests/looks.rs:caret"
```

`Caret::Show` is refused with `SnapshotError::CaretOnRealClock` for any field whose caret blinks on the real clock.

## Waiting for a still frame

A visual snapshot renders, advances one frame, and renders again until two frames match. An animation that has not finished is still moving, so the comparison waits for it; if 120 frames pass without two matching, it fails with `NeverStable` and writes the last two frames. A wait that finds the app idle ends the retry, since nothing could change the picture. Element snapshots work the same way:

```rust
--8<-- "motion/tests/snapshots.rs:element"
```

## When a snapshot fails or is new

A changed or new visual snapshot fails the test and writes `actual.png`, `expected.png` (absent when there is no baseline), `diff.png` and `pending.json` under `target/icedwright/snapshots-failed/<crate>/<module>/<test>/<name>@<variant>/`, or under `ICEDWRIGHT_OUT_DIR` when it is set. Nothing is written beside your source. The failure message names each file.

```sh
cargo nextest run
cargo icedwright review          # accept or reject each pending snapshot
cargo icedwright review --accept-all reader
```

Accepting copies `actual.png` to the baseline, after checking the baseline has not changed since the comparison. Under `CI` accepting is refused, because baselines should change only through a commit. `ICEDWRIGHT_UPDATE=always` writes baselines directly instead of failing, and is also refused under `CI`. Semantic snapshots go through `cargo insta review` as any other `insta` snapshot; `cargo icedwright review` reminds you when `.snap.new` files are waiting. The [Command line](../reference/command-line.md) page has every flag.

## Fonts and platforms

Every harness loads the same fonts: iced's built-in faces plus Inter 4.1 and JetBrains Mono 2.304, with `en-US` fallback order, so text renders identically on every machine that runs tiny-skia. An app that loads a font outside that set through `Settings::fonts` or a `LoadFont` task fails with `FontsNeedProcessPerTest` unless nextest runs it. The baselines in the example apps were drawn on Linux; a perceptual threshold of 0.1 and anti-aliased pixels being ignored by default absorb small rasteriser differences, and `Screenshot::max_diff_pixels` or `max_diff_ratio` loosen a comparison further. The bundled fonts come from the default `bundled-fonts` feature, which adds about 2 MB to test binaries. With `default-features = false`, or with `HarnessConfig::system_fonts(true)` for one harness, the machine's own fonts stay loaded instead; that needs a process per test, and every visual snapshot's report then warns that its pixels may differ between machines. `Screenshot::scale(..)` renders one snapshot at another scale factor without changing the layout or telling the app, so a single test can keep a `@2x` baseline beside its usual one. Running each snapshot across sizes, scale factors and themes is covered in [Sizes, scale factors and themes](sizes-scale-factors-and-themes.md).
