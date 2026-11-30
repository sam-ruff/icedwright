---
title: widget-zoo
description: What the app demonstrates and which guides use it.
---

# widget-zoo

`widget-zoo` puts the built-in iced 0.14 widgets on four pages, mostly unannotated, so its tests pin down what icedwright can and cannot see in plain iced. A fifth page, steps, holds two focusable sliders of the app's own whose steps sit unevenly along the track, one annotated with its step and one without, for `set_value`'s keyboard path. The widgets page shows every built-in widget as iced draws it. The forms page draws each common control twice, plain and annotated with `semantic(..)`, under the test ids `Ids::Plain` and `Ids::Annotated`, so a test can compare what inference gives with what an annotation adds. The scrolling page nests scrollables, and the clicks page holds a text input and a counter button.

The plain twins are the point. A plain iced button reports itself as a container holding its label, so it is a `text` node with no button role, and a locator by role finds nothing; the error says which annotation would fix it.

```rust
--8<-- "widget-zoo/tests/inference.rs:plain-button"
```

A plain checkbox is a text node too, and radio, toggler, slider and pick list report no node at all. The suite's YAML snapshot of the widgets page is the inference table, checked on every run, and the [Roles and states](../reference/roles-and-states.md) page says what each widget becomes. The annotated twins answer what the plain ones cannot: a plain button's disabled state is unknown, while its twin's is reported.

The suites cover most of [Clicking and typing](../guides/clicking-and-typing.md): `fill`, `press_sequentially`, `check`, `press_toggle`, `set_value`, `focus`, click separation and the double-click refusal on the clicks page, keyboard layouts and input method composition, and scrolling into view through two nested scrollables. `select_option` on the annotated pick list fails with `NoOptions`, because iced's pick list menu reports nothing to the tree. The real error messages on the [Errors](../reference/errors.md) page come from this app, and so do the custom matcher, soft expectations and message log in [Assertions](../guides/assertions.md).

A zero-delay `tooltip` opens in the event that hovers it, so twenty fresh harnesses hovering it draw the same frames; iced's tooltip overlay reports nothing to the tree, so the test compares pixels. The audit suite finds the plain "Enabled" button with the pointer probe, which [Accessibility audits](../guides/accessibility-audits.md) describes.

```sh
cargo nextest run -p examples-widget-zoo
cargo run -p examples-widget-zoo
```
