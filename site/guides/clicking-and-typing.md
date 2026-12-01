---
title: Clicking and typing
description: Every action, actionability, click separation, chords, layouts and IME.
---

# Clicking and typing

An action on a handle waits, in virtual time, until its widget can take the input, then sends iced the same events a person would and waits for the app to settle. `fill` sets a text box in one input method commit; `press_sequentially` types it key by key through a keyboard layout.

```rust
--8<-- "widget-zoo/tests/forms.rs:fill"
```

Every action takes `&mut self` and returns `icedwright::Result<Done>`, so one handle can act twice and `?` reports a failure. `Done` holds an `ActionReport`: the `point` it pressed, `nudged_from` when click separation moved it, the `scrolls` it made, the widget `statuses` iced reported, the `messages` the input produced, `cursor_left` when the pointer was moved off a delayed tooltip, `frames_waited` for stability, and `warnings` such as "nothing captured the click".

But iced 0.14 counts double clicks and times tooltip delays with the real clock, which a test cannot control. icedwright keeps those from changing an outcome: separate clicks are moved apart, double and triple clicks are refused on widgets that count with iced's clock, and the pointer never rests on a tooltip that opens after a delay. Those refusals come back at once, never after a wait. The [Status](../status.md) page lists the upstream change that lifts each one.

## The actions

Which actions a handle has depends on its role type, checked when the test compiles, as [What the compiler checks](what-the-compiler-checks.md) shows.

| Action | Roles | What it sends |
|---|---|---|
| `click`, `click_with(Click)` | every role | a press and release at the centre of the visible part |
| `dblclick`, `triple_click` | every role | two or three presses, refused where iced counts them on the real clock |
| `right_click` | every role | a right-button click |
| `hover`, `hover_with(Hover)` | every role | the pointer moved over the node |
| `focus` | every role | focus by operation; a node that cannot take focus fails with `NotFocusable` |
| `press(chord!(..))` | every role | a key chord to the focused widget |
| `drag_to(target)`, `drag_with(target, Drag)` | every role | press, five frames of movement, release over the target |
| `drop_files(paths)` | every role | `FileHovered` then `FileDropped` for each path over the node |
| `scroll(delta)`, `scroll_into_view()` | every role | one wheel scroll, or every ancestor scrollable moved until the node shows |
| `select_text()`, `select_text_range(range)` | every role | select all by keyboard in a field, a drag elsewhere; a byte range |
| `check`, `uncheck`, `set_checked(bool)` | `Checkable` | a click when the state differs, then a wait for it; a check box or radio button more than twice as wide as it is tall is clicked on its box at the leading edge, not the middle of its label |
| `press_toggle(bool)` | `Pressable` | the same for a toggle button's pressed state |
| `expand`, `collapse` | `Expandable` | a click, or a tree item's disclosure button |
| `fill`, `clear` | `Editable` | focus, select all, one commit |
| `press_sequentially`, `press_sequentially_with(text, Type)` | `Editable` | one key per character through the layout |
| `select_option(..)` | `Selectable` | open the combo box or list, click the option |
| `select()` | `SelectableItem` | a click on an option, tab, row or item until it is selected |
| `set_value(f64)` | `RangeValue` | the keyboard on a focusable slider, a drag on any other; a spin button is filled and gets Enter |

`select_option` takes anything that converts to `OptionMatch`: a name or `TextMatch`, `OptionMatch::index(2)` or `OptionMatch::value("gb")`. It looks for options below the container and then in the window's overlays. iced's own `pick_list` menu reports nothing to the tree, so on a plain pick list it fails with `NoOptions` naming the gap.

```rust
--8<-- "widget-zoo/tests/forms.rs:check"
```

`set_value` reads the annotated range and refuses a value outside it, or off its step when the annotation has one (`.step(1.0)`). A slider that cannot take focus, such as iced's own, is dragged from its handle to the point the value maps to evenly along the track:

```rust
--8<-- "widget-zoo/tests/forms.rs:set-value"
```

A focusable slider is moved with the keyboard instead, so it lands on the value however its steps are placed, as on a timeline that places steps by time. It is focused, then given Home or End for an end, or one arrow press at a time towards the value, read back after each press. The annotated step bounds the number of presses; without one, the distance the first press moved does. If the keys do nothing, move away from the value or pass it, the handle is dragged the rest of the way and the report carries a warning saying so.

```rust
--8<-- "widget-zoo/tests/steps.rs:stepped"
```

The options builders are `Click`, `Hover`, `Drag` and `Type`. `Click::new()` takes `button`, `count(ClickCount::Double)`, `position` (relative to the node's top-left corner, and never moved by click separation), `modifiers(ModifierSet)`, `force` (skip every check but attached), `trial` (run the checks and the scroll, send nothing), `no_wait_after`, `timeout` and `steps`. `Hover` has `position`, `force`, `trial`, `timeout` and `steps`; `Drag` has `source_position`, `target_position`, `steps`, `modifiers`, `force` and `timeout`. `Type` has `delay` between keys, `layout` and `timeout`. `ClickCount` is `Single`, `Double` or `Triple`, and `presses()` gives 1, 2 or 3, so a count of zero or four cannot be written.

## Actionability

Before it sends anything, an action resolves its locator on a fresh tree, scrolls the node into view, and checks it. Which checks run depends on the action (`ActionKind::checks` returns a `Checks` value, and `ActionKind::name` the name the trace stores):

| Check | Click, toggle, set value, select option, drag source | Hover, drag target, scroll, select text | Fill, clear, type | Press, focus |
|---|---|---|---|---|
| attached | yes | yes | yes | yes |
| visible | yes | yes | yes | no |
| stable | yes | yes | no | no |
| enabled | yes | no | yes | no |
| editable | no | no | yes | no |
| receives events | yes | yes | no | no |

Stable means the node had the same bounds in the previous tree. When no frame or widget timer is due, nothing can move the layout, so the tree is its own previous and the check costs no virtual time. A click on a panel that is still sliding in waits for it:

```rust
--8<-- "motion/tests/actions.rs:stable"
```

A node that never passes within the timeout fails with `ActionFailure::Timeout`, carrying the attempts and the last `Blocker`: `NotAttached` with the locator's diagnosis, or `Check` with a `NotActionable` reason (`Detached`, `Hidden`, `NoVisiblePart`, `NotStable`, `Disabled`, `Inert`, `NotEditable`, `PointOutside`, `Covered`, `PossiblyCovered` or `UnannotatedScrim`). The timeout is the harness default, 5 seconds of virtual time, unless the options set one.

```rust
--8<-- "widget-zoo/tests/forms.rs:disabled"
```

Enabled is read from the tree when a source reports it. When none does, the harness moves the pointer over the node and asks the probe which cursor kind each layer was handed (`LayerCursors`, keyed by layer). A disabled iced button sets no pointer cursor, so the probe can tell. That same reading is how a click under an unannotated scrim in a `stack` is caught: the target receives no event, and the action fails with `UnannotatedScrim` instead of clicking something else.

`ActionError` is the error every action returns. Its `action` and `target` name the call and the locator as Rust, `reason` is the `ActionFailure`, and `is_refusal()` says whether the test asked for something icedwright will not do. The other failures are `Refused(ClickRefused)`, `RealClockTooltip`, `NotFocusable`, `StateDidNotChange` (a toggle or `set_value` sent its input and nothing changed), `NotActionable` (a drop target covered by the end of a drag), `StateUnknown`, `NoRange`, `ValueOutOfRange`, `NoTextGeometry`, `BadRange`, `NoOptions`, `NoPointer` and `OtherWindow` (a drag whose target is in another window, which is refused). The [Errors](../reference/errors.md) page has their real text.

## Click separation

iced counts two presses on one widget within 6 px and 300 ms of real time as a double click (`iced_core/src/mouse/click.rs:80`). A test runs faster than a person, so two separate clicks on one spot could merge on one machine and not on another. The harness records every press it sends, as an offset from each node that contains it, and when a new press with the same button would land within `SEPARATION` (6 px) of an earlier one in any of those frames, it moves the press at least 6 px away inside the node's visible part. `ActionReport::nudged_from` says where it would have gone. Every press counts for the rest of the test, because the harness cannot see every widget that counts clicks, so a small target has a fixed budget: a 24 px icon button takes about a dozen clicks. The refusal after that names the presses sent and the target's size; split the clicks across tests or use the keyboard.

```rust
--8<-- "widget-zoo/tests/clicks.rs:separate-clicks"
```

Where the position matters, the press is refused instead: every `Editable` and `RangeValue` role, text with caret geometry, an inferred `text_input` and a canvas. A second click on the same point of a text box returns `ClickRefused::WouldMerge`, whose message tells you to use `focus()` or the keyboard. A double or triple click on a widget that counts clicks with iced's clock returns `ClickRefused::RealClockClickCount`; it works on widgets annotated `.click_clock(ClickClock::Probe)` whose counter reads `icedwright_probe::time::now()`.

## Keys and chords

`chord!(ControlOrMeta + A)` is checked at compile time, so a misspelt key does not build. The same grammar parses at run time with `"Ctrl+Shift+K".parse::<Chord>()`, which returns a `ChordError` with a byte `span()` and a `kind()` from `ChordErrorKind`. A chord is any number of modifiers, then one key: a named key, a letter or digit, a quoted character such as `"é"` (a char literal or raw string fails the build saying so), `Plus` for the `+` key, a physical key written `Code(KeyK)`, or `Key(Shift)` for a key whose name is also a modifier.

`h.keyboard()` gives the `Keyboard` device: `press(chord)`, `down(key)` and `up(key)` for a `Keystroke`, `type_text` through the layout, `insert_text` as one commit, `layout(..)` to change it, and `held()` for the modifiers currently down. A modifier held with `down` stays down until `up`, as in Playwright: every later key and pointer event carries it, `press` resolves its key with it, so Shift held makes `Code(KeyA)` type `A`, and typing reports it while still typing the text given. An action that names its own modifiers, such as `Click::modifiers`, presses only the ones not already held and releases only those. `h.mouse()` gives `Mouse`: `move_to(point, steps)`, `down(button)`, `up(button)`, `click(at, MouseClick)`, `wheel(delta)`, `leave()` and `position()`. `MouseClick` carries only a button, a count and modifiers, since a click at a point has no target for `Click`'s checks, trial, force, timeout or position to apply to. Device input goes to wherever the pointer or focus is, with no actionability checks.

```rust
--8<-- "widget-zoo/tests/keyboard.rs:keyboard"
```

`ControlOrMeta` is Control on Linux and Windows and the logo key on macOS, which winit reports as `Super`. The modifier names, aliases included, are in `MODIFIER_NAMES`: `Shift`, `Ctrl` or `Control`, `Alt` or `Option`, `Meta`, `Super`, `Logo` or `Command`, and `ControlOrMeta`. A `ModifierSet` holds them, with `ModifierSet::only`, `with`, `union`, `has`, `contains`, `is_empty` and `iter`; `Modifier::key` gives a modifier's own `NamedKey` and `Modifier::name` its canonical name. A `Chord` is built with `Chord::new(modifiers, key)` and read back with `modifiers()` and `key()`.

The tables below are generated from the grammar's own lists, the ones `chord!` checks against: each modifier with every name `MODIFIER_NAMES` accepts for it, then every key name. `bare_key_names()` gives the named keys written bare; those whose names are also modifiers are written `Key(..)`; and the physical keys are the `KeyCode` names, written `Code(..)`.

<!-- generated:keys:start -->
| Modifier | Written |
|---|---|
| `ControlOrMeta` | `ControlOrMeta` |
| `Control` | `Ctrl`, `Control` |
| `Alt` | `Alt`, `Option` |
| `Shift` | `Shift` |
| `Meta` | `Meta`, `Super`, `Logo`, `Command` |

| Kind | Names |
|---|---|
| Named keys, bare | `AltGraph`, `CapsLock`, `Fn`, `FnLock`, `NumLock`, `ScrollLock`, `Symbol`, `SymbolLock`, `Hyper`, `Enter`, `Tab`, `Space`, `ArrowDown`, `ArrowLeft`, `ArrowRight`, `ArrowUp`, `End`, `Home`, `PageDown`, `PageUp`, `Backspace`, `Clear`, `Copy`, `CrSel`, `Cut`, `Delete`, `EraseEof`, `ExSel`, `Insert`, `Paste`, `Redo`, `Undo`, `Accept`, `Again`, `Attn`, `Cancel`, `ContextMenu`, `Escape`, `Execute`, `Find`, `Help`, `Pause`, `Play`, `Props`, `Select`, `ZoomIn`, `ZoomOut`, `BrightnessDown`, `BrightnessUp`, `Eject`, `LogOff`, `Power`, `PowerOff`, `PrintScreen`, `Hibernate`, `Standby`, `WakeUp`, `AllCandidates`, `Alphanumeric`, `CodeInput`, `Compose`, `Convert`, `FinalMode`, `GroupFirst`, `GroupLast`, `GroupNext`, `GroupPrevious`, `ModeChange`, `NextCandidate`, `NonConvert`, `PreviousCandidate`, `Process`, `SingleCandidate`, `HangulMode`, `HanjaMode`, `JunjaMode`, `Eisu`, `Hankaku`, `Hiragana`, `HiraganaKatakana`, `KanaMode`, `KanjiMode`, `Katakana`, `Romaji`, `Zenkaku`, `ZenkakuHankaku`, `Soft1`, `Soft2`, `Soft3`, `Soft4`, `ChannelDown`, `ChannelUp`, `Close`, `MailForward`, `MailReply`, `MailSend`, `MediaClose`, `MediaFastForward`, `MediaPause`, `MediaPlay`, `MediaPlayPause`, `MediaRecord`, `MediaRewind`, `MediaStop`, `MediaTrackNext`, `MediaTrackPrevious`, `New`, `Open`, `Print`, `Save`, `SpellCheck`, `Key11`, `Key12`, `AudioBalanceLeft`, `AudioBalanceRight`, `AudioBassBoostDown`, `AudioBassBoostToggle`, `AudioBassBoostUp`, `AudioFaderFront`, `AudioFaderRear`, `AudioSurroundModeNext`, `AudioTrebleDown`, `AudioTrebleUp`, `AudioVolumeDown`, `AudioVolumeUp`, `AudioVolumeMute`, `MicrophoneToggle`, `MicrophoneVolumeDown`, `MicrophoneVolumeUp`, `MicrophoneVolumeMute`, `SpeechCorrectionList`, `SpeechInputToggle`, `LaunchApplication1`, `LaunchApplication2`, `LaunchCalendar`, `LaunchContacts`, `LaunchMail`, `LaunchMediaPlayer`, `LaunchMusicPlayer`, `LaunchPhone`, `LaunchScreenSaver`, `LaunchSpreadsheet`, `LaunchWebBrowser`, `LaunchWebCam`, `LaunchWordProcessor`, `BrowserBack`, `BrowserFavorites`, `BrowserForward`, `BrowserHome`, `BrowserRefresh`, `BrowserSearch`, `BrowserStop`, `AppSwitch`, `Call`, `Camera`, `CameraFocus`, `EndCall`, `GoBack`, `GoHome`, `HeadsetHook`, `LastNumberRedial`, `Notification`, `MannerMode`, `VoiceDial`, `TV`, `TV3DMode`, `TVAntennaCable`, `TVAudioDescription`, `TVAudioDescriptionMixDown`, `TVAudioDescriptionMixUp`, `TVContentsMenu`, `TVDataService`, `TVInput`, `TVInputComponent1`, `TVInputComponent2`, `TVInputComposite1`, `TVInputComposite2`, `TVInputHDMI1`, `TVInputHDMI2`, `TVInputHDMI3`, `TVInputHDMI4`, `TVInputVGA1`, `TVMediaContext`, `TVNetwork`, `TVNumberEntry`, `TVPower`, `TVRadioService`, `TVSatellite`, `TVSatelliteBS`, `TVSatelliteCS`, `TVSatelliteToggle`, `TVTerrestrialAnalog`, `TVTerrestrialDigital`, `TVTimer`, `AVRInput`, `AVRPower`, `ColorF0Red`, `ColorF1Green`, `ColorF2Yellow`, `ColorF3Blue`, `ColorF4Grey`, `ColorF5Brown`, `ClosedCaptionToggle`, `Dimmer`, `DisplaySwap`, `DVR`, `Exit`, `FavoriteClear0`, `FavoriteClear1`, `FavoriteClear2`, `FavoriteClear3`, `FavoriteRecall0`, `FavoriteRecall1`, `FavoriteRecall2`, `FavoriteRecall3`, `FavoriteStore0`, `FavoriteStore1`, `FavoriteStore2`, `FavoriteStore3`, `Guide`, `GuideNextDay`, `GuidePreviousDay`, `Info`, `InstantReplay`, `Link`, `ListProgram`, `LiveContent`, `Lock`, `MediaApps`, `MediaAudioTrack`, `MediaLast`, `MediaSkipBackward`, `MediaSkipForward`, `MediaStepBackward`, `MediaStepForward`, `MediaTopMenu`, `NavigateIn`, `NavigateNext`, `NavigateOut`, `NavigatePrevious`, `NextFavoriteChannel`, `NextUserProfile`, `OnDemand`, `Pairing`, `PinPDown`, `PinPMove`, `PinPToggle`, `PinPUp`, `PlaySpeedDown`, `PlaySpeedReset`, `PlaySpeedUp`, `RandomToggle`, `RcLowBattery`, `RecordSpeedNext`, `RfBypass`, `ScanChannelsToggle`, `ScreenModeNext`, `Settings`, `SplitScreenToggle`, `STBInput`, `STBPower`, `Subtitle`, `Teletext`, `VideoModeNext`, `Wink`, `ZoomToggle`, `F1`, `F2`, `F3`, `F4`, `F5`, `F6`, `F7`, `F8`, `F9`, `F10`, `F11`, `F12`, `F13`, `F14`, `F15`, `F16`, `F17`, `F18`, `F19`, `F20`, `F21`, `F22`, `F23`, `F24`, `F25`, `F26`, `F27`, `F28`, `F29`, `F30`, `F31`, `F32`, `F33`, `F34`, `F35` |
| Named keys that are also modifiers | `Key(Alt)`, `Key(Control)`, `Key(Shift)`, `Key(Meta)`, `Key(Super)` |
| Physical keys | `Code(Backquote)`, `Code(Backslash)`, `Code(BracketLeft)`, `Code(BracketRight)`, `Code(Comma)`, `Code(Digit0)`, `Code(Digit1)`, `Code(Digit2)`, `Code(Digit3)`, `Code(Digit4)`, `Code(Digit5)`, `Code(Digit6)`, `Code(Digit7)`, `Code(Digit8)`, `Code(Digit9)`, `Code(Equal)`, `Code(IntlBackslash)`, `Code(IntlRo)`, `Code(IntlYen)`, `Code(KeyA)`, `Code(KeyB)`, `Code(KeyC)`, `Code(KeyD)`, `Code(KeyE)`, `Code(KeyF)`, `Code(KeyG)`, `Code(KeyH)`, `Code(KeyI)`, `Code(KeyJ)`, `Code(KeyK)`, `Code(KeyL)`, `Code(KeyM)`, `Code(KeyN)`, `Code(KeyO)`, `Code(KeyP)`, `Code(KeyQ)`, `Code(KeyR)`, `Code(KeyS)`, `Code(KeyT)`, `Code(KeyU)`, `Code(KeyV)`, `Code(KeyW)`, `Code(KeyX)`, `Code(KeyY)`, `Code(KeyZ)`, `Code(Minus)`, `Code(Period)`, `Code(Quote)`, `Code(Semicolon)`, `Code(Slash)`, `Code(AltLeft)`, `Code(AltRight)`, `Code(Backspace)`, `Code(CapsLock)`, `Code(ContextMenu)`, `Code(ControlLeft)`, `Code(ControlRight)`, `Code(Enter)`, `Code(SuperLeft)`, `Code(SuperRight)`, `Code(ShiftLeft)`, `Code(ShiftRight)`, `Code(Space)`, `Code(Tab)`, `Code(Convert)`, `Code(KanaMode)`, `Code(Lang1)`, `Code(Lang2)`, `Code(Lang3)`, `Code(Lang4)`, `Code(Lang5)`, `Code(NonConvert)`, `Code(Delete)`, `Code(End)`, `Code(Help)`, `Code(Home)`, `Code(Insert)`, `Code(PageDown)`, `Code(PageUp)`, `Code(ArrowDown)`, `Code(ArrowLeft)`, `Code(ArrowRight)`, `Code(ArrowUp)`, `Code(NumLock)`, `Code(Numpad0)`, `Code(Numpad1)`, `Code(Numpad2)`, `Code(Numpad3)`, `Code(Numpad4)`, `Code(Numpad5)`, `Code(Numpad6)`, `Code(Numpad7)`, `Code(Numpad8)`, `Code(Numpad9)`, `Code(NumpadAdd)`, `Code(NumpadBackspace)`, `Code(NumpadClear)`, `Code(NumpadClearEntry)`, `Code(NumpadComma)`, `Code(NumpadDecimal)`, `Code(NumpadDivide)`, `Code(NumpadEnter)`, `Code(NumpadEqual)`, `Code(NumpadHash)`, `Code(NumpadMemoryAdd)`, `Code(NumpadMemoryClear)`, `Code(NumpadMemoryRecall)`, `Code(NumpadMemoryStore)`, `Code(NumpadMemorySubtract)`, `Code(NumpadMultiply)`, `Code(NumpadParenLeft)`, `Code(NumpadParenRight)`, `Code(NumpadStar)`, `Code(NumpadSubtract)`, `Code(Escape)`, `Code(Fn)`, `Code(FnLock)`, `Code(PrintScreen)`, `Code(ScrollLock)`, `Code(Pause)`, `Code(BrowserBack)`, `Code(BrowserFavorites)`, `Code(BrowserForward)`, `Code(BrowserHome)`, `Code(BrowserRefresh)`, `Code(BrowserSearch)`, `Code(BrowserStop)`, `Code(Eject)`, `Code(LaunchApp1)`, `Code(LaunchApp2)`, `Code(LaunchMail)`, `Code(MediaPlayPause)`, `Code(MediaSelect)`, `Code(MediaStop)`, `Code(MediaTrackNext)`, `Code(MediaTrackPrevious)`, `Code(Power)`, `Code(Sleep)`, `Code(AudioVolumeDown)`, `Code(AudioVolumeMute)`, `Code(AudioVolumeUp)`, `Code(WakeUp)`, `Code(Meta)`, `Code(Hyper)`, `Code(Turbo)`, `Code(Abort)`, `Code(Resume)`, `Code(Suspend)`, `Code(Again)`, `Code(Copy)`, `Code(Cut)`, `Code(Find)`, `Code(Open)`, `Code(Paste)`, `Code(Props)`, `Code(Select)`, `Code(Undo)`, `Code(Hiragana)`, `Code(Katakana)`, `Code(F1)`, `Code(F2)`, `Code(F3)`, `Code(F4)`, `Code(F5)`, `Code(F6)`, `Code(F7)`, `Code(F8)`, `Code(F9)`, `Code(F10)`, `Code(F11)`, `Code(F12)`, `Code(F13)`, `Code(F14)`, `Code(F15)`, `Code(F16)`, `Code(F17)`, `Code(F18)`, `Code(F19)`, `Code(F20)`, `Code(F21)`, `Code(F22)`, `Code(F23)`, `Code(F24)`, `Code(F25)`, `Code(F26)`, `Code(F27)`, `Code(F28)`, `Code(F29)`, `Code(F30)`, `Code(F31)`, `Code(F32)`, `Code(F33)`, `Code(F34)`, `Code(F35)` |
<!-- generated:keys:end -->

Names are case-sensitive: `enter` is an unknown name, and the error suggests `Enter`. An iced key code with no icedwright equivalent converts to `UnsupportedKeyCode`.

The functions behind the macro are public in `icedwright_types::input::grammar`: `parse_chord`, `parse_keystroke`, `modifier_named` and `bare_key_names`.

## Layouts

Typing goes through a `KeyboardLayout`, which maps each character to the physical key and `Level` (base, Shift, AltGr, Shift and AltGr) that types it. The built-in layouts are `KeyboardLayout::uk()`, `us()`, `de()`, `fr()` and `ru()`, and the default is `uk()`. Characters a layout cannot type are sent as an input method commit.

```rust
--8<-- "widget-zoo/tests/keyboard.rs:layout"
```

A Latin letter in a chord on a layout without it presses the letter's QWERTY key (`qwerty_code` finds it), so `ControlOrMeta+C` under `ru()` sends the Cyrillic character on `KeyC`, as a real Russian keyboard does. `ControlText` decides what text a printable key carries while Control is held: `ControlText::None`, as Wayland and Windows send, or `ControlText::Ascii`, the control character X11 sends, set with `KeyboardLayout::control_text`.

## Input methods

`fill` uses one commit, so it types any script. For a test of the composition itself, `h.ime()` gives the `Ime` device: `open()`, `preedit(text, cursor)`, `commit(text)`, `close()`, and `compose(steps, result)`, which runs them in order. `requested()` returns the input method the focused widget last asked for. When a window's widgets asked for none, `fill` types key by key instead. winit sends input method events only after a widget has enabled the input method, so every `Ime` call fails with `ActionFailure::ImeNotEnabled`, naming the window, until the focused window's widgets have asked for one; focus a text field first.

```rust
--8<-- "widget-zoo/tests/keyboard.rs:ime"
```

## Scrolling

An action scrolls every ancestor scrollable until its node is in view, innermost first, and `ActionReport::scrolls` lists what it did. `scroll_into_view()` does only that, and `scroll(delta)` sends one wheel scroll at the node, closed with a button release (`GESTURE_END`) so iced's scroll transaction never stays open on real time.

```rust
--8<-- "widget-zoo/tests/scrolling.rs:scroll-into-view"
```

The remote client scrolls into view too, with wheel scrolls at each scrollable, as [Driving a running app](driving-a-running-app.md) describes.

## The pure half

Everything above that decides rather than sends lives in `icedwright-check`, so the [remote client](driving-a-running-app.md) acts exactly as the harness does. Tool authors can call it directly.

In `icedwright_check::actionability`, `check(frames, path, request)` takes `Frames` (the current and previous trees and the `LayerCursors` readings, built with `LayerCursors::new`, `with`, `insert` and read with `get` and `layer_at_depth`) and an `ActionRequest` (`ActionRequest::new(kind)`, `at(point)`, `force()`, read back with `kind()` and `position()`), and returns `Ready { point, enabled }`, where `Enabled` says whether a source reported the state or the pointer probe must decide. `confirm_pointer` is the second stage, reading the `Interaction` a layer was handed against `expected_interaction(role)`, and `DecidedBy` says whether a state source or the pointer probe ruled. `visible_part` is the node's bounds clipped by its scrollables, and `obscured_by` returns a `Cover`: `Clear`, `Covered(path)` or `PossiblyCovered`.

In `icedwright_check::clicks`, `PressHistory::new()` holds every `RecordedPress` (`RecordedPress::at(tree, window, button, point)`), added with `record` and listed with `presses`, and `conflict` finds an earlier press closer than its `separation` in some `Frame`; that is 6 px, or 6 px times the scale given to `PressHistory::for_widget_scale`, which the harness builds from `HarnessConfig::max_widget_scale` (window, scrollable content or node offset, with `ContentPoint` for content coordinates). `place_press` returns a `Placement` or a `ClickRefused` with its `MergeReason`. `position_matters(node)` is the rule for refusing rather than moving, and `multi_click_allowed` refuses a multi-click by its `RealCounter`.

In `icedwright_check::input`, a `Gesture` (move, click, drag, wheel, leave, chord, type, commit, compose) becomes iced events, one batch per frame, through `gesture_events(gesture, from, held, layout)`, where `held` is the `ModifierSet` already down. In `icedwright_check::scroll`, `scroll_into_view(node, ScrollAlign)` returns the `ScrollStep`s, innermost first, and `ScrollStep::end_anchored` gives the offset for a scrollable anchored to its end.

In `icedwright_check::slider`, `Range::of(node)` reads a node's `Range` (now, min, max and step), `Range::admits` says whether a value is inside it and on its step, and `Range::fraction` is how far along an even track a value sits. `KeyWalk::new(range, target)` is the keyboard walk `set_value` takes on a focusable slider: `KeyWalk::next(now)` is given each value read back and returns a `Walk`, either `Reached`, `Press(key)` or `Stuck`. `reads(now, wanted)` compares a value read back with the one asked for, allowing for rounding.
