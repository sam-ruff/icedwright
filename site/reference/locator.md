---
title: Locator
description: Locator, Handle, RoleKind, the role types and their capability traits, scoping and filters.
---

# Locator

`icedwright-locator` holds `Locator<R>`, the pure description of a query, and the engine that resolves one against a `SemanticTree`. It reads nothing but the tree, so the harness, the remote client, studio and the MCP server share it. Most tests use it through `icedwright`, which re-exports the types below and binds a locator to the harness as a `Handle`. Full signatures are on [docs.rs](https://docs.rs/icedwright-locator).

## `Locator` and `Handle`

`Locator<R: RoleKind = AnyRole>` is a list of steps, evaluated afresh against each tree. It holds no node and no harness, so it is `Clone`, comparable and reusable: `h.locate(&save)` binds it to a harness as a `Handle<'_, P, R>`, which carries the actions and is what `expect` takes. Every locator prints as a selector string through `Display` and parses back through `FromStr`, and the two round-trip ([Selectors](selectors.md)). `to_rust_string(receiver)` prints it as the Rust that builds it, which failure reports and the recorder use.

The role type `R` decides what the locator and its handle can do. `get_by_role(role::CheckBox)` is a `Locator<role::CheckBox>`, which offers `.checked(..)` because `CheckBox: Checkable`; a `Locator<role::Button>` does not. `AnyRole` is the role of queries that cannot know it. `any_role()` erases the type, `into_role::<R2>()` narrows an `AnyRole` locator and is checked when it resolves, and `try_into_role::<R2>()` recovers the type of a parsed locator whose last scope step is `role=r2`.

## Constructors

The free functions start a locator from the window roots, and the same names on a locator or handle search inside each match:

- `get_by_role(role)` takes a role type; `get_by_role_dyn(Role)` takes the runtime enum and returns `Locator<AnyRole>`, for roles that arrive at run time.
- `get_by_text(m)`, `get_by_label(m)`, `get_by_placeholder(m)` and `get_by_tooltip(m)` take anything that converts into a `TextMatch`.
- `get_by_test_id(id)` takes a typed id that implements `IntoTestId`, which `#[derive(TestId)]` writes, or a plain string. `TestId` is the trait the derive implements.
- `get_by_widget_id(s)` matches an iced `widget::Id` made with `Id::new(s)`.
- `of_type(kind)` matches a node's kind, such as `text_input`, `scrollable` or `iced_cube::tree`.
- `page()` is the window roots themselves, a `Locator<role::Window>`; the steps after it search inside. `page().name("Settings")` picks a window by title. Later in a chain, `locator(page())` steps up from each match to its window's root.

`IntoLocator<R>` is what methods taking another locator accept: a `Locator<R>`, a `&Locator<R>`, or a `&str`, which means `get_by_text` of that whole text.

## `Scope`

`Scope` is the trait that gives `Locator` and `Handle` the same builder methods, so a chain reads the same on either. Constraints attach to the last scope step: `name`, `description`, `disabled`, `focused`, `current`, `include_hidden`, `has_state(StateName, StateValue)`, and the capability-gated `checked`, `pressed`, `expanded`, `selected` and `level`. Scope steps search descendants: the `get_by_*` methods, `of_type` and `locator(inner)`. Refinements keep a subset: `filter(Filter)`, `filter_has_text`, `and`, and the layout relations `right_of`, `left_of`, `above`, `below`, `near` and `near_within`, whose distance is a `Logical` value in logical pixels. Picks keep one: `first`, `last` and `nth`.

`Filter` is built by `has_text(m)`, `has_not_text(m)`, `has(locator)`, `has_not(locator)` and `visible(bool)`. `or` adds the other side's matches and needs both sides to share a role type; erase both with `any_role()` to mix them. Its other side searches from where the whole locator does, so inside `has(..)` it looks only within each candidate.

## `TextMatch`

A bare `&str` converts into a whole-text match: case-sensitive, with whitespace trimmed and collapsed on both sides. `TextMatch::contains(..)` is a substring, `TextMatch::regex(..)` a pattern for the `regex` crate, `TextMatch::try_regex(..)` the same checked up front, and `TextMatch::exact(..)` a whole match you can then make `.ignore_case()`. `.preserve_whitespace()` turns normalisation off. A regex that does not compile is kept and fails resolution with `Error::BadPattern`.

## Roles and states

The locator re-exports the shared role and state types from `icedwright-types`: the `role` module of role types, the runtime `Role` enum, `RoleKind` (every role type and `AnyRole`), `RoleType` (concrete roles only), `Untyped` (`AnyRole` alone), and `StateName`, `StateValue` and `Checked` for state constraints. [Roles and states](roles-and-states.md) lists them.

## Resolving

`resolve(tree, locator)` is strict: one `NodeId`, or an `Error`. `resolve_all(tree, locator)` returns a `Resolution` with every match in order and a `StepTrace` per step, saying how many nodes it kept and how many an `as-role` step dropped. `query(tree, locator)` returns the matches as `NodePath`s for tools that work across snapshots. `resolve_with` and `resolve_all_with` take a `TreeIndex`, which caches normalised names and text so a retrying assertion over one frame does not recompute them. `Locator::count(tree)` and `Locator::all(tree)` are the non-strict forms on the locator itself.

## Errors and diagnosis

`Error` is the crate's one error type, folded into `icedwright::Error`:

| Variant | When |
|---|---|
| `NotFound` | nothing matched; carries the `Diagnosis` |
| `Ambiguous` | more than one node matched; lists each as a `MatchSummary` (path, role, name, bounds, states) and offers suggestions, plus the whole-name form when a contains or case-insensitive name caused it |
| `RoleMismatch` | an `as-role` step or `try_into_role` met another role |
| `BadPattern` | a regex did not compile |
| `Parse` | a selector string could not be read; wraps a `ParseError` |

`diagnose(tree, locator)` explains an empty result. Its `Diagnosis` names the step that emptied the set and lists `NearMiss` values, each with a path, a locator for it, a similarity and a `NearMissKind`: `SimilarName`, `OtherRole`, `TextOnly`, `Hidden`, `Inert`, `OutOfScope`, `StateUnknown`, `StateDiffers` or `RoleMismatch`. A name below 0.6 similarity is not offered.

## Suggestions

`suggest(tree, path)` returns every locator that resolves to exactly that node, best first, as `Suggestion` values with the `SuggestRule` that made each: `TestId`, `RoleName`, `Label`, `Placeholder`, `Tooltip`, `Text`, `Scoped` (inside the nearest named landmark) or `Structural` (with `nth`, which carries a warning because it breaks when the order changes). Ambiguity errors show the first two, the inspector shows them all, and the recorder takes the first.

[Finding widgets](../guides/finding-widgets.md) shows these in tests.
