---
title: What the compiler checks
description: Mistakes that do not compile, each shown with the real compiler error.
---

# What the compiler checks

Checking a button, resolving a task with the wrong type or misspelling a key name in `chord!` is a compile error in icedwright, not a test that fails at run time. Each case below is a file in a crate's `tests/compile_fail/` directory, and trybuild compares the compiler's output with the `.stderr` file beside it, so the error shown here is the one the pinned toolchain prints today. Paths in the output are relative to the crate the case lives in. These are the cases you are most likely to meet; [Compile errors](../reference/compile-errors.md) lists every one.

## A role decides the actions

`get_by_role(role::Button)` returns a `Handle` whose type carries the role. Methods that only make sense for some roles have a `where` clause on a sealed capability trait, so calling one on the wrong role is E0277 with a message saying which capability is missing.

```rust
--8<-- "icedwright/tests/compile_fail/check_on_button.rs"
```

```text
--8<-- "icedwright/tests/compile_fail/check_on_button.stderr"
```

`fill` needs `Editable` in the same way:

```rust
--8<-- "icedwright/tests/compile_fail/fill_on_checkbox.rs"
```

```text
--8<-- "icedwright/tests/compile_fail/fill_on_checkbox.stderr"
```

`into_role` narrows a handle found by text or test id, which has no role yet. A handle that already has one cannot be narrowed to another:

```rust
--8<-- "icedwright/tests/compile_fail/into_role_on_typed_handle.rs"
```

```text
--8<-- "icedwright/tests/compile_fail/into_role_on_typed_handle.stderr"
```

## Test ids are an enum

An app derives `TestId` on an enum and uses the same variants in its view and its tests, so a misspelt id is an unknown variant:

```rust
--8<-- "icedwright-probe/tests/compile_fail/test_id_typo.rs"
```

```text
--8<-- "icedwright-probe/tests/compile_fail/test_id_typo.stderr"
```

## Named tasks take their own type

`task_name!(pub SaveNote: Result<String, String>)` fixes what a held `SaveNote` can be resolved with:

```rust
--8<-- "icedwright/tests/compile_fail/resolve_wrong_type.rs"
```

```text
--8<-- "icedwright/tests/compile_fail/resolve_wrong_type.stderr"
```

Only a task whose output is a `Result` can be failed:

```rust
--8<-- "icedwright/tests/compile_fail/fail_not_result.rs"
```

```text
--8<-- "icedwright/tests/compile_fail/fail_not_result.stderr"
```

## Selector and chord literals

`sel!` and `chord!` parse their literal while the crate compiles. The two cases below define the wrappers themselves so they need only `icedwright-macros`; in a test you write `icedwright::sel!` and `icedwright::chord!`.

```rust
--8<-- "icedwright-macros/tests/compile_fail/sel_unknown_role.rs"
```

```text
--8<-- "icedwright-macros/tests/compile_fail/sel_unknown_role.stderr"
```

```rust
--8<-- "icedwright-macros/tests/compile_fail/chord_unknown_key.rs"
```

```text
--8<-- "icedwright-macros/tests/compile_fail/chord_unknown_key.stderr"
```

## An expectation needs its `?`

`expect(..)` returns a `#[must_use]` value that does nothing until a matcher runs and its result is used. Leaving off the `?` is a warning, which `deny(unused_must_use)` (or `-D warnings` in CI) turns into this error:

```rust
--8<-- "icedwright/tests/compile_fail/unused_expectation.rs"
```

```text
--8<-- "icedwright/tests/compile_fail/unused_expectation.stderr"
```

## Real time and pixels

The harness's clock is virtual, and its instants are a type of their own, so a `std::time::Instant` from the real clock cannot reach it:

```rust
--8<-- "icedwright/tests/compile_fail/std_instant_as_virtual.rs"
```

```text
--8<-- "icedwright/tests/compile_fail/std_instant_as_virtual.stderr"
```

Logical and physical pixels are different types, and only a `ScaleFactor` converts between them:

```rust
--8<-- "icedwright-types/tests/compile_fail/logical_physical_mix.rs"
```

```text
--8<-- "icedwright-types/tests/compile_fail/logical_physical_mix.stderr"
```

## The test macro

`#[icedwright::test]` checks matrix values while it expands, at the token that is wrong:

```rust
--8<-- "icedwright/tests/compile_fail/test_unknown_axis_value.rs"
```

```text
--8<-- "icedwright/tests/compile_fail/test_unknown_axis_value.stderr"
```

Every parameter of a test must be a registered fixture:

```rust
--8<-- "icedwright/tests/compile_fail/test_not_a_fixture.rs"
```

```text
--8<-- "icedwright/tests/compile_fail/test_not_a_fixture.stderr"
```

There is no retry option, because a test that passes on its second attempt is flaky:

```rust
--8<-- "icedwright/tests/compile_fail/test_retries.rs"
```

```text
--8<-- "icedwright/tests/compile_fail/test_retries.stderr"
```

## Audit rules

Audit rule ids are an enum, so allowing a rule that does not exist fails to build instead of silently allowing nothing:

```rust
--8<-- "icedwright-audit/tests/compile_fail/allow_unknown_rule.rs"
```

```text
--8<-- "icedwright-audit/tests/compile_fail/allow_unknown_rule.stderr"
```
