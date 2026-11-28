---
title: Finding widgets
description: Typed roles, names, labels, typed test ids, scoping, filters, strictness and locator errors.
---

# Finding widgets

Find a widget the way a person would describe it: `h.get_by_role(role::Button).name("Delete")` is the Delete button, `h.get_by_text("Buy milk")` is the smallest node whose text is exactly "Buy milk", and `h.get_by_test_id(Ids::TodoList)` is the node your view tagged with that id. Each call returns a `Handle`, which is a `Locator` bound to the harness. Nothing is looked up until the handle acts or an `expect` reads it, and then it is resolved against a fresh tree, strictly: exactly one node, or an error that lists every match.

But a role is only there when something reports it. A text input, a text editor, text and a scrollable are inferred from plain iced widgets; a plain `button` is not, so `get_by_role(role::Button)` finds nothing until the button is annotated. [Annotating your app](annotating-your-app.md) shows the one-line fix.

## The queries

| Query | Finds a node when |
|---|---|
| `get_by_role(role::X)` | its role is `X`; add `.name(..)` for its accessible name |
| `get_by_text(m)` | its text content matches, and no child's text also matches |
| `get_by_label(m)` | it is a form control named by a label |
| `get_by_placeholder(m)` | its placeholder matches, or it is an unannotated text input still showing that placeholder |
| `get_by_tooltip(m)` | its tooltip matches |
| `get_by_test_id(id)` | its test id is exactly `id` |
| `get_by_widget_id(s)` | its iced `widget::Id` is `Id::new(s)` |
| `of_type(k)` | its kind prints as `k`, such as `text_input` or `scrollable` |

Every query skips hidden nodes and nodes behind a modal dialog unless `.include_hidden(true)` is set. Nodes scrolled out of view still match, because actions scroll to them.

Text matching is exact by default, which is not what Playwright does. A bare `&str` means the whole text after trimming and collapsing whitespace, case-sensitive, in every API: `name("Save")` never matches "Save as template". Use `TextMatch::contains("Save")` for a substring, `TextMatch::regex(r"^\d+ items$")` for a pattern, and `.ignore_case()` on either. This plain-build test finds everything by its text:

```rust
--8<-- "todo/tests/plain.rs:by-text"
```

## Typed test ids

Where names repeat or change with the locale, give the widget a test id. Ids are an enum the app derives, used by `.test_id(..)` in the view and by `get_by_test_id(..)` in tests, so a misspelt variant does not compile:

```rust
--8<-- "todo/src/lib.rs:ids"
```

`Ids::TodoList` is the id `todo-list`, and the first row's `Ids::Delete(..)` is `delete-1`, from the `#[test_id("delete-{0}")]` template. Plain strings still work for ids built at run time.

## Scoping and filters

Chaining a query onto a handle searches inside each match, so the Delete button in one row is the row's locator followed by `.get_by_role(role::Button).name("Delete")`. `filter` keeps the matches a `Filter` accepts: `has_text(..)` and `has_not_text(..)` for text content, `has(..)` and `has_not(..)` for a locator found inside, and `visible(..)` for whether the node is drawn at all. A row's text is its title and "Delete", so this test filters with `TextMatch::contains`:

```rust
--8<-- "todo/tests/annotated.rs:scoped-row"
```

`first()`, `last()` and `nth(i)` pick one match by order, and `and(..)` and `or(..)` intersect and join two locators. Picking by position breaks when the order changes, so prefer a scope.

## Strictness

An action or a single-node assertion needs exactly one node. When two match, the error lists both, with their paths and bounds, and suggests a locator for the first; nothing is clicked. The list has two rows with a Delete button each:

```rust
--8<-- "todo/tests/annotated.rs:strict"
```

Counting matches is not strict: `expect(handle).to_have_count(2)` and `handle.count()` take every match.

## Narrowing a role

Queries that cannot know the role, such as `get_by_text` and `get_by_test_id`, return a handle of `AnyRole`, which has only the actions every role has. `.into_role::<role::CheckBox>()` narrows it, and the check that the node really is a checkbox happens when the handle resolves. The node may be the text itself or its content-named ancestor, so a checkbox's label narrows to the checkbox:

```rust
--8<-- "todo/tests/annotated.rs:into-role"
```

Assigning an `AnyRole` locator where a button is wanted is a type error:

```rust
--8<-- "icedwright-locator/tests/compile_fail/text_is_not_a_button.rs"
```

```text
--8<-- "icedwright-locator/tests/compile_fail/text_is_not_a_button.stderr"
```

## Layout

`right_of`, `left_of`, `above` and `below` keep matches on that side of an anchor, nearest first, and require the two to overlap on the other axis, so an unrelated control at the far edge of the window does not count. `near(..)` and `near_within(..)` keep matches within a distance in logical pixels. The todo app puts its input beside its label on a wide window and below it on a phone:

```rust
--8<-- "todo/tests/annotated.rs:layout"
```

## When nothing matches

A locator that finds nothing fails with the step that emptied the match and the nearest misses: the right role with a similar name, the right name with another role, a node that is hidden, behind a modal or outside the scope, or one whose state no source reports. For a plain button, the error says the text was found on a text node and that built-in iced buttons report as containers. The [Locator](../reference/locator.md) reference has every type, [Selectors](../reference/selectors.md) the string form of the same queries, and [Roles and states](../reference/roles-and-states.md) every role you can ask for.
