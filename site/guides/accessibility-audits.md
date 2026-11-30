---
title: Accessibility audits
description: Missing names, contrast, target size and keyboard reach, checked in tests.
---

# Accessibility audits

`Audit::wcag22_aa().assert(&mut h)?` checks the running app against 13 rules mapped to WCAG 2.2 success criteria: names, contrast measured on the rendered frame, focus order and visibility found by walking focus, target size, and duplicate names. It lives in the `icedwright-audit` crate, which you add as a dev-dependency beside `icedwright`.

```rust
--8<-- "cube/tests/audit.rs:assert"
```

The `cube` example audits only its page, a region it annotates for each section, because the rest of the window has a known gap: iced-cube 0.0.23's sidebar takes keyboard focus from a press inside it and not from Tab, so `keyboard-reachable` reports its links. Another test in the same file expects exactly those four findings, so it fails once iced-cube fixes the sidebar.

The audit sees what the semantic tree sees, so its reach depends on your annotations. In iced 0.14 a plain button reports itself as a container and radios, togglers, sliders and pick lists report nothing at all, so the name, keyboard and target rules cannot check them. The report counts those roleless nodes, and `probe_pointer(true)` finds the ones that show a pointer cursor on hover. Plain iced buttons, checkboxes and togglers also cannot take keyboard focus yet (the `button-focus` change on the [Status](../status.md) page), so an app built from them fails `keyboard-reachable` until it allows that rule.

## The rules

<!-- generated:audit:start -->
| Rule | Id | Level | WCAG | Finds | Reads |
|---|---|---|---|---|---|
| `Rule::UnlabelledControl` | `unlabelled-control` | error | 4.1.2 | an interactive node with an empty accessible name, such as an icon-only button | the semantic tree |
| `Rule::UnannotatedControl` | `unannotated-control` | warning | 4.1.2 | a node with no interactive role that sets a pointer cursor on hover, which is how a plain iced button looks to the audit | pointer readings, from probe_pointer |
| `Rule::PlaceholderOnlyLabel` | `placeholder-only-label` | warning | 3.3.2 | an editable node whose only name comes from its placeholder | the semantic tree |
| `Rule::TextContrast` | `text-contrast` | error | 1.4.3 | text below 4.5:1, or 3:1 for large text (24px) | a rendered frame |
| `Rule::ControlContrast` | `control-contrast` | warning | 1.4.11 | a control's boundary or fill against its surroundings below 3:1 | a rendered frame |
| `Rule::ContrastIndeterminate` | `contrast-indeterminate` | warning | 1.4.3 | text over a background the audit cannot resolve to one colour, such as an image or gradient | a rendered frame |
| `Rule::KeyboardReachable` | `keyboard-reachable` | error | 2.1.1 | an interactive node with no entry in the focus chain | a focus walk |
| `Rule::TabMovesFocus` | `tab-moves-focus` | error | 2.1.1 | pressing Tab does not move focus while the chain has entries | a Tab press and a focus walk |
| `Rule::FocusOrder` | `focus-order` | warning | 2.4.3 | the focus chain runs against reading order among siblings of one container | a focus walk |
| `Rule::FocusVisible` | `focus-visible` | error | 2.4.7 | focusing a node changes no pixels in or around it | frames before and after focusing |
| `Rule::FocusNotObscured` | `focus-not-obscured` | error | 2.4.11 | the focused node is entirely covered by another layer | layer readings over the focused node |
| `Rule::TargetSize` | `target-size` | error | 2.5.8 | an interactive node under 24 by 24 logical pixels that fails the spacing exception | the semantic tree |
| `Rule::DuplicateName` | `duplicate-name` | error | 2.4.6 | two interactive nodes with the same role and name in one scope | the semantic tree |
<!-- generated:audit:end -->

`Rule::ALL` lists them in this order and `Rule::info` returns each one's `RuleInfo` (`id`, `summary`, `criteria`, `level` and `needs`); `cargo icedwright audit rules` prints the same table, and `cargo xtask gen-docs audit` writes this one from them. The tree reports no font weight, so bold text between 18.66px and 24px is held to 4.5:1. Disabled controls and the text inside them are exempt from both contrast rules, as WCAG allows.

## Reading a finding

`run` returns an `AuditReport` instead of failing, so a test can look at individual findings. Each `Finding` names its rule as a `RuleRef`, its `Level`, the node, a message, a suggested locator, and what was measured as a `Measurement`: a contrast ratio with both colours, a background share, a size, or a count of changed pixels. The `faults` example plants a grey label at 4.48:1 and checks the number:

```rust
--8<-- "faults/tests/audit.rs:contrast"
```

`common::audit` there runs one rule:

```rust
--8<-- "faults/tests/common/mod.rs:audit-helper"
```

The report's `Display` is a table of the findings, so `"{report}"` in an assertion message shows them all. `AuditReport::passed` is true while no error-level finding is left, `errors()` iterates those, and `into_result` turns the report into `AuditError::Failed` when it did not pass. Rules whose input was not recorded are listed in `skipped` as `Skipped` values; `offscreen` counts text and controls clipped out of view, which the contrast and target rules did not check.

## Allowing what you cannot fix yet

`allow(rule, reason)` accepts a rule's findings everywhere, and `allow_within(&locator, rule, reason)` only inside the nodes a locator matches. The reason is a `&'static str` and is required: an allow without one does not compile, an empty one is refused as `AuditError::EmptyReason`, and a rule id that does not exist does not compile either.

```rust
--8<-- "cube/tests/audit.rs:allow"
```

Allowed findings move to `allowed` with their reason. An allow that matched nothing lands in `unused_allows` as an `UnusedAllow`, so a stale exception shows up once the fault is fixed. `within(&locator)` limits the whole audit to part of the window, apart from window-wide findings such as `tab-moves-focus`.

## How it drives the app

The audit records only what its active rules need, which `Audit::needs` reports as `Needs` values. In order it settles the app, takes one tree, renders each window with the caret hidden, walks focus with `focus_next` in the focused window one step more than there are focusable nodes (the keyboard rules check that window only), renders before and after each step when `focus-visible` runs, presses Tab once as real key events and walks focus back to where it was, runs the pointer probe, which hovers each candidate and puts the pointer back, and finally, for `focus-not-obscured`, hovers the focused node and reads which layers were handed the cursor, so an open menu or popover over it is seen, then puts the pointer back. The recorded values are `FocusWalk`, `TabPress`, `FocusFrames`, `PointerReading` and `HoverTarget`, gathered by `record` into a `Recording`; `chain_nodes`, `walk_length`, `next_focus` and `hover_targets` are the pure helpers that read them. The audit sends real input, so run it at a point in the test where hovering and focusing do no harm. Any message the hovering caused is listed in the report after the table, as a `HoverMessage` with its `Debug` text and the node being hovered, or none for the move that put the pointer back.

All of this goes through the `AuditDriver` trait, which `Harness` implements, so the rules can also be evaluated on recorded input with no app: `Audit::evaluate(&AuditInput::new(&tree))` audits a tree built by hand, and `check` is the same with a `Result`. Your own rules implement `CustomRule` and join with `with_rule`. `contrast_ratio` and `relative_luminance` are the WCAG formulas the contrast rules use. An `AuditError` carries a failed report, a harness error, or a `within` scope that matched nothing.

The [faults example](../examples/faults.md) plants one fault per rule, and [Exploring and coverage](exploring-and-coverage.md) covers the other checks in the same milestone.
