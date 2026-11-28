---
title: todo
description: What the app demonstrates and which guides use it.
---

# todo

`examples/todo` is a todo list built from plain iced 0.14 widgets that can be drawn two ways: `Annotations::Off` shows exactly what iced reports, and `Annotations::On` wraps the same widgets with roles, names, states and test ids. The pair makes it the example for what inference finds on its own and what one line of annotation adds. It has a text input with the placeholder "What needs doing?", an Add button, filter toggles, a Sort pick list, a list of rows with a checkbox and a Delete button each, a confirmation dialog marked modal, and a "Saved" toast that stays up for three seconds.

```rust
--8<-- "todo/src/lib.rs:program"
```

`program` takes a `Box<dyn Store>`, the app's own trait for where the list is kept, with an in-memory store and a file store beside it. Loading and saving run as named tasks (`LoadTodos` and `SaveTodos`, declared with `task_name!` in `store.rs`), so tests hold and answer them.

The suites cover:

- the plain build, found by placeholder and text, and the error a role lookup gives for a plain button (`plain.rs`, `first_test.rs`);
- the annotated build by role and typed test id, strictness on the repeated Delete buttons, scoping to a row, the modal dialog and layout relations at two widths (`annotated.rs`);
- every selector form, parsed and built (`selectors.rs`);
- held and failed saves, the toast on virtual time, and a file store in a temporary directory (`saving.rs`);
- the tree pinned as YAML, semantic snapshots and the layout at phone and desktop widths (`tree.rs`, `semantic.rs`, `layout.rs`);
- a full failure report from a child process, with its screenshot and trace (`report.rs`);
- an audit and message coverage (`audit.rs`).

[Your first test](../first-test.md) walks through `first_test.rs`. [Finding widgets](../guides/finding-widgets.md) and [Selectors](../reference/selectors.md) take their samples from the annotated suites, and [How it works](../how-it-works.md) shows the tree.
