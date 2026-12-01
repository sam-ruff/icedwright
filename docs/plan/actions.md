# Actions

An action resolves its locator against a fresh semantic tree, waits in virtual time until the widget can take the input, scrolls it into view, and then sends iced the same events a person would: a click on a button is a `CursorMoved` to a point the harness has hit-tested, a `ButtonPressed` and a `ButtonReleased`, each delivered through `UserInterface::update`. Most of Playwright's actionability checks can be decided exactly in iced 0.14. Two cannot for unannotated widgets: whether a widget is enabled, and whether a scrim inside a `stack` covers it, because `opaque` reports nothing to operations. iced counts clicks and times tooltip delays with the real clock (`iced_core-0.14.0/src/mouse/click.rs:48`, `iced_widget-0.14.2/src/tooltip.rs:223`), and no test outcome may depend on real time. So icedwright keeps every pair of presses at least 6 px apart in every frame iced compares them in, refuses multi-clicks on widgets that count through `mouse::Click::new`, and never leaves the pointer resting on a tooltip with a delay. Each of those refusals is an error at once and is never retried into a pass.

## Public API

Actions are methods on `Handle<'h, P, R: RoleKind = AnyRole>`, the locator bound to `&mut Harness<P>` that the harness's `get_by_*` methods and `ui.locate(..)` return ([harness.md](harness.md), with `P: TestProgram`). `R` is a role type from `icedwright-types` ([semantics.md](semantics.md)): `get_by_role(role::CheckBox)` gives a `Handle<'h, P, role::CheckBox>`, and queries that cannot know the role (`get_by_text`, `get_by_test_id`) give `Handle<'h, P, AnyRole>`, narrowed with `.into_role::<role::CheckBox>()`, which exists only on `AnyRole` handles and is checked when the handle resolves ([locators.md](locators.md)). Scoping methods (`get_by_*`, `filter`, `nth`, `first`, `last`, `name` and the other refinements) take `self` and return a `Handle`. Actions take `&mut self`, so one handle can be clicked twice. A pure `Locator<R>` is the reusable form, bound again with `ui.locate(&locator)`. Every action is synchronous, blocks on the harness's runtime, returns `icedwright::Result<ActionReport>`, and is `#[track_caller]` so the trace records the test line ([tooling.md](tooling.md)). `Handle` and `ActionReport` are `#[must_use]` types, so a handle built and never acted on, or a result dropped without `?`, is a warning, and the workspace denies warnings.

All actions sit in one generic impl. Actions that only make sense for some roles carry a method-level `where` clause naming a capability from semantics.md's capability table, so calling `check()` on a button is error E0277 on `Checkable`, which prints that trait's `#[diagnostic::on_unimplemented]` message. The capability traits are sealed.

```rust
impl<'h, P: TestProgram, R: RoleKind> Handle<'h, P, R> {
    // every role
    pub fn click(&mut self) -> icedwright::Result<ActionReport>;
    pub fn click_with(&mut self, options: Click) -> icedwright::Result<ActionReport>;
    pub fn dblclick(&mut self) -> icedwright::Result<ActionReport>;
    pub fn triple_click(&mut self) -> icedwright::Result<ActionReport>;
    pub fn right_click(&mut self) -> icedwright::Result<ActionReport>;
    pub fn hover(&mut self) -> icedwright::Result<ActionReport>;
    pub fn hover_with(&mut self, options: Hover) -> icedwright::Result<ActionReport>;
    pub fn focus(&mut self) -> icedwright::Result<ActionReport>;
    pub fn press(&mut self, chord: Chord) -> icedwright::Result<ActionReport>;
    pub fn drag_to<A: RoleKind>(&mut self, target: impl IntoLocator<A>) -> icedwright::Result<ActionReport>;
    pub fn drag_with<A: RoleKind>(&mut self, target: impl IntoLocator<A>, options: Drag)
        -> icedwright::Result<ActionReport>;
    pub fn scroll(&mut self, delta: Logical<Vector>) -> icedwright::Result<ActionReport>;
    pub fn scroll_into_view(&mut self) -> icedwright::Result<ActionReport>;
    pub fn select_text(&mut self) -> icedwright::Result<ActionReport>;
    pub fn select_text_range(&mut self, range: impl RangeBounds<usize>) -> icedwright::Result<ActionReport>;

    // gated by semantics.md's capability table
    pub fn check(&mut self) -> icedwright::Result<ActionReport> where R: Checkable;
    pub fn uncheck(&mut self) -> icedwright::Result<ActionReport> where R: Checkable;
    pub fn set_checked(&mut self, checked: bool) -> icedwright::Result<ActionReport> where R: Checkable;
    pub fn press_toggle(&mut self, pressed: bool) -> icedwright::Result<ActionReport> where R: Pressable;
    pub fn expand(&mut self) -> icedwright::Result<ActionReport> where R: Expandable;
    pub fn collapse(&mut self) -> icedwright::Result<ActionReport> where R: Expandable;
    pub fn fill(&mut self, text: &str) -> icedwright::Result<ActionReport> where R: Editable;
    pub fn clear(&mut self) -> icedwright::Result<ActionReport> where R: Editable;
    pub fn press_sequentially(&mut self, text: &str) -> icedwright::Result<ActionReport> where R: Editable;
    pub fn press_sequentially_with(&mut self, text: &str, options: Type)
        -> icedwright::Result<ActionReport> where R: Editable;
    pub fn select_option(&mut self, option: impl Into<OptionMatch>)
        -> icedwright::Result<ActionReport> where R: Selectable;
    pub fn select(&mut self) -> icedwright::Result<ActionReport> where R: SelectableItem;
    pub fn set_value(&mut self, value: f64) -> icedwright::Result<ActionReport> where R: RangeValue;
}
```

| Method | Capability | What it does |
|---|---|---|
| `check`, `uncheck`, `set_checked` | `Checkable` | clicks if `checked` differs, then waits until it reads the wanted state; a `CheckBox` or `RadioButton` more than twice as wide as tall is clicked on its box at the leading edge (still moved by click separation), since iced draws the box there and its label beside it |
| `press_toggle` | `Pressable` | clicks a toggle button if `pressed` differs, then waits for it |
| `expand`, `collapse` | `Expandable` | clicks if `expanded` differs (for a `TreeItem` with a disclosure node, the disclosure), then waits |
| `fill`, `clear`, `press_sequentially` | `Editable` | text entry, below |
| `select_option` | `Selectable` | opens a combo box, list box or tab list and picks an option |
| `select` | `SelectableItem` | clicks an option, tab, row or list item if `selected` is not `Some(true)`, then waits |
| `set_value` | `RangeValue` | moves a slider or spin button to a value, below |

Which roles have which capability is semantics.md's table and nothing here repeats it. `press_toggle` is not called `press` because `press` takes a chord on every role.

`press_sequentially` is Playwright's name for typing key by key into an element; the page-level keyboard keeps `type_text`. Options are `#[must_use]` builders that take `self` and return `Self`, with `Default` written by hand so it gives the documented defaults.

```rust
#[derive(Debug, Clone)]
#[must_use]
pub struct Click {
    button: mouse::Button,              // Left
    count: ClickCount,                  // Single; dblclick is Double, triple_click is Triple
    position: Option<Logical<Point>>,   // relative to the node's top-left; default is the centre of its visible part
    modifiers: Modifiers,               // held for the whole click, sent as ModifiersChanged
    force: bool,                        // skip actionability checks, keep the scroll
    trial: bool,                        // run the checks and the scroll, send no input
    no_wait_after: bool,                // return before the app settles
    timeout: Option<VirtualDuration>,   // default from HarnessConfig, 5 s
    steps: NonZeroU16,                  // CursorMoved events on the way to the point, default 1
}

impl Default for Click { fn default() -> Self; }   // Left, Single, centre, 1 step

pub enum ClickCount { Single, Double, Triple }

impl Click {
    pub fn new() -> Self;
    pub fn button(self, button: mouse::Button) -> Self;
    pub fn count(self, count: ClickCount) -> Self;
    pub fn position(self, at: impl Into<Logical<Point>>) -> Self;
    pub fn modifiers(self, modifiers: Modifiers) -> Self;
    pub fn hold(self, held: Chord) -> Self;          // chord!(Shift) or chord!(ControlOrMeta + Shift)
    pub fn force(self) -> Self;
    pub fn trial(self) -> Self;
    pub fn no_wait_after(self) -> Self;
    pub fn timeout(self, timeout: impl Into<VirtualDuration>) -> Self;
    pub fn steps(self, steps: NonZeroU16) -> Self;
}
```

`ClickCount` is an enum, so a count of zero or four cannot be written. `Logical<T>`, `Physical<T>` and `ScaleFactor` are `icedwright-types`' unit newtypes. iced's own layout `Point` is logical, so `From<iced_core::Point> for Logical<Point>` exists; it lives in `icedwright-types` behind its optional `iced` feature, where both sides of every iced conversion are local enough to be ordinary `From` impls. Nothing converts a `Physical` value into a position. `VirtualInstant` and `VirtualDuration` are `icedwright-types`' time types: `VirtualDuration` converts from `std::time::Duration`, since a span has no clock domain, and `VirtualInstant` has no conversion from `std::time::Instant`, which is where a mix-up would matter. `Hover`, `Drag` (source and target positions, `steps`, default 5) and `Type` (virtual delay between keys, keyboard layout override) follow the same pattern. `OptionMatch` is built from a `&str` (accessible name, whole text), `OptionMatch::index(n)` or `OptionMatch::value(v)` for annotated options.

Page-level devices sit on the harness for input that is not aimed at one widget:

```rust
impl<P: TestProgram> Harness<P> {
    pub fn mouse(&mut self) -> Mouse<'_, P>;
    pub fn keyboard(&mut self) -> Keyboard<'_, P>;
    pub fn ime(&mut self) -> Ime<'_, P>;
}

impl<P: TestProgram> Mouse<'_, P> {
    pub fn move_to(&mut self, to: Logical<Point>, steps: NonZeroU16) -> icedwright::Result;
    pub fn down(&mut self, button: mouse::Button) -> icedwright::Result;
    pub fn up(&mut self, button: mouse::Button) -> icedwright::Result;
    pub fn click(&mut self, at: Logical<Point>, options: MouseClick) -> icedwright::Result; // button, count, modifiers only
    pub fn wheel(&mut self, delta: Logical<Vector>) -> icedwright::Result;
    pub fn leave(&mut self) -> icedwright::Result;                     // CursorLeft
    pub fn position(&self) -> Option<Logical<Point>>;
}

impl<P: TestProgram> Keyboard<'_, P> {
    pub fn press(&mut self, chord: Chord) -> icedwright::Result;
    pub fn down(&mut self, key: Keystroke) -> icedwright::Result;    // keystroke!(Shift), keystroke!(K)
    pub fn up(&mut self, key: Keystroke) -> icedwright::Result;
    pub fn type_text(&mut self, text: &str) -> icedwright::Result;
    pub fn insert_text(&mut self, text: &str) -> icedwright::Result; // one IME commit, no key events
    pub fn layout(&mut self, layout: KeyboardLayout);
    pub fn held(&self) -> Modifiers;
}

impl<P: TestProgram> Ime<'_, P> {
    pub fn open(&mut self) -> icedwright::Result;
    pub fn preedit(&mut self, text: &str, cursor: Option<Range<usize>>) -> icedwright::Result;
    pub fn commit(&mut self, text: &str) -> icedwright::Result;
    pub fn close(&mut self) -> icedwright::Result;
    pub fn compose(&mut self, steps: &[&str], result: &str) -> icedwright::Result;
    pub fn requested(&self) -> Option<InputMethodRequest>; // what the UI last asked the IME for
}
```

`Mouse::down` and `Mouse::click` apply the click rules below to whatever is under the point, as presses with a fixed position, so a raw press cannot bypass them; so does the tooltip rule.

`ActionReport` says what happened, for the trace and for tests that care: the point used, any nudge applied to it, the scrolls performed, the event statuses iced returned, the messages the action produced, any `CursorLeft` the tooltip rule sent, and warnings (for example "nothing captured the click"). Most tests ignore it.

```rust
#[test]
fn completing_and_deleting_an_item() -> icedwright::Result {
    let mut ui = common::harness()?;
    ui.get_by_placeholder("What needs doing?")
        .into_role::<role::TextBox>()
        .fill("Water the beans")?;
    ui.keyboard().press(chord!(Enter))?;

    let row = ui.get_by_role(role::ListItem).filter(has_text("Water the beans"));
    row.get_by_role(role::CheckBox).check()?;
    expect(ui.get_by_role(role::CheckBox).name("Water the beans")).to_be_checked()?;

    ui.get_by_role(role::ListItem)
        .filter(has_text("Water the beans"))
        .get_by_role(role::Button)
        .name("Delete")
        .click()?;
    expect(ui.get_by_text("Water the beans")).to_be_hidden()?;
    Ok(())
}
```

`common::harness()` is the helper in each example's `tests/common/mod.rs`, built on the app's one entry point, here `todo::program(..)` ([testing.md](testing.md)).

### Pure parts

Actionability, click placement and event generation are pure functions over a tree. They live in `icedwright-check`, which depends on `icedwright-types`, `icedwright-semantics` and `icedwright-locator`, so the remote client ([remote.md](remote.md)) and exploration ([beyond.md](beyond.md)) reuse them without linking the harness. `icedwright` re-exports them. The chord grammar and `Chord` itself live lower, in `icedwright-types`, because the macro crate needs them at expansion time.

```rust
// icedwright-check
pub mod actionability {
    pub fn check(tree: &SemanticTree, node: &NodePath, previous: &SemanticTree, action: ActionKind)
        -> Result<Logical<Point>, NotActionable>;
    pub fn obscured_by(tree: &SemanticTree, node: &NodePath, at: Logical<Point>) -> Cover;

    pub enum Cover {
        Clear,
        Covered(NodePath),                          // exact: an overlay, or an annotated scrim or layer
        PossiblyCovered { subtree: NodePath },      // an inferred target under an overlapping later sibling
    }
}

pub mod input {
    #[must_use]
    pub enum Gesture {
        Move { to: Logical<Point>, steps: NonZeroU16 },
        Click { at: Logical<Point>, button: mouse::Button, count: ClickCount, modifiers: Modifiers },
        Drag { from: Logical<Point>, to: Logical<Point>, steps: NonZeroU16, modifiers: Modifiers },
        Wheel { at: Logical<Point>, delta: Logical<Vector> },
        Leave,
        Chord(Chord),
        Type { text: String, layout: KeyboardLayout },
        Commit(String),
    }

    pub fn gesture_events(gesture: &Gesture, from: Option<Logical<Point>>) -> Vec<Vec<iced_core::Event>>;
    pub struct KeyboardLayout { /* tables below */ }
}

pub mod clicks {
    pub struct PressHistory { /* every earlier press per button: window point, content points, offsets from containing nodes */ }
    pub fn place_press(history: &PressHistory, tree: &SemanticTree, node: &NodePath,
        button: mouse::Button, wanted: Logical<Point>, position_fixed: bool)
        -> Result<Logical<Point>, ClickRefused>;
    pub fn multi_click_allowed(tree: &SemanticTree, node: &NodePath) -> Result<(), ClickRefused>;
}

// icedwright-types
pub mod input {
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub struct Chord { /* ModifierSet, Keystroke */ }      // Display and FromStr round-trip
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
    pub struct ModifierSet { /* shift, ctrl, alt, logo, control_or_meta */ }
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub enum Keystroke { Named(NamedKey), Code(KeyCode), Character(char) }
    impl FromStr for Chord { type Err = ChordError; }
    impl FromStr for Keystroke { type Err = ChordError; }
}
```

`check` covers every check below that can be read from two consecutive trees. `gesture_events` returns events grouped by frame: each inner `Vec` is one `UserInterface::update` batch, and the harness renders a frame between batches. The recorder's `Gesture` ([tooling.md](tooling.md)) is this type. `obscured_by` returns `Cover` rather than an `Option` so exploration can tell an exact cover from a possible one. `Chord` cannot hold iced's `Modifiers` or `keyboard::Key`, because `icedwright-types` compiles without iced, so it has its own `ModifierSet`, `NamedKey` and `KeyCode`, which mirror iced's `Modifiers`, `keyboard::key::Named` and `Code` one to one. The `From` conversions to iced's types sit in `icedwright-types` behind its `iced` feature, and `icedwright-check`, which enables it, builds iced events from a `Chord` with them. `ControlOrMeta` stays symbolic in `ModifierSet` and becomes `Modifiers::COMMAND` only at that conversion, so a chord parsed on one platform prints the same everywhere. Every error type is a `thiserror` enum, `#[non_exhaustive]`, and the check crate's are folded into its `CheckError`, which `icedwright::Error` takes with `From`.

## Actionability

Before sending input, an action polls these checks until they all pass or the timeout runs out. A failing check does not fail the action straight away: the harness waits with `advance_until` ([harness.md](harness.md)) and re-resolves the locator on each settled frame, because a widget that is covered now may be uncovered once a toast animates away. `force` skips every check except attached; `trial` runs them and stops before input. Refusals are different: `ClickWouldMerge`, `RealClockClickCount` and `RealClockTooltip` describe the test, not the app's state, so they are returned at once and never polled.

| Check | Means | How icedwright decides it in iced 0.14 | Exact? |
|---|---|---|---|
| Attached | the locator resolves to exactly one node in the current tree | `icedwright_locator::resolve` on `Harness::tree()`; a `ResolveError`, including `RoleMismatch` for a wrong `into_role`, is passed through unchanged inside the timeout error | yes |
| Visible | the node has a non-empty visible part and is not `hidden` | `Node::visible_bounds` and `States::hidden` from [semantics.md](semantics.md); an `offscreen` node is scrolled into view first | yes for geometry; a widget drawn fully transparent counts as visible, since iced has no opacity property to read |
| Stable | the bounds did not change between two consecutive frames | `check` compares the node's bounds with the same `NodePath` in the previous tree, one `next_frame()` apart | yes |
| Enabled | the widget accepts input and is not `inert` | `States::disabled` and `States::inert`. `disabled: None` means no source could say, which is the case for plain `button`, `checkbox` and `toggler`, since they only report text or a container (`iced_widget-0.14.2/src/button.rs:257`, `checkbox.rs:464`); the pointer probe below then decides | exact when known, probed when `None` |
| Editable | a text field accepts typing | `States::readonly` and `disabled` when known; otherwise the pointer probe: `text_input` reports `Interaction::Idle` without `on_input` and `Text` with it (`text_input.rs:1409` to `1413`), `text_editor` reports `NotAllowed` when disabled (`text_editor.rs:1079`) | yes for built-in text widgets |
| Receives events | the point the action will use is not covered by another layer | hit-testing the topmost layer at that point, described next | exact for overlays and annotated nodes; a refusal, not a guess, for inferred nodes that may be covered |

Which checks each action runs:

| Action | Attached | Visible | Stable | Enabled | Editable | Receives events |
|---|---|---|---|---|---|---|
| `click`, `dblclick`, `triple_click`, `right_click` | yes | yes | yes | yes | | yes |
| `hover` | yes | yes | yes | | | yes |
| `check`, `uncheck`, `set_checked`, `press_toggle`, `expand`, `collapse`, `select` | yes | yes | yes | yes | | yes |
| `fill`, `clear`, `press_sequentially` | yes | yes | | yes | yes | yes, if a click is needed to focus |
| `set_value` | yes | yes | yes | yes | | yes |
| `press` | yes | | | | | |
| `focus` | yes | | | | | |
| `select_option` | yes | yes | yes | yes | | yes |
| `drag_to` | yes, both | yes, both | yes, both | source | | yes, both |
| `scroll` | yes | yes | yes | | | yes |
| `select_text`, `select_text_range` | yes | yes | yes | | | yes |

### Hit-testing the topmost layer

iced 0.14 decides who gets the pointer with one rule in two places.

Overlays first. `UserInterface::update` asks the overlay for its `mouse_interaction` at the cursor; if the answer is anything but `Interaction::None`, the base layer is updated with `mouse::Cursor::Unavailable` (`iced_runtime-0.14.0/src/user_interface.rs:270` to `290`). Nested overlays apply the same rule one level down in their `update` (`iced_core-0.14.0/src/overlay/nested.rs:210` to `226`). The harness wraps each window's root element in `HitProbe` (in `icedwright-probe` under `semantics`), and `HitProbe` wraps every overlay the root returns in a probe overlay. Each records the kind of cursor it is handed in `update`, for mouse events only. It does not record in `mouse_interaction`, because `stack::mouse_interaction` calls every layer with the unlevitated cursor (`iced_widget-0.14.2/src/stack.rs:278` to `297`) and would overwrite a correct reading.

Within one layer, `stack` does the same thing with `Cursor::Levitating`: once a higher child reports an interaction other than `None` at the point, lower children get a levitating cursor, whose `position()` is `None` (`stack.rs:266`, `iced_core-0.14.0/src/mouse/cursor.rs:19`). Annotation wrappers from `icedwright-probe`, and iced-cube's annotated components, record their cursor the same way, which semantics reports as `Node::cursor_seen`.

Readings are taken afresh on every frame. A probing `CursorMoved` that produces a message, such as a `mouse_area` enter, makes the harness rebuild the interface, and a reading kept in the rebuilt wrapper would be gone. So the harness reads every probe through an operation on the same `UserInterface` instance that handled the `CursorMoved`, right after that `update` and before `into_cache`, stores the readings in a harness-owned table for that frame, and hands them to `collect` so the tree's `cursor_seen` is this frame's. Nothing carries over from an earlier frame.

With those readings, `obscured_by` decides:

- A target in a layer whose probe saw `Unavailable` is covered by an overlay, and the error names the topmost overlay node containing the point. Exact.
- An annotated target that saw `Levitating` or `Unavailable` is covered within its layer. Exact. A node with `Role::Scrim` containing the point also covers everything below it in paint order; iced-cube's dialog and drawer report one.
- An inferred target is `PossiblyCovered` when a later sibling subtree in paint order overlaps it and contains the point. Overlapping siblings only occur in `stack`, `float` and `pin`, so in a plain `row` or `column` this never fires. The action fails with `NotActionable(PossiblyCovered)`, naming that subtree and the `Role::Scrim` annotation, or the annotation on the target, that would make the check exact. `force` overrides it.

Inference cannot see a scrim at all when it is built from `opaque`: `opaque` forwards `operate` and reports nothing itself (`iced_widget-0.14.2/src/helpers.rs:648` to `658`), its `Idle` answer lives in `mouse_interaction` (`helpers.rs:699` to `705`), which no operation calls, and it captures the press (`helpers.rs:681` to `683`), so a click under it is silently swallowed. If the scrim's content reports nothing either (an `opaque` around an empty space), the paint-order rule has nothing to see. The pointer probe closes that gap: after the move, the window's `mouse_interaction` from `State::Updated` is read at the point. For a target whose role expects a live cursor (`Pointer` for buttons, check boxes and links, `Text` for text boxes), an `Idle` answer where no node in the tree explains it is the signature of an unannotated `opaque` layer, and the action fails with `NotActionable(UnannotatedScrim)`:

```text
click on get_by_role(Button).name("Delete") was not sent

  The pointer at 412,230 reports Idle, but the target is a button, which
  reports Pointer when it can be pressed. A layer the semantic tree cannot
  see is probably on top of it: iced's `opaque` captures presses and
  reports nothing to operations (iced_widget/src/helpers.rs:648).
  Annotate the layer with semantic(..).role(role::Scrim), or pass
  Click::new().force() if the click is meant to land on the layer.
```

The same reading catches a plain iced button with no `on_press`, which reports `None` rather than `Pointer` (`button.rs:424`), and reports it as not enabled. The `faults` example plants an unannotated `opaque` scrim to test both messages.

So the check runs in two stages. `actionability::check` decides from the tree alone, which is all the remote client has. The harness then moves the cursor and confirms with this frame's probe readings and pointer interaction before pressing.

### Choosing the point

The default point is the centre of the node's visible part after scrolling, so a row half-hidden behind a sticky header is clicked on the half that shows. `position` is relative to the node's full bounds, as in Playwright, and fails with `NotActionable(PointOutside)` if it lands outside the visible part. When the centre is covered and `position` was not given, icedwright does not hunt for another uncovered point: the check fails and keeps waiting, because clicking a corner that peeks out from under a dialog is a test bug. The point can then move once more, by the click-separation rule below.

## Scrolling into view

Before the visibility check, an action scrolls the node's ancestor scrollables, innermost first, until the node's bounds are inside every viewport. This uses `Operation::scrollable` directly rather than wheel events.

The built-in operations `scroll_to`, `snap_to` and `scroll_by` (`iced_core-0.14.0/src/widget/operation/scrollable.rs`) only reach a scrollable with a `widget::Id`, and most app scrollables have none. But the `Operation::scrollable` callback hands every scrollable's `&mut dyn Scrollable` to whichever operation is running, together with its `bounds`, `content_bounds` and current `translation` (`iced_widget-0.14.2/src/scrollable.rs:554`). icedwright's `ScrollIntoView` operation counts `scrollable` callbacks in traversal order and acts on each `ScrollAncestor::ordinal` the tree recorded. Nothing rebuilds the interface between collecting the tree and running the operation, so the ordinals still match.

For each ancestor it computes the translation that puts the target inside the viewport with the least movement (or centred, with `ScrollAlign::Center`), then calls `scroll_to` with that offset. A scrollable anchored to its end measures offsets from the far side (`scrollable.rs:1721`), and the callback does not say which anchor is in use. So icedwright reads the translation again after the first `scroll_to`; if it did not reach the target, it applies `scroll_to((content - viewport) - target)` on that axis instead. Both operations run inside one frame.

Scrolling through an operation does not publish `on_scroll` on its own. The next `RedrawRequested` does: the scrollable calls `notify_viewport` for any offset it has not yet reported (`scrollable.rs:1084`), so the app still receives its `Viewport` message one frame later. Because this path uses `notify_viewport` and not `notify_scroll`, no scroll transaction starts.

Nested scrollables inside an overlay work the same way, since `UserInterface::operate` walks the overlay after the base (`user_interface.rs:553`). A row of an iced-cube virtual list that is not rendered cannot be located; the action asks `iced_cube::testing::VirtualList::scroll_target` ([semantics.md](semantics.md)) for the offset, applies it with the same operation, and resolves again. A node still clipped after every ancestor has reached its limit fails the visibility check with the scroll path in the message.

## Realistic input

### Mouse

`move_to` sends `steps` `CursorMoved` events along a straight line from the last known position, one batch per frame with `next_frame()` between, so hover styles, `mouse_area` enter and exit messages and drag thresholds see a gesture rather than a jump. When the pointer is outside the window (at the start of a test, or after a `CursorLeft`), the harness sends `CursorEntered` before the first move.

Held modifiers are sent as `keyboard::Event::ModifiersChanged` before the press, because iced widgets read modifiers from that event and not from the press: `text_input` keeps `state.keyboard_modifiers` and checks it for Ctrl+C (`text_input.rs:913`, `1262`), and `scrollable` does the same for Shift-scroll (`scrollable.rs:999`). The modifier key's own `KeyPressed` follows, so app subscriptions that watch for Shift see it too, and both are released after the button.

### Click separation

`mouse::Click::new` reads `Instant::now()` and calls a press consecutive with the widget's stored previous click when the two positions are less than 6.0 logical pixels apart and the later instant is strictly after the earlier one by no more than 300 ms (`mouse/click.rs:48` to `90`). Consecutive presses advance single to double to triple and then back to double (`click.rs:31`). Each widget stores its own previous click. Most callers pass the cursor position they were handed, an absolute point in window or scrollable content coordinates: `text_input` (`text_input.rs:752`), `mouse_area` (`mouse_area.rs:384`), and in iced-cube the rows of `tree`, `virtual_list`, `data_table`, `property_grid` and `json_viewer` (`data/interaction.rs:1043`), `document_tabs` (`navigation/document_tabs.rs:2369`), `rich_text_editor` (`forms/rich_text_editor/widget.rs:433`) and `column_resize` (`data/column_resize.rs:351`). But `text_editor` passes `cursor.position_in(bounds)` minus its padding, a point relative to its own bounds (`text_editor.rs:1289` to `1297`), and a `canvas` program can count clicks the same way. The virtual clock cannot reach the `Instant` inside `Click::new`.

The distance test is a strict `< 6.0`, joined to the time test with `&&`, so two presses 6.0 or more pixels apart in the frame a widget compares them in are never consecutive, whatever the clock says. The rule is therefore geometric and ignores node identity. The harness keeps, per mouse button, every press of the test, and records each in every frame of reference a widget can use:

- its window point;
- its point in the content coordinates of each scrollable that enclosed it, which is the window point shifted by that scrollable's accumulated translation at the time (`scrollable.rs:800`), keyed by the scrollable's content bounds origin;
- its offset from the bounds origin of every node that contained it, as those bounds were at that frame, keyed by nothing at all.

A new press conflicts with an earlier one when, comparing like frames only, any pair lies within 6 px: window point with window point; content point with content point for a scrollable whose content origin is the same in both; or any of the new press's offsets, from every node that contains it now, with any recorded offset of the earlier press. The offset comparison needs no identity, so it covers a `text_editor` that moved between presses (a toolbar appeared above it, a banner pushed it down) and every widget that measures clicks from its own corner, whether or not it is annotated. It is conservative: two different same-sized widgets clicked at the same spot also match by offset. For buttons and rows that costs a nudge. For a second text box of the same size it is a refusal, which the error explains, and which `focus()`, `fill` or a press at a different `position` avoids.

Before a press, `place_press` compares the wanted point's recorded points with every earlier press of the same button:

- If nothing conflicts, the press goes where it was aimed.
- If something does, and the target's role does not care where it is pressed (`Button`, `ToggleButton`, `CheckBox`, `RadioButton`, `Switch`, `Link`, `Tab`, `MenuItem`, `Option`, `ListItem`, `Row`, `TreeItem`, and inferred nodes with no role), the point moves to the nearest point inside the target's visible part that conflicts with nothing, and the report records the nudge. A 40 by 30 px button has room for about twenty separate presses.
- If the role cares (every `Editable` role, and text with `text_geometry`, where the point sets the caret), or the test fixed `position`, or no free point is left, the press fails at once with `ActionError::ClickWouldMerge`:

```text
click on get_by_role(TextBox).name("Title") was not sent

  An earlier press in this test was at 120,48, less than 6 px away.
  iced counts two presses on one widget under 6 px apart as a double
  click if they are less than 300 ms apart in real time
  (iced_core/src/mouse/click.rs:80), so this click could select a word
  on one run and place the caret on another. icedwright does not move
  presses in a text box, because the position sets the caret.

  To focus the field, use focus(). To place the caret, use
  press(chord!(End)) or select_text_range(..), which use the keyboard.
```

The outcome depends only on the sequence of presses and the trees, so it is the same on every run. Because the history is not keyed by node, it covers a node whose name changes (a `text_input` whose placeholder name disappears once it has a value, `text_input.rs:1568` to `1575`), a row whose content changes, and an unannotated `mouse_area` with `on_double_click` around two different nodes, which operations cannot see at all. For position-insensitive roles the nudge searches for a point clear in every frame at once. `fill` never presses (below), so filling one field twice is fine.

### Double and triple clicks

Sending the presses in one batch would make them microseconds apart in practice, but no batch can rule out a stall longer than 300 ms, and replaying after a stall cannot restore the state, because the first press has already gone through the widget and the app as a single click. So `multi_click_allowed` refuses a multi-click unless the target declares that it counts clicks with the app's clock. The declaration is the semantic prop `click-clock = "probe"`, set by `semantic(..).click_clock(ClickClock::Probe)` or by an iced-cube component, and it is true only for a widget whose own click counter takes its `Instant` from `icedwright_probe::time::now()`, which the harness answers with virtual time. iced-cube needs its own counter for this, a copy of `click.rs` that takes the instant as an argument, before the components above can declare it ([upstream.md](upstream.md), `cube-click-clock`). On a declared target the presses go 50 ms of virtual time apart, inside 300 ms and strictly increasing on every run, and the presses of one multi-click are exempt from click separation with each other. Everything else gets a fixed error, at once:

```text
dblclick on get_by_role(TextBox).name("Title") is not supported yet

  iced 0.14 counts double and triple clicks with the real clock
  (iced_core/src/mouse/click.rs:48), so the result would depend on how
  fast this machine is. This target is an iced text_input, which counts
  clicks that way.

  Works today: widgets annotated with .click_clock(ClickClock::Probe)
  whose click counter reads icedwright_probe::time::now().
  Works everywhere once iced's replaceable clock lands (upstream.md, clock).
  To select a word in this field without a double click, use
  select_text_range(..).
```

One case stays outside what icedwright can see: an app's `mouse_area` with `on_double_click` reports nothing to operations, so a declared target inside one still sends that `mouse_area` its presses timed by the real clock. The docs say so and recommend annotating such a `mouse_area` with `semantic(..).click_clock(ClickClock::Real)`, the declaration that it counts clicks with iced's clock; `multi_click_allowed` refuses a multi-click on any node with that declaration on itself or an ancestor.

### Tooltips with a delay

iced's `tooltip` stamps a hover with `Instant::now()` and requests a redraw at `now + delay` for zero and non-zero delays alike (`iced_widget-0.14.2/src/tooltip.rs:223` to `236`). With a zero delay it opens on the first event over its trigger (`tooltip.rs:228` to `230`), which is deterministic. With a delay it enters `Hovered { at }` and opens on whichever later mouse event or redraw finds `at.elapsed() >= delay` in real time (`tooltip.rs:240` to `246`), so the pointer resting over the trigger could open it on a different frame on a slow machine, after which it covers other widgets. The pointer can come to rest there in two ways: an action leaves it there (a click, a check, a drag that ends there, `Mouse::move_to`), or the trigger moves under a resting pointer with no pointer action at all (a click deletes a row and the next row slides up, a resolved task or an `advance` relayouts the view).

So the check is not tied to actions. After every settled turn that delivered events or a redraw, the harness looks at what that turn's widgets asked for. A delayed tooltip that saw the cursor in that turn is in `Hovered` and has requested a redraw at a real-clock instant (the harness tells the clock domain apart, since the virtual clock runs a day ahead, [harness.md](harness.md)), while a zero-delay tooltip has already opened its overlay, anchored to its trigger's bounds (`tooltip.rs:228` to `230`). A turn that left a real-clock request with no newly opened tooltip overlay anchored over the pointer therefore has a delayed tooltip pending, which the code makes exact: an unrelated overlay opening elsewhere in the same turn does not count, because only an overlay anchored to the bounds under the pointer does. Whenever that holds and the pointer is in the window, the harness sends `CursorLeft` as the turn's last event, before the next frame. That returns the tooltip to `Idle` from `Hovered` or `Open` (`tooltip.rs:237` to `239`, `258` to `260`), so the end state is the same on every run. During an action, the trigger still receives the press and release, because `tooltip` forwards every event to its content after its own state change (`tooltip.rs:273`); the `CursorLeft` goes after the action's last pointer event and is recorded in the report, or in the trace when no action caused it. The next pointer action re-enters the window with `CursorEntered`.

`hover` over a delayed trigger is refused at once with `ActionError::Unsupported(RealClockTooltip)`, naming the trigger and pointing at the replaceable clock in [upstream.md](upstream.md), because the only thing a hover there could show depends on real time. A test that then asserts the tooltip's text gets an ordinary assertion failure, whose report notes that the harness closed a delayed tooltip at that step. A zero-delay tooltip opens on `hover` and stays open.

### Wheel scrolling

`scroll(delta)` sends one `WheelScrolled` with `ScrollDelta::Pixels` at the target's centre, which every scrollable applies exactly (`scrollable.rs:874`). A wheel scroll opens a scroll transaction in the scrollable: until it is cleared, further wheel events go to that scrollable and skip its content, and clearing it depends on real elapsed time (100 ms for a cursor move, 1500 ms otherwise, `scrollable.rs:600` to `616`, set from `Instant::now()` at `1578`). Any `ButtonReleased` clears it at once. So each `scroll` ends with `ButtonReleased(mouse::Button::Other(u16::MAX))`, sent with the cursor still where the wheel was, which closes the gesture as if the person had paused. In iced_widget nothing reacts to that button: `button`, `text_input`, `slider`, `pane_grid` and `text_editor` match the left button, `mouse_area` matches left, right and middle, and `hover` only forwards the event. iced-cube's anchored overlay captures any release over its panel (`overlay/anchored.rs:871` to `880`, `1002` to `1005`), which is why the release goes at the wheel's point: a scroll inside an open popover then releases inside the popover, whose own scrollables got the wheel, and the base scrollables never opened a transaction. A `scroll` with `steps` sends that many wheel events, each closed the same way, so every `scroll` call is its own gesture.

### Keyboard

`press` takes a `Chord`, which the active `KeyboardLayout` turns into events. A chord written in the test is a `chord!` literal, checked when the test compiles; a chord that arrives at run time (from the remote protocol, the recorder or a config file) is parsed with `str::parse::<Chord>()`, which returns a `ChordError` instead.

```rust
ui.keyboard().press(chord!(Ctrl + Shift + K))?;
ui.get_by_role(role::TextBox).name("Body").press(chord!(ControlOrMeta + A))?;
ui.keyboard().press(chord!(Shift + "é"))?;          // a character the layout maps to a key
ui.keyboard().press(chord!(Ctrl + Plus))?;
let from_wire: Chord = "Control+Shift+K".parse()?;
```

Both forms share one grammar, in `icedwright-types::input::grammar`, which depends on nothing. `chord!` is a `macro_rules!` wrapper exported by `icedwright` (and by `icedwright-remote`) that passes `$crate` to the proc macro in `icedwright-macros`; the proc macro depends on `icedwright-types`, runs the same parser at expansion time, and emits a constant built from paths under `$crate::__private`, so it resolves in any crate that depends on `icedwright` alone. `Display` prints the canonical string form (`Control+Shift+K`), and `parse` of that string gives back an equal `Chord`. `keystroke!(..)` is the one-key form for `Keyboard::down` and `up`.

In the macro, tokens are joined by `+`. Modifier names are `Shift`, `Ctrl` (or `Control`), `Alt` (or `Option`), `Meta` (or `Super`, `Logo`, `Command`), and `ControlOrMeta`, which becomes `Modifiers::COMMAND`: Logo on macOS and Ctrl elsewhere (`iced_core-0.14.0/src/keyboard/modifiers.rs:39`). The last token is the key: a named key such as `Enter`, `ArrowLeft`, `F5` or `Escape`; a physical key as `Code(KeyK)` or `Code(Digit1)`, mapped through the layout; a single letter or digit such as `K` or `1`, meaning that character, mapped to a physical key through the layout; or a quoted character such as `"é"`, with Rust's escapes. The `+` key itself is `Plus`. A named key whose name is also a modifier (`Shift`, `Control`, `Alt`, `Meta`, `Super`) is written `Key(Shift)`, so that every `Keystroke` has a printed form that parses back. Whitespace around terms is ignored and `Display` prints none, with modifiers in the order `ControlOrMeta`, `Control`, `Alt`, `Shift`, `Meta`. The parser is `icedwright_types::input::grammar::parse_chord`, which returns a `ChordError` carrying a byte range into the input for the macro to map onto a token; `ChordError` is written by hand rather than with `thiserror`, since `icedwright-types` has no required dependencies. A misspelt name, a modifier in the last position, two keys or an empty chord fail the build with a `compile_error!` pointing at the token and listing the nearest names by edit distance; `FromStr` returns the same message as a `ChordError`.

For `chord!(Ctrl + Shift + K)` on the default UK layout, the events are, in this order:

1. `ModifiersChanged(CTRL)`, then `KeyPressed { key: Named(Control), physical_key: Code(ControlLeft), location: Left, .. }`
2. `ModifiersChanged(CTRL | SHIFT)`, then `KeyPressed` for `Shift`
3. `KeyPressed { key: Character("k"), modified_key: Character("K"), physical_key: Code(KeyK), modifiers: CTRL | SHIFT, text: None, repeat: false }`
4. the matching `KeyReleased` events in reverse order, each followed by its `ModifiersChanged`

`key` is the key without modifiers and `modified_key` the key with them, matching `iced_winit-0.14.1/src/conversion.rs:239` and `275`, where iced takes `key_without_modifiers()` and the logical key from winit. `text` is set for printable keys without Ctrl or Logo held, as `text_with_all_modifiers()` would give. X11 sends the ASCII control character as the text of Ctrl chords, and `KeyboardLayout::control_text(ControlText::Ascii)` reproduces that, so a widget's handling of it can be tested.

### Keyboard layouts

A `KeyboardLayout` maps each `Code` to the characters it produces with no modifier, Shift, AltGr and Shift+AltGr, and maps characters back to the key and modifiers that type them. icedwright ships `uk()` (the default), `us()`, `de()` (QWERTZ), `fr()` (AZERTY) and `ru()` (ЙЦУКЕН), as data tables generated once from the XKB symbols files and checked in. `ru()` exists because `Key::to_latin` falls back to the physical code for non-Latin characters (`iced_core-0.14.0/src/keyboard/key.rs:60`), so Ctrl+C in a Russian layout sends `Character("с")` with `Code(KeyC)`, and a widget that matched on `Character("c")` alone breaks. `press(chord!(ControlOrMeta + C))` under `ru()` tests exactly that.

`press_sequentially` and `Keyboard::type_text` map each character through the layout to a key press (with Shift or AltGr held where the layout needs it) and send `KeyPressed` and `KeyReleased` with `text` set. A character the layout cannot type, such as an emoji, goes through `insert_text`, which is a single IME commit.

### Text entry and IME

`text_input` inserts only the first character of an event's `text` (`text_input.rs:1020`), so `press_sequentially("hello")` sends five key presses. `fill` is Playwright's "set the value in one go", built to avoid both click counting and app shortcuts:

1. Focus the field with the focus operation below if it is not focused. No press is sent, so click separation never comes into play, and filling one field twice works.
2. Select all. For an inferred `text_input`, through the `TextInput::select_all` operation on the field (`iced_core-0.14.0/src/widget/operation/text_input.rs:23`), so an app shortcut on Ctrl+A never sees a key press. For other fields, with `ControlOrMeta+A`, which the report notes.
3. Send `input_method::Event::Commit(text)`. `text_input` handles a commit with `editor.paste`, replacing the selection and publishing `on_input` once with the whole value (`text_input.rs:1290` to `1310`), and `text_editor` publishes `Edit::Paste` (`text_editor.rs:795` to `798`).

When the focused window has not requested an IME, the fake in [effects.md](effects.md) fails IME events with `ImeNotEnabled`. A custom field that takes key text but never requests an IME then gets `Delete` and `press_sequentially(text)` in place of the commit, and the report says so; the result is the same field value through per-key messages. `clear` is the same first two steps and `Delete`.

IME composition uses the 0.14 input method events (`iced_core-0.14.0/src/input_method.rs:157`): `Opened`, `Preedit(text, cursor)`, `Commit(text)` and `Closed`. `ime().compose(&["k", "ka", "かん"], "漢")` sends `Opened`, a `Preedit` per step, an empty `Preedit` and the `Commit`, the order the event docs give. `ime().requested()` returns what the interface last asked for through `Shell::request_input_method`, from `Harness::input_method`, so a test can assert that a focused field enabled the IME and placed its cursor rectangle where the caret is.

### Focus

`focus` runs a custom operation that calls `Focusable::focus` on the target's `focusable_ordinal` and `unfocus` on every other focusable, which is what iced's `focus(id)` does for widgets with an id (`iced_core-0.14.0/src/widget/operation/focusable.rs:29`). A node without `States::focusable` fails with `ActionError::NotFocusable`. `press` on a handle focuses it first if it is not focused.

### Check, toggle, expand and select

`check`, `press_toggle`, `expand` and `select` click the node only if its state (`checked`, `pressed`, `expanded`, `selected`) differs from the one wanted, then wait until it reads the wanted value. They fail with `ActionError::StateDidNotChange` if the app ignores the click, which catches a checkbox whose `on_toggle` message is never applied, and with `ActionError::StateUnknown` if the state is `None`, naming the annotation that would report it. A `TreeItem` that reports a disclosure child is expanded by clicking the disclosure, not the row.

`select_option` clicks a combo box, list box or tab list to open it where it opens, waits for an option node matching the `OptionMatch`, clicks it, and waits for the overlay to close. iced's own `pick_list` menu has no `operate` (`iced_widget-0.14.2/src/overlay/menu.rs` does not implement it), so its options never reach the semantic tree. Against a bare `pick_list`, `select_option` fails with a message that says so and points at the options annotation in `icedwright-probe` and at iced-cube's select. The upstream fix is in [upstream.md](upstream.md).

`drag_to` hovers the source, presses, moves to the target in `steps` frames (default 5, so drag thresholds in iced-cube's tree and pane grid are crossed), checks that the target still receives events at the drop point, and releases. A drag from outside the window moves the cursor over the target and calls `drop_files` from [effects.md](effects.md).

### Setting a value

`set_value(v)` on a slider or spin button reads `Node::value`'s range (`Value::Number { min, max, step }`), and fails with `ActionError::ValueOutOfRange` when `v` is outside it or off its step. A slider is moved with the keyboard when it is focusable (`ArrowRight` and `ArrowLeft` until the value is reached, `Home` and `End` for the ends), and otherwise by a drag from the handle to the point the value maps to on the track, then waits until the node reads `v`. The keyboard is what lands on the value when the steps are not spread evenly along the track, such as a timeline placing steps by time, where the evenly mapped point is another step's. The value is read back after every press. The annotated step (`.step(..)` beside `.range(..)`) bounds the number of presses; without one, the distance the first press moved sets the bound, so a focusable slider that reports no step, such as iced-cube's timeline, is walked the same way. A press that changes nothing, moves away from `v` or passes it, or a walk that runs out of presses, ends the keyboard path, and the handle is dragged the rest of the way with a warning in the report. The range and the walk are pure, in `icedwright-check`'s `slider` module (`Range`, `KeyWalk`, `Walk`), so the remote client walks a slider the same way ([remote.md](remote.md)). iced's own `slider` reports nothing to operations, so a plain slider needs an annotation to have a role at all. A spin button is filled like a text box with the formatted value and Enter.

### Selecting text

`select_text()` selects all of a selectable text node by dragging: it presses half a pixel inside the left edge of its visible part and releases 20 pixels past the right edge. `select_text_range(range)` takes a byte range of the node's text and needs the caret position of each end, which a plain operation does not give. iced-cube's `selectable_text` and `selection_area`, built with the `icedwright` feature, report `Node::text_geometry`, computed in `operate` with `Paragraph::grapheme_position`, and the drag runs from caret to caret. Without geometry, a range fails with `ActionError::NoTextGeometry`. Both are presses on text, so click separation refuses a second selection that would start within 6 px of an earlier press; the error suggests `select_text_range` with a different start.

For text inputs and editors, both forms use the keyboard instead (Home, then Shift+Right per grapheme), which needs no geometry and avoids click counting.

## Example: copying selected text

`iced_test` can drive the `notes` example's reader only by hand: find the paragraph with `find`, compute a start and end point from `visible_bounds()`, build `ButtonPressed`, `CursorMoved` and `ButtonReleased` events and a `KeyPressed` with an unidentified physical key, and then look through `into_messages()` for the copy message, because the simulator never runs `update` or the clipboard task. With icedwright, from `examples/notes/tests/reader.rs`:

```rust
use icedwright::prelude::*;

#[test]
fn selected_text_is_copied_with_ctrl_c() -> icedwright::Result {
    let mut ui = common::harness()?;
    ui.get_by_role(role::Link).name("Garden plan").click()?;

    ui.get_by_text("Dig the beds.").select_text()?;
    ui.keyboard().press(chord!(ControlOrMeta + C))?;

    ui.expect_clipboard().to_have_text("Dig the beds.")?;
    Ok(())
}
```

`common::harness()` in `examples/notes/tests/common/mod.rs` builds the harness from `notes::program(..)` with the notes fake installed ([effects.md](effects.md)), so opening the note runs the real `update` and the real fetch task against the fake. The clipboard assertion checks what a person would see: the app's `clipboard::write` task ran against the fake clipboard. The press sends a real `Code(KeyC)` and `ModifiersChanged`, so a regression to matching on the logical key alone shows up under `ru()`.

## Edge cases and failure modes

All of these arrive as `icedwright::Error::Action(..)`, whose `Debug` prints the message.

| Situation | What the user sees |
|---|---|
| The locator matches nothing within the timeout | `ActionError::Timeout` with the last failing check ("not attached"), the `ResolveError` and its diagnosis from [locators.md](locators.md), and the trace path |
| It matches several nodes | `ResolveError::Ambiguous` straight away, listing each match with a locator that would pick it out |
| `into_role` named the wrong role | `ResolveError::RoleMismatch` from resolution, before any check |
| The node is covered by an overlay or an annotated layer | the check keeps waiting; on timeout the error names the covering node, its layer and the point tested |
| An inferred node may be covered by an overlapping sibling | `NotActionable(PossiblyCovered)` naming the subtree and the annotation that would make the check exact |
| An unannotated `opaque` layer swallows the pointer | `NotActionable(UnannotatedScrim)` with the message above |
| The node never stops moving | "not stable", with the bounds from the last two frames |
| The node is disabled or inert | "not enabled", saying whether that came from an annotation, the modal, or the pointer probe |
| The node detaches between the checks and the input | the action re-resolves once inside the same frame; if the node is gone, `ActionError::Detached` |
| A click is handled by nothing (every status `Ignored`, no message) | the action succeeds, with a warning in the report and the trace |
| A press would land within 6 px of an earlier one | nudged for position-insensitive roles; `ActionError::ClickWouldMerge` at once otherwise |
| A double or triple click on an undeclared target | `ActionError::Unsupported(RealClockClickCount)` at once |
| An action ends over a delayed tooltip's trigger | `CursorLeft` is sent and recorded in the report |
| A hover over a delayed tooltip's trigger | `ActionError::Unsupported(RealClockTooltip)` at once |
| `check`, `expand`, `select` or `press_toggle` on a node whose state is `None` | `ActionError::StateUnknown` naming the annotation that would report it |
| `set_value` outside the node's range or step | `ActionError::ValueOutOfRange` with the range |
| The app panics in `update` during the action | the harness's panic error with the message that triggered it |
| Nothing makes progress for the hang detector's window | the harness's hang error, saying the process hung, not that the test failed |

## Tests

Unit tests in `icedwright-types`:

- Chord grammar: every modifier alias, `ControlOrMeta`, `Plus`, named keys, codes, letters, digits and quoted characters, empty and doubled `+`, a modifier last, two keys, and suggestions for misspelt names; `Display` then `FromStr` gives an equal `Chord` for every valid chord in the corpus.

Unit tests in `icedwright-check`, against synthetic trees from `TreeBuilder` and event lists, with no renderer:

- Layout tables: every printable ASCII character round-trips through `uk()` and `us()`; `de()` swaps Y and Z; `fr()` types `a` with `Code(KeyQ)`; `ru()` gives `to_latin` of `c` for `Code(KeyC)`.
- `gesture_events`: `Control+Shift+K` produces the exact list above; held modifiers wrap a click with `ModifiersChanged`; uppercase letters hold Shift; `compose` produces the documented order; `Leave` produces `CursorLeft`; batches split per frame.
- `check` and `obscured_by`: visible bounds after nested translations, stable versus moving bounds, inert siblings of a modal, `Covered` from an overlay reading and from a `Role::Scrim` node, `PossiblyCovered` from an overlapping later sibling in a stack and never from a row, and the per-action table.
- Scroll-into-view maths: minimal and centred alignment, start and end anchors, nested scrollables, a target larger than the viewport.
- `place_press`: a second press at the same window point nudged to 6.0 px; press A, press B, press A again is nudged; a press inside a scrollable that scrolled between presses conflicts in content coordinates and not in window coordinates; a text box clicked, then given a value so its name disappears, then clicked again at the same point: refused; two adjacent unannotated nodes inside one region, pressed less than 6 px apart: the second is nudged; a `text_editor` pressed, then a 20 px row inserted above it, then pressed 20 px lower in window coordinates: refused by the offset from its bounds origin; a window point compared only with window points, never with content points; `ClickWouldMerge` for a text box, for selectable text with geometry, for a fixed `position` and for a target with no free point.
- Against iced's own type: feed `mouse::Click::new` every sequence of points `place_press` produced in the tests above, at the frames each widget would see, and assert `Kind::Single` for every press, so the rule is checked against `click.rs` and not a copy of it.
- `multi_click_allowed`: refused for an inferred `text_input` and an undeclared annotation, allowed for `click-clock = "probe"`.
- The tooltip classification, per settled turn: a real-clock redraw request with no tooltip overlay anchored under the pointer marks a delayed trigger; one with such an overlay marks a zero-delay one; an unrelated overlay opening elsewhere in the same turn does not change the verdict; the turn ends with `Leave` in the first case only, whether or not an action ran.

Compile-fail tests in `icedwright/tests/compile_fail/` with their committed `.stderr`, run by the crate's `compile_fail` target (testing.md), one per compile-time guarantee claimed above:

- `check_on_button.rs`: `ui.get_by_role(role::Button).check()` fails with E0277 and the `Checkable` `on_unimplemented` message.
- `fill_on_checkbox.rs`, `select_option_on_textbox.rs`, `expand_on_link.rs`, `set_value_on_checkbox.rs`, `select_on_button.rs`, `press_toggle_on_checkbox.rs`: the same for `Editable`, `Selectable`, `Expandable`, `RangeValue`, `SelectableItem` and `Pressable`.
- `fill_on_any_role.rs`: `fill` on `get_by_text(..)` without `.into_role::<..>()` fails on `Editable`.
- `capability_is_sealed.rs`: `impl Checkable for MyRole` outside `icedwright-types` does not compile.
- `chord_unknown_key.rs`, `chord_modifier_last.rs`, `chord_two_keys.rs`, `chord_empty.rs`: each `chord!` mistake fails with the `compile_error!` text, including the suggestion.
- `chord_without_direct_types_dep.rs`: a crate depending only on `icedwright` expands `chord!` and compiles (a pass case, run by the same target).
- `physical_as_position.rs`: `Click::new().position(Physical(point))` does not compile.
- `real_instant_as_virtual.rs`: passing a `std::time::Instant` where a `VirtualInstant` is wanted does not compile.
- `unused_handle.rs` and `unused_click.rs`, under `#![deny(unused_must_use)]`: a handle or `Click` built and dropped is an error, and so is an action result ignored without `?`.

Unit tests in `icedwright`: the fill sequence (focus operation, `select_all` operation, commit) for an inferred input and the fallback for a field without an IME request; the probe readings taken before `into_cache` survive a rebuild caused by the probing move; refusals are returned on the first attempt and never polled; the retry loop passing on the third frame, never passing, and timing out in virtual time.

End-to-end tests, each against an app from [testing.md](testing.md), with the milestone of the latest feature each uses in brackets (testing.md's table is the single list of these tags):

- `widget-zoo`, forms page [Core]: click enabled and disabled buttons; `fill` and `press_sequentially` into a text input and assert the value; `fill` the same field twice with a button click in between; `check` and `uncheck`; the `pick_list` error from `select_option`; `NotEditable` on an input without `on_input`; `set_value` on the annotated slider, and with the keyboard on the steps page's focusable sliders, whose steps sit unevenly, with and without an annotated step; `press_toggle` on the toggler annotated as a `ToggleButton`.
- `widget-zoo`, scrolling page [Core]: click the last row of the inner scrollable and assert the app received its `on_scroll` viewport; `scroll` by a fixed delta and assert the offset; run both twice in one process and compare.
- `widget-zoo`, clicks page [Core]: click the counter button five times and assert five single clicks; click the text input twice and assert `ClickWouldMerge`; assert the refusal message for `dblclick` on the text input.
- `todo` [Core]: the completing-and-deleting example above.
- `cube` [Tasks, fakes and iced-cube]: `select_option` on the iced-cube select; `expand` and `collapse` a tree row and `select` a tab; a button under an open popover waits and then fails naming the popover, and succeeds after dismissal; a click under the iced-cube dialog is `Covered` by its `Role::Scrim`; `scroll` inside an open popover leaves the base list's next wheel scroll routed to the base; clicking row 480 of the virtual list; drag to reorder in the tree; `dblclick` on selectable text once `cube-click-clock` has landed.
- `faults` [Audits and exploration]: the unannotated `opaque` scrim gives `UnannotatedScrim`, and the same click with `force()` reports the swallowed press.
- `motion` [Core]: a click on the sliding panel's button waits for stability and the report records the frames waited.
- `notes` [Tasks, fakes and iced-cube]: the copy example above, also under `ru()`; select a byte range in the reader; IME composition in the editor, asserting the committed value and the IME cursor rectangle; press the editor, let the "Unsaved changes" banner push it down, press at the same point in the editor and assert `ClickWouldMerge`.
- `leaky` [Core]: `hover` over its 500 ms tooltip fails with `RealClockTooltip`; clicking the button inside that tooltip succeeds, the report shows the `CursorLeft`, and the tooltip is not in the tree afterwards; a click that deletes a row so that the next row, with a 500 ms tooltip, slides under the resting pointer, and the tooltip is not in the tree afterwards either; each on every one of twenty runs under `cargo xtask burn`. The `leaky` app needs a list whose rows carry that tooltip, which testing.md adds.

## Docs

- Guide "Clicking and typing": every action, actionability and what each failure means, click separation and the multi-click refusal, delayed tooltips, chords and layouts, `fill` versus `press_sequentially`, and IME, with samples included from `widget-zoo` and `notes` tests. Its key-name table is written by `cargo xtask gen-docs` from the grammar's table and checked for freshness.
- Reference "Harness": the `Handle` action methods, their capabilities and the devices.
- Reference "Errors": the action and actionability messages above.

## Interfaces

What this part assumes from the others:

- README crate table: `icedwright-types` holds the chord grammar, `Chord`, `Keystroke`, the units and the virtual time types; `icedwright-check` holds `actionability`, `input` (gestures and layouts), `clicks` and `slider` (a node's range and the key walk).
- [semantics.md](semantics.md): the role types, `AnyRole`, `RoleKind`, `RoleType`, and the capability table with `Checkable`, `Pressable`, `Expandable`, `Editable`, `Selectable`, `SelectableItem` and `RangeValue` (review.md's round-two name; if semantics.md keeps `Ranged`, this file follows it); `Node` fields `bounds`, `visible_bounds`, `scroll_ancestors`, `focusable_ordinal`, `layer`, `order`, `kind`, `props`, `value`, `text_geometry`, `cursor_seen` and `path`; `States` with `Option` for reported states; `Role::Scrim`; `TreeBuilder`; `semantic(..).click_clock(ClickClock::Probe)` and `ClickClock::Real`, and the `click-clock` prop; `iced_cube::testing::VirtualList::scroll_target`; `collect` taking the harness's probe readings for the frame.
- [locators.md](locators.md): `Locator<R>`, `IntoLocator<R>`, `resolve`, `ResolveError` with `RoleMismatch`, `diagnose`, `has_text`, `into_role` on `AnyRole` only.
- [harness.md](harness.md): `TestProgram`; `Handle<'h, P, R: RoleKind = AnyRole>` with scoping methods taking `self`; `Harness::locate`; `icedwright::Error` with `From<CheckError>`; `dispatch`, `send`, `settle`, `next_frame`, `advance_until`, `tree`, `operate`, `mouse_interaction`, `input_method`; the `HitProbe` root wrapper and an operation hook after each input `update` and before `into_cache`; the clock-domain classification of redraw requests; `icedwright_probe::time::now` answered with virtual time; the hang detector.
- [effects.md](effects.md): the fake clipboard, `ImeNotEnabled`, task rules and `drop_files`.
- [tooling.md](tooling.md): actions are `#[track_caller]`; each `ActionReport` goes to the `StepObserver`; the recorder's `Gesture` is the type above.
- [upstream.md](upstream.md): `clock`, `cube-click-clock` and the `pick_list` menu `operate`.

What others can rely on from here: `ActionReport`; `ActionError`, `NotActionable` and `ClickRefused` with the messages above; every action method in the table, which [remote.md](remote.md) mirrors on `RemoteHandle`; `actionability::{check, obscured_by, Cover}`; `input::{Gesture, gesture_events, KeyboardLayout}`; `Chord`, `Keystroke`, `ChordError`, `chord!` and `keystroke!`; `Click`, `ClickCount`; `clicks::{PressHistory, place_press, multi_click_allowed}`; and the devices `Mouse`, `Keyboard` and `Ime`, which the recorder and the remote protocol replay.

## Open questions

- Should actions wait for the app to settle afterwards, as Playwright waits for navigation? Recommended: yes, `settle()` before returning, with `no_wait_after` to opt out, since a test that clicks "Save" almost always asserts on what the save did.
- Should `fill` type character by character to trigger per-key handlers? Recommended: no. Keep `fill` as one commit like Playwright and point people at `press_sequentially` when per-key behaviour matters.
- Is `ButtonReleased(Other(u16::MAX))` safe as a gesture-end marker for every app? Recommended: keep it, document it, and record it in traces with its reason. An app that matches every button release is rare, and the alternative is a scroll whose routing depends on real time.
- Should the modifier's `ModifiersChanged` come before or after its own `KeyPressed`? winit's order differs between X11, Wayland and Windows. Recommended: before, as above, since iced widgets read the state and not the key, and make the order a property of `KeyboardLayout`.
- A target inside a `float` scaled above 1 sees click positions multiplied by the scale (`impl Mul<Transformation> for Click`), so a 6 px window separation could be under 6 px for the widget, and operations do not report transformations. Recommended: separate by 6 px times `HarnessConfig::max_widget_scale` (default 1, which harness.md adds), and pursue `operation-transform` in [upstream.md](upstream.md).
- Click separation is conservative across widgets. Is that ever a problem? Recommended: no. It costs at most a nudge for buttons and rows, and a refusal only for repeated presses at one point in text, which `focus` and the keyboard already cover.

## As built

`icedwright-check` departs from the sketch under "Pure parts" where the sketch could not work as written:

- The per-layer cursor readings are not part of a `SemanticTree` (the probe root reports them beside it), so `check` takes `Frames { current, previous, cursors: &LayerCursors }`, the node's path and an `ActionRequest` (kind, optional fixed position, `force`), and `obscured_by` takes the readings too. `LayerCursors` is keyed by `Layer`; `LayerCursors::layer_at_depth` turns a probe depth into one.
- `check` returns `Ready { point, enabled }`, where `enabled` is `Enabled::Probe` when no source reports `disabled`. The second stage is the pure `confirm_pointer(tree, node, at, Interaction)`: `Idle` over a `Pointer` role is `UnannotatedScrim`, `None` or `NotAllowed` is `Disabled` decided by the pointer probe, and `Idle` over an editable role is `NotEditable`.
- Without a reading for its layer, a target under a node of a higher layer at the point is `PossiblyCovered`, found by the same paint-order walk as a later sibling; with a reading, other layers are left to it. Ignored generics never count as covering, since an empty container takes no pointer.
- `gesture_events(gesture, from, held, layout)` takes the layout as an argument, because a chord needs it as much as typing does, so `Gesture::Type` holds only its text. `held` is the `ModifierSet` held with `Keyboard::down`: every key event carries it, a pressed key is resolved with it as Playwright's `press` is, typed text stays the text given, and a gesture presses and releases only the modifiers it adds, so the app still sees the held ones afterwards. Gestures hold `ModifierSet`, which keeps `ControlOrMeta` symbolic until the events are built. `Gesture::Compose` carries the IME composition. Each press and each release of a click is its own batch; a chord is one batch and typing is one batch per character.
- A Latin letter in a chord on a layout without it (`ru()`) presses the letter's QWERTY key, which is how `ControlOrMeta+C` under `ru()` sends `Character("с")` with `Code(KeyC)`. The logo key, and `ControlOrMeta` on macOS, is `Named::Super`, as winit reports it.
- `place_press` returns a `Placement { point, nudged_from }`. The harness records what it sent with `PressHistory::record(RecordedPress::at(tree, window, button, point))`, once per multi-click, so its own presses are exempt from each other. A nudge searches whole-pixel points within 64 px of the aim, at least 1 px inside the visible part, nearest first. Position matters for every `Editable` and `RangeValue` role, nodes with `text_geometry`, an inferred `text_input` and `Canvas`.
- The probe names the two click clocks `ClickClock::Iced` and `ClickClock::Probe`, so the declaration this file calls `ClickClock::Real` is `ClickClock::Iced` (`click-clock = "iced"`). The check crate reads the prop through the probe's constants, so it depends on the featureless probe as well as `iced_core` for events.
- `ActionReport` is defined in `icedwright-check`, as remote.md expects, and the harness fills it. Scroll-into-view is `scroll::scroll_into_view(node, ScrollAlign) -> Vec<ScrollStep>`, innermost first, with `ScrollStep::end_anchored` for a scrollable anchored to its end.
- `sel!`'s proc macro relies on the selector parser, which already compiles every regex, instead of compiling them a second time, and emits the locator as a block whose value is spanned on the literal, so a role-type mismatch points at the selector. `keystroke!` has its own `keystroke_impl!`.

The harness side, in `icedwright::actions`, departs from this file here:

- Actions return `icedwright::Result<Done>`, where `Done { report: ActionReport }` is a plain value. `ActionReport` is `#[must_use]`, as `lint-must-use` requires of every `*Report` type, so returning it directly would make every `click()?;` in this file a warning under denied warnings.
- `ActionError` is a struct naming the action, the target and an `ActionFailure`. `ClickWouldMerge` and `RealClockClickCount` are `ActionFailure::Refused(ClickRefused::WouldMerge | RealClockClickCount)`, `Unsupported(RealClockTooltip)` is `ActionFailure::RealClockTooltip`, and a timeout carries the last `Blocker` (not attached, with the locator's diagnosis, or the failing check). `NoRange`, `BadRange`, `NoOptions`, `NoPointer` and `NotActionable` (a drop target covered at the end of a drag) are added.
- `Click::modifiers(ModifierSet)` replaces `hold(Chord)`, since a chord must end with a key and cannot be `Shift` alone.
- Stability uses one `next_frame()` between the two trees only when a frame or widget timer is due. With neither, nothing can move the layout without input, so the tree is its own previous and the action costs no virtual time.
- In the first stage `check` runs with no layer readings, and a cover it finds only fixes the point. The probing `CursorMoved` goes through `send_probed`, whose readings and tree decide the second `check` and `confirm_pointer`. The probe's `Disabled` is ignored when a source reports `disabled`, and for actions that do not check enablement; its `NotEditable` counts only for text entry. `fill`, `clear` and `press_sequentially` move the pointer only when no source reports `readonly` or `disabled`.
- Click separation is also checked on the first resolution, at the centre of the visible part or the fixed position, so a refusal is returned before any stability frame.
- The press history is never pruned, and a target therefore has a fixed budget per test: a 24 by 24 px icon button takes 12 clicks in the zoo, the same on every run. Pruning was considered and rejected, because no rule built on what the harness records is sound. An earlier press E stops mattering only once every widget that recorded E as its `last_click` has taken a later press, and the recorded geometry cannot show that. An unannotated `mouse_area` with `on_double_click` (or any widget that does not `operate`) is not in the tree, so its bounds are unknown: it may be a 10 px area inside the target, in which case every later press nudged into the target's padding misses it and E stays its last click. A widget can also contain a later press and not take it: `mouse_area` returns when its content captured the event (`mouse_area.rs:241`), so a later press on an inner `button` leaves its `last_click` alone; and `text_editor` records a click only when it is editable. The only press certain to reach every widget that took E is one at E's own point, which is the merge being avoided. With the conservative rule the refusal (`MergeReason::NoFreePoint { presses, width, height }`) names the presses already sent and the target's visible size, explains why every press still counts, and gives the supported ways on: split the clicks across tests, since each test starts with no presses, or reach the same state without the pointer, through the keyboard or `Harness::dispatch`.
- The delayed-tooltip rule is paused while an action is between its pointer events and runs at the action's final settle, where `ActionReport::cursor_left` compares the window's `tooltip_leaves`. iced's own tooltip overlay has no `operate`, so an annotated trigger of an iced `tooltip` counts as delayed whatever its delay; only overlays that report the tooltip's text count as open.
- Each batch is delivered and settled. Mouse moves, drags and wheel gestures advance `next_frame()` between batches; a click's press and release share an instant; the presses of a multi-click on a probe-clock target are 50 ms apart; keyboard batches advance only by `Type::delay`.
- `select_option` looks for options among the container's descendants, then among the option nodes of the window's overlays. `set_value` on a focusable slider takes the keyboard path above, and on any other drags from the handle to the value's point, both from the annotated range, running bottom to top when the slider is taller than wide. The probe's `step` setter reports the step beside the range. A spin button is filled and gets Enter. `expand` on a `TreeItem` clicks its first child `Button` as the disclosure.
- `select_text_range` on non-editable text treats `text_geometry` carets as offsets from the node's bounds origin. In text fields both forms use Home, Right and Shift+Right.
- `Handle::drop_files(paths)` moves the pointer over the node and sends `FileHovered` then `FileDropped` for each path. `fill` reads the window's requested input method and types key by key when it is `Disabled`. Every `Ime` method (`open`, `preedit`, `commit`, `close`, `compose`) fails at once with `ActionFailure::ImeNotEnabled { window }` inside an `ActionError` named like `ime().commit` when the focused window's request is `Disabled`; the plan's `ActionError::ImeNotEnabled` is that variant, since `ActionError` is a struct carrying the action, the target and the reason. The message names the window by title rather than the focused widget, because a disabled input method means no widget asked for one.
- Actions are traced as `StepKind::Action` with the locator's selector; `resolved` and `point` are left empty.
