# Snapshots

icedwright has two kinds of snapshot. A semantic snapshot is the semantic tree, or one locator's subtree, written as YAML and reviewed with `insta`; a partial template lists only the nodes and states a test cares about, as Playwright's ARIA snapshots do. A visual snapshot is a tiny-skia render compared with a baseline PNG by a perceptual diff, with masks over locators that change from run to run. `iced_test` 0.14 already renders snapshots, but it compares bytes exactly (`iced_test-0.14.0/src/simulator.rs:265` to `279`) or by SHA-256 (`matches_hash`, line 307), always renders at a scale factor of 2.0 (line 221), and writes a missing baseline and passes. Pixels are also only as stable as the font database, which is one per process. cosmic-text's source shows that a font loaded by one test can change the pixels of another test's text even when that text names a bundled family, so visual snapshots run only with a process per test, under nextest, and fail with a fixed error under plain `cargo test`.

## Public API

### Semantic snapshots

```rust
// Full snapshot, stored and reviewed by insta.
assert_semantic_snapshot!(ui.get_by_role(role::Dialog).name("Delete item?"));
assert_semantic_snapshot!("delete-dialog", ui.get_by_role(role::Dialog));
assert_semantic_snapshot!(ui.page(), @r#"
- list "Items":
  - listitem: Water the beans
  - listitem: Sow the leeks
"#);

impl<'h, P: TestProgram, R: RoleKind> Expect<'h, P, R> {
    // Partial template, retried like any assertion.
    pub fn to_match_semantic(self, template: &str) -> icedwright::Result;
}

impl<'h, P: TestProgram, R: RoleKind> Handle<'h, P, R> {
    pub fn semantic_yaml(&mut self, options: &YamlOptions) -> icedwright::Result<String>;
}
```

`YamlOptions` is semantics.md's (`bounds`, `ids`, `depth`, `per_theme`, `refs`); the macro and `to_match_semantic` take it through `.with(options)` when the defaults do not fit.

```rust
#[test]
fn filtering_shows_only_open_items() -> icedwright::Result {
    let mut ui = common::harness()?;
    for item in ["Water the beans", "Sow the leeks"] {
        ui.get_by_test_id(todo::Ids::NewItem).into_role::<role::TextBox>().fill(item)?;
        ui.get_by_test_id(todo::Ids::Add).click()?;
    }
    ui.get_by_role(role::CheckBox).name("Sow the leeks").check()?;
    ui.get_by_role(role::Button).name("Active").click()?;
    expect(ui.get_by_role(role::List)).to_match_semantic(r#"
      - /children: equal
      - listitem:
        - checkbox "Water the beans"
    "#)?;
    Ok(())
}
```

### Visual snapshots

```rust
impl<'h, P: TestProgram, R: RoleKind> Expect<'h, P, R> {
    pub fn to_have_screenshot(self, name: &str) -> icedwright::Result;
    pub fn to_have_screenshot_with(self, name: &str, options: Screenshot) -> icedwright::Result;
}

impl<'h, P: TestProgram, R: RoleKind> Handle<'h, P, R> {
    pub fn screenshot(&mut self, options: &Screenshot) -> icedwright::Result<Frame>;
}

// icedwright-types
#[derive(Debug, Clone, PartialEq)]
pub struct Frame { /* private: rgba, Physical<Size<u32>>, ScaleFactor */ }

impl Frame {
    pub fn new(rgba: Vec<u8>, size: Physical<Size<u32>>, scale: ScaleFactor) -> Result<Frame, FrameError>; // checks the length
    pub fn rgba(&self) -> &[u8];
    pub fn size(&self) -> Physical<Size<u32>>;
    pub fn logical_size(&self) -> Logical<Size<f32>>;
    pub fn scale(&self) -> ScaleFactor;
    pub fn crop(&self, region: Logical<Rect>) -> Result<Frame, FrameError>;
}

// icedwright, with the rest of the snapshot code
pub mod snapshot {
    pub fn encode_png(frame: &Frame, metadata: &PngMetadata) -> Vec<u8>;
    pub fn decode_png(bytes: &[u8]) -> Result<(Frame, PngMetadata), SnapshotError>;
}

// icedwright
#[derive(Debug, Clone)]
#[must_use]
pub struct Screenshot {
    threshold: Ratio,             // 0.1: per-pixel colour distance, as in pixelmatch
    max_diff_pixels: u32,         // 0
    max_diff_ratio: Ratio,        // 0.0
    include_anti_aliased: bool,   // false: anti-aliased pixels do not count as changed
    mask: Vec<Locator<AnyRole>>,  // Screenshot::mask(impl IntoLocator<R>) pushes one
    mask_colour: Color,           // #FF00FF
    caret: Caret,                 // Hide
    scale: Option<ScaleFactor>,   // the run's scale factor when None
    full_frame: bool,             // element screenshots: crop to the element (false) or keep the window (true)
}

impl Default for Screenshot { fn default() -> Self; }   // the values in the comments above

#[derive(Debug, Clone, Copy, Default)]
pub enum Caret { #[default] Hide, Show }
```

`Frame` lives in `icedwright-types`, so the remote client, studio and `icedwright-check` share it without linking the harness. PNG encoding needs an encoder crate, which `icedwright-types` must not depend on, so `encode_png` and `decode_png` live with the snapshot code in `icedwright`, using the `png` crate; the remote client and studio, which need PNG too, call the same functions through `icedwright`'s `snapshot` module or encode with `png` themselves ([remote.md](remote.md), [tooling.md](tooling.md)). Its fields are private so the byte length always matches the size, its size is `Physical` while crops and masks are `Logical`, so a region in the wrong unit does not compile, and it is `PartialEq` but not `Eq`, since `ScaleFactor` wraps an `f32`. `Ratio` is `icedwright-types`' value checked to lie in `0..=1` when built, so a threshold of 10 cannot be written by mistake as a percentage. `Screenshot`'s `Default` is written by hand, because a derived one would give a threshold of 0 and a black mask.

`ui.page()` is the focused window's root ([assertions.md](assertions.md)), so `expect(ui.page())` takes the whole window.

```rust
#[icedwright::test(matrix(
    theme = [ThemeMode::Light, ThemeMode::Dark],
    size = [WindowSize::Desktop, WindowSize::Phone],
    scale = [ScaleFactor::ONE, ScaleFactor::TWO],
))]
fn the_reader_looks_right(ui: &mut Harness<impl TestProgram>) -> icedwright::Result {
    ui.get_by_role(role::Link).name("Garden plan").click()?;
    expect(ui.page()).to_have_screenshot_with(
        "reader",
        Screenshot::new().mask(get_by_test_id(notes::Ids::UpdatedAt)),
    )?;
    expect(ui.get_by_role(role::Toolbar).name("Formatting")).to_have_screenshot("toolbar")?;
    Ok(())
}
```

That test is from `examples/notes/tests/looks.rs`. The axes are enums owned by the test macro ([beyond.md](beyond.md)), with `ScaleFactor` taken from `icedwright-types`; an unknown value is an unresolved path, so it fails the build. The test id is the app's `#[derive(TestId)]` enum. Each matrix entry has its own baseline: `reader@light-desktop-1x.png`, `reader@dark-phone-2x.png` and so on, named from each axis value's `Display`.

## How semantic snapshots work

The YAML format belongs to [semantics.md](semantics.md), which writes it with `icedwright_semantics::yaml::write(tree, root, &YamlOptions)`; this part adds the macro, templates and matching on top. One line per node: the role, the quoted accessible name, states in brackets, and a value or text after a colon.

```yaml
- dialog "Delete item?":
  - heading "Delete item?" [level=2]
  - text: Water the beans will be removed.
  - button "Cancel"
  - button "Delete"
- textbox "New item": Sow the leeks
```

Unnamed generic nodes are left out and their children moved up a level, as Playwright does. iced reports nearly every `row`, `column` and `container` as a container operation, so without this a snapshot would be mostly anonymous containers. Bounds, when `YamlOptions::bounds` is on, are rounded to whole logical pixels, so float noise below a pixel does not churn snapshots.

`assert_semantic_snapshot!` takes a `Handle`, settles the app, waits until the subtree's YAML is the same on two consecutive frames, and hands the string to `insta::assert_snapshot!` inside `insta::with_settings!`, with the locator's printed form as the snapshot description, the expression omitted, and a snapshot suffix from the run matrix. It is a `macro_rules!` wrapper that names insta through `$crate::__private::insta`, so a test crate needs no direct insta dependency. Only matrix dimensions that change what a semantic tree contains go in the suffix: the window size does, since responsive apps show different nodes at different widths, but the theme does not unless `per_theme` is set. If two theme variants of a test produce different YAML for the same name, the second fails with a message suggesting `per_theme`. Review and acceptance use `insta`'s own tools (`cargo insta review`, `INSTA_UPDATE`), and so do inline snapshots. Semantic snapshots do not depend on pixels and work under plain `cargo test`.

`to_match_semantic` parses its template once and then retries like any assertion ([assertions.md](assertions.md)), so it can wait for a list to load. The template grammar is the YAML above plus:

- A name in slashes is a regular expression: `button /Save( all)?/`.
- A state written bare means true (`[disabled]`), with a value it must equal (`[checked=mixed]`, `[expanded=false]`, `[level=2]`). State names come from `icedwright_semantics::yaml::STATE_NAMES`, the table the writer uses, so the two cannot drift.
- `- /children: equal` as the first child entry means that level's children must match exactly, in order, with nothing missing or extra. `- /children: deep-equal` extends that to the whole subtree below.

Matching rules, which follow Playwright's `toMatchAriaSnapshot`:

- A template node matches an actual node when the role is equal, and the name, states and text it lists match. Anything the template leaves out is not checked.
- The top-level entries of a template may match anywhere inside the locator's subtree, in document order.
- Below that, a template node's children must match a subsequence of the actual node's children, in order.
- A quoted name or text after a colon is the whole text after collapsing whitespace, the same rule as a bare `&str` everywhere else; use a regular expression for a partial match.

Subsequence matching is greedy: each template child takes the earliest actual child it matches, including that child's subtree. Whether a template child matches an actual node does not depend on its siblings, so taking the earliest match never rules out one that a later choice would allow, and matching is linear in the size of the subtree for each template level.

The template parser reads YAML with `saphyr` (native Rust), then parses each key with a small `winnow` grammar for the role, name and states. It lives in `icedwright-check`, with the matcher. Parse errors point at the template line and column. On a mismatch, the failure shows the template next to the actual YAML at the same depth, the first entry that failed and why ("expected button \"Delete\", found button \"Delete\" [disabled]: state disabled differs"), and the usual screenshot and trace paths.

## How visual snapshots work

### Rendering

The harness creates the app's renderer through `renderer::Headless::new` with the backend `Some("tiny-skia")` (`iced_core-0.14.0/src/renderer.rs:123`), so `ICED_TEST_BACKEND` does not need to be set. iced's default renderer is a fallback pair that tries wgpu first, and wgpu's `Headless::new` returns `None` for any backend name but `"wgpu"` (`iced_wgpu-0.14.0/src/lib.rs:918`), so the pair falls through to tiny-skia (`iced_renderer-0.14.0/src/fallback.rs:685`). An app whose iced has no tiny-skia feature gets `SnapshotError::NoTinySkia` with the Cargo feature line to add. A render does what `Simulator::snapshot` does, with two differences: `RedrawRequested` carries the virtual instant and not `Instant::now()` (`simulator.rs:204`), and the scale factor is the run's, not a fixed 2.0. That means a `UserInterface::draw` with the theme's `base()` text colour, then `Headless::screenshot(physical_size, scale_factor, base().background_color)` (`iced_tiny_skia-0.14.1/src/lib.rs:453`). Both happen inside `Harness::render_with(window, &RenderOptions)` ([harness.md](harness.md)), which returns a `Frame`; `render(window)` is the same with default options. This part supplies `RenderOptions { theme, scale, caret, outline }` and does everything after the pixels exist.

The diff and the template matcher are pure and live in `icedwright-check`, so the remote client compares screenshots with the same code; `icedwright` re-exports them.

Before comparing, `to_have_screenshot` waits until two consecutive renders are byte-identical, advancing frames in virtual time, as Playwright waits for two identical screenshots. An animation therefore settles before the comparison, and one that never settles fails with "the frame never stopped changing" and the last two frames attached. After that, it compares with the baseline and retries the comparison until the timeout, which covers an app that settles into the right picture after a delay.

### The caret

A focused `text_input` blinks its caret by comparing `focus.now`, which comes from the redraw's instant, with `focus.updated_at`, which comes from the real `Instant::now()` (`iced_widget-0.14.2/src/text_input.rs:515`, `726`, `1336`). Whether the caret is drawn in a given frame therefore depends on real time. `Caret::Hide`, the default, removes the caret of the focused field from every compared snapshot, in two layers:

- It sends `window::Event::Unfocused` with `send_to_widgets` just before drawing and `Focused` just after, so the event reaches widgets and not the app's subscriptions. `text_input` draws neither caret nor selection while the window is unfocused (`text_input.rs:504`), and `text_editor` hides its caret on the same condition (`is_cursor_visible`, `text_editor.rs:556`).
- If the focused node is a text field that is not an inferred iced `text_input` or `text_editor`, such as iced-cube's `rich_text_editor`, whose caret reads `Instant::now()` (`forms/rich_text_editor/widget.rs:43`), the unfocus trick is not known to reach it. icedwright then masks that node's visible bounds as if it were in `mask`, and the report says so. A component that declares the `caret-clock = "probe"` prop, because it reads `icedwright_probe::time::now()`, is left unmasked, since its caret already follows the virtual clock. One that declares `caret-clock = "iced"`, such as iced-cube's `input` and `textarea`, which draw through iced's `text_input` and `text_editor`, gets the unfocus events like an inferred field. Without that, `render_with`, which masks nothing, would draw a caret on the real clock, and an audit's `focus-visible` frames would change from run to run.

The cost is that a selection inside a `text_input` does not show in a snapshot with the caret hidden. The `Focused` sent after the draw also has an effect on what follows: `text_input` and `text_editor` reset `updated_at` and call `shell.request_redraw()` (`text_input.rs:1321` to `1327`, `text_editor.rs:705` to `710`), which is a next-frame redraw. Under harness.md's rules that counts as pending work, is broadcast to `window::frames()` and moves `generation()`, so a `to_have_screenshot` call adds a frame the test would not otherwise have had. It is the same frame on every run, and tooling.md's trace recorder renders the same way in every retention mode, so the run stays deterministic; the trace marks the frame as caused by a snapshot. Failure screenshots taken by `expect` ([assertions.md](assertions.md)) are diagnostic only, are never compared, and render with `Caret::Show` and no events, so they change nothing.

`Caret::Show` keeps the caret in a compared snapshot, and is deterministic only for fields whose caret follows the virtual clock; on any other focused field it fails at once with `SnapshotError::CaretOnRealClock`, on every run, until iced's replaceable clock lands ([upstream.md](upstream.md), `clock`).

### Element screenshots and masks

An element screenshot renders the whole window and crops it with `Frame::crop`, which follows `window::Screenshot::crop` (`iced_core-0.14.0/src/window/screenshot.rs:48`), to the node's visible bounds times the scale factor, rounded outwards to whole physical pixels and clamped to the frame. Rendering the whole window keeps whatever covers the element in the picture, which is what a person would see; `full_frame` keeps the uncropped window with the element outlined instead.

Masks are locators, resolved without strictness, so `get_by_role(role::Text).name(TextMatch::regex(r"^\d+:\d+$"))` masks every clock on screen. Each match's visible bounds are filled with the mask colour in the actual image before it is compared, and the stored baseline is written with the same masks. A mask locator that matches nothing is not an error, since the thing it hides may be optional, but it is listed in the report.

### Comparing

The diff is a port of pixelmatch (ISC licence, about 300 lines, no dependencies) as a pure function in `icedwright-check`:

```rust
pub fn diff(expected: &Frame, actual: &Frame, options: &DiffOptions) -> DiffResult;

pub struct DiffResult {
    pub changed: u32,
    pub anti_aliased: u32,
    pub image: Frame,
}
```

Each pixel pair is compared by its distance in YIQ colour space against `threshold`. A changed pixel that sits on an anti-aliased edge in either image (pixelmatch's detector, after Vysniauskas 2009) counts as anti-aliased instead of changed unless `include_anti_aliased` is set. The comparison passes when `changed` is at most `max_diff_pixels` and `changed / total` is at most `max_diff_ratio`. On `Screenshot`, as in Playwright, a limit left unset allows anything once the other is set, so `max_diff_pixels(50)` alone admits 50 pixels; with neither set no pixel may change. A size mismatch fails before any pixel is compared and reports both sizes, which usually means the window size or scale changed.

iced-cube's gallery today accepts a channel difference of up to 24 and up to 0.2% of pixels changed (`iced-cube/crates/gallery/tests/snapshots.rs`, `CHANNEL_TOLERANCE` and `CHANGED_SHARE`), because renders differed in anti-aliasing between CPUs. Anti-aliasing detection is aimed at exactly that difference, so the defaults start at zero changed pixels; the first milestone measures the same renders on the Linux and Windows runners and sets the defaults from what it finds.

### Baselines, review and failure files

Baselines live next to the test crate in `tests/screenshots/<test binary>/<test name>/<name>@<variant>.png`. Each PNG carries `tEXt` chunks with the icedwright version, the renderer name, the theme, the logical size, the scale factor and the font database's fingerprint (a hash of every loaded face's bytes, in load order). When a comparison fails and the fingerprint differs, the report says so first, because a font change explains every changed glyph at once.

Updating follows `insta`'s conventions, so there is one habit for both kinds of snapshot. A missing or changed image is written as a pending `<name>@<variant>.new.png` beside the baseline and the test fails, except under `ICEDWRIGHT_UPDATE=always`, which writes baselines directly. With `CI` set, nothing is written next to the source; the pending image goes to the failure directory only. `cargo icedwright review` accepts or rejects pending images; [tooling.md](tooling.md) designs it, and it reads the `tEXt` chunks above.

On a failed comparison, icedwright writes three files to `target/icedwright/snapshots-failed/<crate>/<test name>/<name>@<variant>/` (under `ICEDWRIGHT_OUT_DIR` when set): `expected.png`, `actual.png` and `diff.png`. The diff image is the expected image faded to light grey with changed pixels in red, anti-aliased pixels in yellow and masks in the mask colour. All three paths go into the failure message, and the trace keeps the actual image.

## Fonts

`iced_graphics::text::font_system()` is a process-wide `OnceLock<RwLock<FontSystem>>` (`iced_graphics-0.14.0/src/text.rs:116`), created with iced's embedded icon font and, with the `fira-sans` feature, Fira Sans. cosmic-text adds the machine's fonts to the same database when it is built (`cosmic-text-0.15.0/src/font/system.rs:400`) and sets the generic families to Open Sans, Noto Sans Mono and DejaVu Serif (`system.rs:149` to `162`), which a machine may not have. That is why iced-cube's AGENTS.md forbids `Font::DEFAULT` with a changed weight and `Font::MONOSPACE` in anything snapshotted. Every test thread in one process shares this database.

### Whether one test's fonts can change another test's pixels

They can, even for text that names a bundled family. In cosmic-text 0.15.0:

- A glyph the named family lacks is shaped from another face. `shape.rs:203` to `210` records every glyph with id 0 as missing, and `shape.rs:325` to `336` keeps taking the next font from `FontFallbackIter` until none are missing. After the named family, the iterator tries the script and common fallback families and then every other face in the match list (`font/fallback/mod.rs:459` to `472`). The match list is every face in the database with the requested style and stretch (`system.rs:326` to `335`, using `Attrs::matches` at `attrs.rs:323` to `327`), whatever its family. So a character Inter does not cover renders from whichever font another test loaded, or as a missing-glyph box if none did.
- A face of the same family can displace a bundled one. `get_font_matches` puts the result of `fontdb::Database::query` for the requested family, weight and style first (`system.rs:341` to `357`), and the query picks the nearest weight within the family. If another test loads an Inter Light, text asking for weight 300 uses it instead of the bundled Regular.
- Ties fall to load order. The match list is sorted by `FontMatchKey`, which orders by weight difference, weight and then the fontdb id (`system.rs:18` to `23`, sort at `338`), and ids are given out in load order.

So the union of every set the tests request is not enough: which fonts another test loaded first changes glyphs and widths. As review.md rules for that case, visual snapshots need a process per test, and the exported-symbol `fonts!` design is dropped.

### What the harness does

When the first harness in a process boots, `icedwright::fonts::ensure_loaded()` replaces the database's contents, once:

- It removes every face whose `fontdb::Source` is `File` or `SharedFile`, which are exactly the faces loaded from disk (`fontdb-0.23.0/src/lib.rs:864`), through `font_system().write().raw().db_mut().remove_face(id)`. `db_mut` also clears cosmic-text's font-match cache (`system.rs:243` to `246`), so no earlier lookup survives.
- It loads the bundled set with `FontSystem::load_font`, which raises iced's font version so cached paragraphs are rebuilt.
- It points the generic families at bundled faces: sans-serif and serif at Inter, monospace at JetBrains Mono.

After that, what a harness may add depends on how the process was started, which the harness reads once from the environment. nextest sets `NEXTEST=1` and, in its default mode, `NEXTEST_EXECUTION_MODE=process-per-test`, so every test is its own process.

| Runner | Fonts a program may add (`Settings::fonts`, `font::load`) | Visual snapshots |
|---|---|---|
| nextest, process per test | any, loaded by the first harness of the process and by `font::load` as the app runs; a second harness in the same test with a different set fails with `SnapshotError::FontSetChanged` | allowed |
| plain `cargo test`, or nextest in another mode | only fonts whose bytes are already in the bundled set, which load as a no-op; any other fails the harness's `build`, or the step that ran the task, with `SnapshotError::FontsNeedProcessPerTest` | refused with `SnapshotError::NeedsProcessPerTest` |

Under plain `cargo test` the database is therefore exactly the bundled set in every process, so layout, click points and semantic snapshots do not depend on test order, and `#[test]` functions keep working for every app that uses the bundled fonts. An app with its own fonts runs its harness tests under nextest, which runs the same `#[test]` functions. Both errors read the same on every run:

```text
to_have_screenshot("reader") needs a process per test

  The font database is shared by every test in this process, and a font
  loaded by another test can change the glyphs this snapshot draws
  (cosmic-text falls back to any loaded face for missing glyphs).
  Run visual snapshot tests with `cargo nextest run`, which starts a
  process per test. Semantic snapshots and actions work under cargo test.
```

The bundled set, behind the `icedwright` crate's default `bundled-fonts` feature, is Inter in regular, medium, semibold and bold (the faces iced-cube's gallery registers) and JetBrains Mono in regular and bold, all under the SIL Open Font Licence 1.1. `HarnessConfig::<P>::system_fonts(true)` keeps the machine's fonts for an app that cannot work without them, and marks every visual snapshot in that process as unreliable in its report.

A character that no loaded face covers renders as the missing-glyph box on every machine, which is deterministic and shows up in review. The harness also checks each text node's characters against the character maps of the loaded faces, read with `ttf-parser` through `fontdb::Database::with_face_data`, and lists uncovered characters as a warning in the trace, so a missing emoji font is found before someone squints at a box in a PNG.

## The snapshot matrix

Theme, window size and scale factor come from the run matrix declared on `#[icedwright::test(matrix(..))]` ([beyond.md](beyond.md)); the harness applies them ([harness.md](harness.md)) before the test body runs. Snapshots read the current `Variant` and add it to the file name as `@<theme>-<size>-<scale>x`, from each axis value's `Display`, leaving out dimensions the matrix does not vary, so a test with no matrix writes plain `reader.png`. The scale factor is the effective one: the harness's scale times whatever `Program::scale_factor` returns, so an app that scales itself is captured as it would draw on a screen with that density.

Without a matrix, a test renders at 1024 by 768 logical pixels, the iced default window size `Simulator::new` also uses, at `ScaleFactor::ONE` in the app's own theme. Every combination in a matrix needs its own baseline, so two themes, two sizes and two scales mean eight PNGs per screenshot name, and `Screenshot::only(|variant| ..)` restricts a screenshot to the variants worth keeping.

## Edge cases and failure modes

| Situation | What the user sees |
|---|---|
| No baseline | `.new.png` written, test fails with "new snapshot, review with cargo icedwright review"; under `CI`, fails without writing next to the source |
| Size or scale differs from the baseline | fails before diffing, both sizes reported |
| Font fingerprint differs | the report leads with it |
| Frame never settles | "the frame never stopped changing", last two frames written |
| Element has no visible part | the actionability visibility error, as for an action |
| Crop extends past the window | clamped; the report notes the clamp |
| The app's renderer has no tiny-skia | `SnapshotError::NoTinySkia` with the feature to enable |
| A visual snapshot under plain `cargo test` | `SnapshotError::NeedsProcessPerTest` at once, with the message above |
| A program font outside the bundled set under plain `cargo test` | `SnapshotError::FontsNeedProcessPerTest` at `build` or at the `font::load` step |
| Two harnesses in one nextest test with different font sets | `SnapshotError::FontSetChanged` at the second `build` |
| `Caret::Show` with a focused field whose caret reads the real clock | `SnapshotError::CaretOnRealClock` naming the widget, at once |
| `Caret::Hide` with a focused field the unfocus trick may not reach | the field is masked, and the report names it |
| Two theme variants give different semantic YAML for one name | failure suggesting `per_theme` |
| Template parse error | `SnapshotError::Template` with line, column and the offending text |

## Tests

Unit tests in `icedwright-types`: `Frame::new` rejects a wrong byte length; `crop` rounds fractional logical bounds outwards at scale 1.25 and clamps at the edge.

Unit tests in `icedwright`: `encode_png` then `decode_png` gives back an equal `Frame` and the same `tEXt` metadata.

Unit tests in `icedwright-check`, with no renderer:

- Template parser: every state form, regex names, quoted names with escapes, `/children` directives, and parse errors with positions.
- Matcher: partial children, order violations, matches deep below the top level, `/children: equal` with an extra node, `deep-equal`, regex names and text, `None` states in the actual tree, and a property test (with `proptest`, seeded from the test name) that a template made by deleting nodes from a tree's own YAML always matches that tree.
- Diff: identical frames, one changed pixel, a pixel at the threshold, an anti-aliased edge counted and not counted, ratio limits, a size mismatch, and the diff image's colours; masks applied in cropped coordinates.

Compile-fail tests in `icedwright/tests/compile_fail/` with their committed `.stderr`, run by the crate's `compile_fail` target ([testing.md](testing.md)):

- `crop_with_physical.rs`: `frame.crop(Physical(rect))` does not compile.
- `frame_fields_private.rs`: building a `Frame` with a struct literal does not compile.
- `matrix_unknown_axis_value.rs`: `size = [WindowSize::Tablett]` and `scale = [2.0]` in a matrix do not compile.
- `unused_screenshot.rs`, under `#![deny(unused_must_use)]`: a `Screenshot` builder or a `to_have_screenshot` result dropped without `?` is an error.
- `semantic_snapshot_of_locator.rs`: `assert_semantic_snapshot!` with a pure `Locator` instead of a `Handle` does not compile.
- `snapshot_without_insta_dep.rs`: `assert_semantic_snapshot!` in a crate that depends only on `icedwright` compiles (a pass case).

Unit tests in `icedwright`:

- Naming: variants in file names, dimensions not varied left out, PNG `tEXt` chunks written and read back.
- Fonts: after `ensure_loaded`, no face has a file source, the generic families resolve to Inter and JetBrains Mono, and a second call is a no-op; with the runner read as plain `cargo test`, a program font in the bundled set loads as a no-op, one outside it fails with `FontsNeedProcessPerTest`, and `to_have_screenshot` fails with `NeedsProcessPerTest`; with the runner read as nextest process-per-test, the program font loads and a second harness with another set fails with `FontSetChanged`. The runner is injected through the constructor, not read from the real environment, so these tests run under either runner.
- The evidence above, pinned: in a child process, a string with a character Inter lacks, shaped once with only the bundled set and once after loading a font that has it, gives different glyph runs; and a weight-300 Inter request shaped before and after loading an Inter Light gives different face ids. If a cosmic-text update makes either case equal, the test fails and this section is revisited.
- Caret: with `Caret::Hide`, a focused inferred `text_input` gets the unfocus events and no mask, a focused iced-cube `rich_text_editor` without `caret-clock` is masked, and one with it is not; `Caret::Show` on an inferred `text_input` fails; the extra frame after a `Caret::Hide` snapshot is the same in twenty runs.

End-to-end tests, each against an app from [testing.md](testing.md), with the milestone of the latest feature each uses in brackets (testing.md's table is the single list of these tags). They all run under nextest; the plain `cargo test` run is `cargo test --workspace --lib --doc`, which reaches no visual snapshot, and the `cargo test` refusals are covered by the unit tests above with the runner injected.

- `todo` [Visual snapshots and the matrix]: `to_match_semantic` with `/children: equal` after ticking "Show completed" off and filtering, and the side-by-side failure when an item is missing; `assert_semantic_snapshot!` of `get_by_test_id(Ids::TodoList)`.
- `notes` [Visual snapshots and the matrix]: a matrix test takes a full-window and a toolbar screenshot in every variant and a semantic snapshot per size; a second run in a new process matches the first byte for byte; with `Caret::Hide` and a focused editor, ten consecutive runs give identical frames.
- `motion` [Visual snapshots and the matrix]: mask the clock text and take element screenshots of single cards; a test that changes the theme's accent colour in a child process checks that the failure writes all three images under `target/icedwright/snapshots-failed/` and names them in the message.
- `cube` [Visual snapshots and the matrix]: an iced-cube `rich_text_editor` focused under `Caret::Hide` is masked and named in the report.
- Cross-machine determinism [Visual snapshots and the matrix]: CI renders the `notes` matrix on the Linux and Windows self-hosted runners under nextest and compares the PNGs against the same baselines ([ci-release.md](ci-release.md)). This is the test that sets the diff defaults.

## Docs

- Guide "Snapshots": semantic snapshots with `insta`, partial templates, visual snapshots, masks, the caret, the matrix, fonts and why visual snapshots need nextest, with samples included from the `notes` and `todo` tests.
- Reference "Snapshots": every type above, and the template grammar with its state names, written by `cargo xtask gen-docs` from `STATE_NAMES` and checked for freshness.
- Reference "Environment variables": `ICEDWRIGHT_UPDATE`, `ICEDWRIGHT_OUT_DIR`, `ICEDWRIGHT_SCREENSHOTS`, and the nextest variables the harness reads.

## Interfaces

Assumed from other parts:

- README crate table: `icedwright-types` holds `Frame`, `FrameError`, `Ratio`, `Logical`, `Physical`, `ScaleFactor` and the geometry types; `icedwright-check` holds `diff` and the template parser and matcher.
- [semantics.md](semantics.md): `yaml::write(&SemanticTree, NodeId, &YamlOptions)` with `YamlOptions { bounds, ids, depth, per_theme, refs }` and `STATE_NAMES`; `Node::visible_bounds`, `States::focused`, `kind` and `props` (for the `caret-clock` prop); `text_content`.
- [harness.md](harness.md): `TestProgram`; `Handle<'h, P, R: RoleKind = AnyRole>`; `render(window) -> Frame` and `render_with(window, &RenderOptions)` at the virtual clock; `send_to_widgets(window, &[Event])`; next-frame redraws counted as pending and real-clock ones not; `variant(&self) -> &Variant`; a call to `icedwright::fonts::ensure_loaded()` before the first harness boots; the runner, injected through `HarnessConfig<P>` and read once from `NEXTEST` and `NEXTEST_EXECUTION_MODE` by default; checks of `Settings::fonts` and `font::load` against the rules above; `HarnessConfig::<P>::system_fonts`.
- [assertions.md](assertions.md): `expect`, `Expect<'h, P, R>`, `ui.page()`, retrying, and the failure report sections, which this part fills with diff paths and template diffs.
- [locators.md](locators.md): `Locator<R>`, `IntoLocator<R>`, `TextMatch::regex`, non-strict resolution for masks.
- [tooling.md](tooling.md): `cargo icedwright review`, which reads the pending images and their `tEXt` chunks; traces keep the actual image of a failed comparison and mark snapshot-caused frames; the recorder renders the same in every retention mode.
- [beyond.md](beyond.md): the `matrix(theme, size, scale)` attribute with enum axes, `ScaleFactor` from `icedwright-types`, the `Display` of each value used in file names, and the `Variant` it produces.
- [ci-release.md](ci-release.md): the visual tests and the cross-runner render comparison run under nextest.

Provided to others: `Frame`, `RenderOptions`, `diff`, `DiffOptions`, `DiffResult`, `Screenshot`, `Caret`, `SnapshotError`, `assert_semantic_snapshot!`, the template parser and matcher (`Template::parse`, `Template::matches(&SemanticTree, NodeId) -> MatchReport`), which the MCP server and the inspector reuse, and `icedwright::fonts::ensure_loaded()`. Studio shows PNG frames and lays out no text from traces, so it does not call `ensure_loaded`.

## Open questions

- Default scale factor 1.0 or 2.0? `iced_test` uses 2.0. Recommended: 1.0, because baselines are a quarter of the size and most layout bugs show at either scale; projects that care about crisp text add `ScaleFactor::TWO` to their matrix.
- Default thresholds: are zero changed pixels with anti-aliasing excluded enough across CPUs? Recommended: start there and let the cross-runner job decide; fall back to iced-cube's 0.2% only with measurements showing it is needed.
- Should `ICEDWRIGHT_UPDATE` rewrite `to_match_semantic` templates in the source, as Playwright's `--update-snapshots` does? Recommended: not in the first release. Print the actual YAML ready to paste, and point people who want rewriting at `assert_semantic_snapshot!` with an inline `@` snapshot, which `cargo insta` already rewrites.
- Can OFL fonts ship inside an MIT OR Apache-2.0 crate? The OFL allows bundling with software. Recommended: yes, with the font licence files in the crate and the `license` field set to `MIT OR Apache-2.0 AND OFL-1.1`; check crates.io's packaging rules before the first release.
- Should apps with their own fonts be able to run harness tests under plain `cargo test` by declaring the fonts up front? Recommended: no. Any declaration shared by a process brings back the question of whose fonts load first; nextest is the one mechanism that removes it, and it runs the same tests.

## As built

The pure half lives in `icedwright-check`'s `snapshot` and `template` modules; the harness half is `icedwright::snapshot`. Where the code departs from the sections above:

- `diff(expected, actual, &DiffOptions) -> Result<DiffResult, DiffError>`. A size or scale mismatch is `DiffError::SizeMismatch` with both sizes and scales, an error value rather than a field, so nobody can read a pixel count from frames that were never compared. `DiffOptions` holds `threshold`, `include_anti_aliased`, `max_diff_pixels`, `max_diff_ratio`, the `PixelMask` and the mask colour; `DiffResult` adds `masked`, `total` and `passed`. The ratio limit is compared in `f32`, the precision `Ratio` holds, so a limit of 0.01 admits exactly 1 pixel in 100.
- Masks are `mask(frame, &[Logical<Rect>], origin, colour) -> Masked { frame, mask, missed }`. Regions are in window coordinates and `origin` is the frame's corner in window physical pixels, so the same regions work on a whole window and on a crop. `missed` lists regions that covered no pixel, for the report. Pixels are colours of the new `Rgba` type, which the audits share.
- `crop_to_node(frame, node) -> Result<Crop, CropError>` returns the crop with its `origin` and a `clamped` flag for the report, and `CropError::NotVisible` for a node with no visible part.
- The template parser is a hand-written line parser, not `saphyr` with `winnow`. The line grammar is the one `yaml::read` uses, so anything the writer prints parses. `yaml::write` now always produces valid YAML (semantics.md's As built says how), and both readers first call `yaml::normalise`, which folds the quoted and explicit-key forms back into one line per entry.
- The matcher writes the subject with `yaml::write`, reads it back with `yaml::read` and matches against that, so it sees exactly what a snapshot shows. `Template::matches(&SemanticTree, NodeId) -> MatchReport { mismatch, template, actual }`; a `Mismatch` gives the template line, the entry, the nearest actual line, a `Reason` (missing, role, name, state, attribute, text, out of order, extra) and the actual YAML of the level it was looked for in.
- Top-level entries match the subject itself or anything below it, each strictly later in document order than the previous match, so a later entry may sit inside an earlier one's subtree. With `/children: equal` or `deep-equal` first at the top, the subject's own children are compared, as in the `todo` example.
- Additions to the grammar: `/children: contain` to turn exact matching off below a `deep-equal`, `- /value: ..` as a first child (the writer's form for a node with a value and children), and the attributes `level`, `position`, `set-size`, `description`, `placeholder`, `tooltip`, `prop:name`, `value`, `min`, `max` and `step`. Text after a colon on a node that is not text matches its text value, or else the text of the text nodes below it.

The harness half, in `icedwright::snapshot`:

- `expect` belongs to another part, so the snapshot calls are on `Handle` and `Harness` for `Expect` to delegate to: `Handle::to_match_image(name, &Screenshot)`, `Handle::screenshot(&Screenshot) -> Frame`, `Harness::to_match_image(name, &Screenshot)` for a whole window (the focused one, or `Screenshot::window(id)`), `Harness::capture(&Screenshot) -> Frame` (the name `screenshot` is taken on `Harness` by the crate-private `window::screenshot` answer), `Handle::semantic_yaml`, `Handle::stable_semantic_yaml`, `Handle::to_match_semantic(template)` and `to_match_semantic_with(template, &SemanticOptions)`. Options are taken by reference, so one `Screenshot` serves several calls.
- `Screenshot::scale(ScaleFactor)` replaces the system scale factor for that snapshot only. The interface keeps its layout and is rasterised at more or fewer pixels (`RenderOptions::scale`), so no `Rescaled` reaches the app and its messages are untouched; the effective factor is the given one times `Program::scale_factor`, and the snapshot is named with that scale in place of the variant's (`board@2x.png`). A 2x render of a 1x window is pixel-identical to a 2x window, which the end-to-end test checks. It gains `clip(Logical<Rect>)` for window screenshots, `window(id)`, `timeout(..)`, and `only(fn(&Variant) -> bool)` as a plain function pointer so the options stay `Clone` and `Debug`. `full_frame` outlines the element one physical pixel wide in the mask colour.
- `encode_png` returns `Result<Vec<u8>, SnapshotError>`, since the encoder can refuse a `tEXt` chunk. `PngMetadata` is a sorted map with named keys (`icedwright-version`, `renderer`, `theme`, `logical-size`, `scale-factor`, `fonts`, `variant`); the scale factor is always written, so decoding gives back an equal `Frame`.
- `RenderOptions { caret, scale }`; theme comes from the harness configuration and `outline` from `Screenshot::full_frame`. `Harness::render` now delivers a `RedrawRequested` at the virtual instant before drawing, as `Simulator::snapshot` does, because `button` and `text_input` pick their status on a redraw and draw as disabled without one; messages from that redraw are dropped, so rendering never changes the app.
- Pending files follow tooling.md, not the `.new.png` beside the baseline described above: nothing is written next to the source unless `ICEDWRIGHT_UPDATE=always` (refused under `CI`), and a failed or new comparison writes `actual.png`, `expected.png`, `diff.png` and `pending.json` under `<out>/snapshots-failed/<crate>/<module path>/<test>/<name>@<variant>/`. `icedwright::snapshot::review` is the library side of `cargo icedwright review`: `pending(&dyn PendingStore, filter)`, `accept` (refused under `CI` or when the baseline's FNV-1a hash differs from the one in `pending.json`), `reject`, `pending_insta(root)` for the `.snap.new` reminder, and `FsPendingStore`. The CLI is not written yet.
- Baselines are `tests/screenshots/<test binary>/<module path>/<test>/<name>[@variant].png`, the test path from libtest's thread name and the binary name from the executable without cargo's hash. A snapshot name is letters, digits, `-`, `_` and `.`.
- The comparison retries until the timeout only while the app is still doing something: a wait that finds the app idle ends it, since nothing could change the picture.
- `Variant` holds an optional `matrix::Theme`, `matrix::Size` and `ScaleFactor` (the testing part's axis types), printed `dark-phone-2x`. It reaches the harness through `HarnessConfig::variant(..)`, which also sets the system theme, size and scale; the test macro is expected to call it, and `Harness::variant()` reads it back. The check that two theme variants of one semantic snapshot agree (`snapshot::themes`) runs when the run varies the theme and `per_theme` is off. Within one test, a second harness whose YAML for the same snapshot differs in another theme fails at once with `SnapshotError::ThemesDisagree`, which suggests `per_theme(true)`. Across tests, such as a matrix's combinations, the outcome must not depend on which process runs first, so each snapshot only records its YAML under `<out>/semantic-themes/<crate>/<test path without the theme>/<name>[@suffix]/<theme>.yaml`, and `themes::disagreements(out_dir)` compares the records after the run; wiring it into `cargo icedwright` belongs to the CLI and is not done. The name is the macro's literal, or the locator when there is none.
- `assert_semantic_snapshot!` names insta through `$crate::snapshot::__private::insta`, uses `?` so it belongs in a test returning `icedwright::Result`, and takes options as `assert_semantic_snapshot!(handle, &options)` instead of `.with(options)`.
- Fonts: `ensure_loaded` replaces cosmic-text's `FontSystem` with one built from iced's built-in faces and the bundled set, with a fixed `en-US` locale, so face ids, fallback order and the monospace list are the same on every machine; cursive and fantasy resolve to Inter as well. `fonts::fingerprint()` is FNV-1a over every face's bytes. The bundled set is Inter 4.1 and JetBrains Mono 2.304, behind the default `bundled-fonts` feature. `fonts::FontMode` is `Bundled` or `System`, chosen by the first harness of the process: `HarnessConfig::system_fonts(true)` keeps the machine's fonts and adds the bundled set, and is refused under a shared process with `SystemFontsNeedProcessPerTest`, since otherwise which test booted first would decide every other test's fonts; a later harness in the same process asking for the other mode fails with `FontModeChanged`. Without the feature every harness is in `System` mode. In `System` mode each visual snapshot's report carries an "unreliable" note and its PNG a `font-source: system` chunk. The uncovered-character check reads every name, text value, placeholder, tooltip and description in the window's tree when a visual snapshot is taken, tests each character against the cmaps of the loaded faces with `ttf-parser`, and records `DiagnosticKind::UncoveredGlyphs` once per window and set of characters, plus a note in the snapshot's report; it is a harness diagnostic rather than a trace member, since the trace does not store diagnostics. The pinned cosmic-text evidence test is not built.
- A frame that never settles stops after 120 frames and writes `previous.png` and `last.png`; a subtree's YAML that never settles gives `NeverStableYaml`.
- The fixed refusal is checked by unit tests with the runner injected (`Runner::from_vars`); the end-to-end tests in `crates/icedwright/tests/snapshots.rs` run under nextest against baselines drawn on Linux with tiny-skia, including a scale factor of two and the dark theme.
