---
title: faults
description: What the app demonstrates and which guides use it.
---

# faults

`examples/faults` is a small list editor with nine faults planted behind flags in its `Faults` set, so a test can build the app with one fault and again without it and compare the two. Its tests prove that each audit rule and each refusal finds what it claims to, and that the same control built correctly passes.

| Flag | What goes wrong | Found by |
|---|---|---|
| `LOW_CONTRAST` | a grey label at 4.48:1 on white | `text-contrast` |
| `UNNAMED_ICON` | an icon-only button with no name | `unlabelled-control` |
| `SMALL_TARGET` | a 16 by 16 "Info" button | nothing: it sits 8px from its neighbours, which meets WCAG 2.5.8's spacing exception |
| `DUPLICATE_NAMES` | two buttons named "Delete" in one row | `duplicate-name` |
| `PLAIN_BUTTON` | an unannotated iced button | `unannotated-control`, through the pointer probe |
| `TAB_NOT_WIRED` | Tab moves focus nowhere | `tab-moves-focus` |
| `UNDO_PANIC` | a second Undo after one change panics in `update` | clicking Add, Undo, Undo, or exploration |
| `LIGHT_THEME` | the theme is hard-coded light | nothing yet: the harness has no diagnostic for a dark combination that rendered light |
| `UNANNOTATED_SCRIM` | a dialog's scrim inside a `stack` with no `role::Scrim` | a click behind it, which fails naming the gap |

The small target is the one planted fault the audit does not report, and the test says so. The light-theme fault has no test yet.

## The scrim

Inference cannot see a scrim made with `opaque` inside a `stack`, because `opaque` reports nothing to the tree. So with the dialog open, a click on a button behind it looks possible from the tree, and only the pointer probe shows that nothing under the pointer would take the press. The action fails with an error naming `role::Scrim` as the annotation that would fix it:

```rust
--8<-- "faults/tests/scrim.rs:scrim"
```

With `Click::new().force()` the press is sent anyway, and its report shows the scrim captured it and no message arrived. The same dialog with the scrim annotated fails as covered, and passes once it closes.

## Guides that use it

[Accessibility audits](../guides/accessibility-audits.md) shows the contrast finding with its measurement, and [Exploring and coverage](../guides/exploring-and-coverage.md) finds the planted panic. Run its tests with:

```sh
cargo nextest run -p examples-faults
```
