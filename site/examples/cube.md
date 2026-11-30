---
title: cube
description: What the app demonstrates and which guides use it.
---

# cube

`examples/cube` is a document library built from iced-cube 0.0.23 components: a sidebar with four sections (Library, Controls, Rows and Reading), a lazy tree, document tabs, menus, a command palette, toasts, a split pane, a 500-row virtual list and selectable text. Its tests cover what an app built on a component library meets, and they show the gaps as much as the features.

The tests turn on iced-cube's `icedwright` feature from the example's dev-dependencies, so the components report their own roles and states: the sidebar's sections are links, the menus' rows are menu items, the select's options are list options and the confirmation dialog has a modal scrim. The app's own `semantic(..)` wrappers add the names and test ids only it knows, such as "Sections" for the sidebar, and annotate what it builds itself, such as the library tree. The selection area counts clicks on the probe's clock under the feature, so a double click on the reading page selects a word.

## What its tests show

The library tree loads children through a named task, `LoadChildren`, so a test holds it and sees the row as busy, then releases it. Its YAML, kept as an inline `insta` snapshot, shows what a reordering drag leaves in the tree:

```rust
--8<-- "cube/tests/tree.rs:drag-yaml"
```

Every component has a typed test id from the app's `Ids` enum, and a partial template checks the tree's four roots in order without listing anything else:

```rust
--8<-- "cube/tests/semantics.rs:template"
```

The controls page holds a select, a title field with a validation error, a popover that covers the select, and a plain iced dialog built from `stack` and `opaque`, which leaves the controls behind it inert. A tree row's context menu opens iced-cube's own "Archive" confirmation dialog, which reports itself as modal, so a click behind it fails as `Inert`. The rows page keeps only the visible rows of its virtual list in the tree, and a test scrolls to a row far down and clicks it.

The same suite has the audit tests for the controls page, including one that records what iced-cube 0.0.23's sidebar still lacks: it takes keyboard focus from a press, not from Tab, so `keyboard-reachable` reports its links. It also has the component tests that mount the tabs, the tree and the select on their own. Since `Message` derives `Messages`, the tests can also ask which variants were never sent.

## Guides that use it

[Component tests](../guides/component-tests.md) mounts its components, [Accessibility audits](../guides/accessibility-audits.md) audits its controls page, [Snapshots](../guides/snapshots.md) matches its tree against a template, and [Exploring and coverage](../guides/exploring-and-coverage.md) reads its message coverage. Run its tests with:

```sh
cargo nextest run -p examples-cube
```
