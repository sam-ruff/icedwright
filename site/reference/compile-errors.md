---
title: Compile errors
description: Every compile-fail case, its source and the compiler's output.
---

# Compile errors

Every mistake icedwright rejects at compile time has a case file in its crate's `tests/compile_fail/` directory, and the compiler's output for it is checked in beside it. This page lists each case with that output, as the pinned toolchain prints it today.

<!-- generated:compile-fail:start -->

### `icedwright`: `check_on_button`

```rust
--8<-- "icedwright/tests/compile_fail/check_on_button.rs"
```

```text
--8<-- "icedwright/tests/compile_fail/check_on_button.stderr"
```

### `icedwright`: `checked_on_textbox`

```rust
--8<-- "icedwright/tests/compile_fail/checked_on_textbox.rs"
```

```text
--8<-- "icedwright/tests/compile_fail/checked_on_textbox.stderr"
```

### `icedwright`: `coverage_without_derive`

```rust
--8<-- "icedwright/tests/compile_fail/coverage_without_derive.rs"
```

```text
--8<-- "icedwright/tests/compile_fail/coverage_without_derive.stderr"
```

### `icedwright`: `fail_not_result`

```rust
--8<-- "icedwright/tests/compile_fail/fail_not_result.rs"
```

```text
--8<-- "icedwright/tests/compile_fail/fail_not_result.stderr"
```

### `icedwright`: `fill_on_checkbox`

```rust
--8<-- "icedwright/tests/compile_fail/fill_on_checkbox.rs"
```

```text
--8<-- "icedwright/tests/compile_fail/fill_on_checkbox.stderr"
```

### `icedwright`: `fixture_deps_not_fixture`

```rust
--8<-- "icedwright/tests/compile_fail/fixture_deps_not_fixture.rs"
```

```text
--8<-- "icedwright/tests/compile_fail/fixture_deps_not_fixture.stderr"
```

### `icedwright`: `hang_after_zero`

```rust
--8<-- "icedwright/tests/compile_fail/hang_after_zero.rs"
```

```text
--8<-- "icedwright/tests/compile_fail/hang_after_zero.stderr"
```

### `icedwright`: `into_role_on_typed_handle`

```rust
--8<-- "icedwright/tests/compile_fail/into_role_on_typed_handle.rs"
```

```text
--8<-- "icedwright/tests/compile_fail/into_role_on_typed_handle.stderr"
```

### `icedwright`: `message_not_clone`

```rust
--8<-- "icedwright/tests/compile_fail/message_not_clone.rs"
```

```text
--8<-- "icedwright/tests/compile_fail/message_not_clone.stderr"
```

### `icedwright`: `mount_unused`

```rust
--8<-- "icedwright/tests/compile_fail/mount_unused.rs"
```

```text
--8<-- "icedwright/tests/compile_fail/mount_unused.stderr"
```

### `icedwright`: `mount_wrong_message`

```rust
--8<-- "icedwright/tests/compile_fail/mount_wrong_message.rs"
```

```text
--8<-- "icedwright/tests/compile_fail/mount_wrong_message.stderr"
```

### `icedwright`: `mouse_click_with_locator_options`

```rust
--8<-- "icedwright/tests/compile_fail/mouse_click_with_locator_options.rs"
```

```text
--8<-- "icedwright/tests/compile_fail/mouse_click_with_locator_options.stderr"
```

### `icedwright`: `raw_scale_factor`

```rust
--8<-- "icedwright/tests/compile_fail/raw_scale_factor.rs"
```

```text
--8<-- "icedwright/tests/compile_fail/raw_scale_factor.stderr"
```

### `icedwright`: `resolve_wrong_type`

```rust
--8<-- "icedwright/tests/compile_fail/resolve_wrong_type.rs"
```

```text
--8<-- "icedwright/tests/compile_fail/resolve_wrong_type.stderr"
```

### `icedwright`: `select_option_on_button`

```rust
--8<-- "icedwright/tests/compile_fail/select_option_on_button.rs"
```

```text
--8<-- "icedwright/tests/compile_fail/select_option_on_button.stderr"
```

### `icedwright`: `semantic_snapshot_of_locator`

```rust
--8<-- "icedwright/tests/compile_fail/semantic_snapshot_of_locator.rs"
```

```text
--8<-- "icedwright/tests/compile_fail/semantic_snapshot_of_locator.stderr"
```

### `icedwright`: `std_instant_as_virtual`

```rust
--8<-- "icedwright/tests/compile_fail/std_instant_as_virtual.rs"
```

```text
--8<-- "icedwright/tests/compile_fail/std_instant_as_virtual.stderr"
```

### `icedwright`: `test_app_not_launchable`

```rust
--8<-- "icedwright/tests/compile_fail/test_app_not_launchable.rs"
```

```text
--8<-- "icedwright/tests/compile_fail/test_app_not_launchable.stderr"
```

### `icedwright`: `test_async_body`

```rust
--8<-- "icedwright/tests/compile_fail/test_async_body.rs"
```

```text
--8<-- "icedwright/tests/compile_fail/test_async_body.stderr"
```

### `icedwright`: `test_duplicate_fixture`

```rust
--8<-- "icedwright/tests/compile_fail/test_duplicate_fixture.rs"
```

```text
--8<-- "icedwright/tests/compile_fail/test_duplicate_fixture.stderr"
```

### `icedwright`: `test_harness_without_app`

```rust
--8<-- "icedwright/tests/compile_fail/test_harness_without_app.rs"
```

```text
--8<-- "icedwright/tests/compile_fail/test_harness_without_app.stderr"
```

### `icedwright`: `test_not_a_fixture`

```rust
--8<-- "icedwright/tests/compile_fail/test_not_a_fixture.rs"
```

```text
--8<-- "icedwright/tests/compile_fail/test_not_a_fixture.stderr"
```

### `icedwright`: `test_retries`

```rust
--8<-- "icedwright/tests/compile_fail/test_retries.rs"
```

```text
--8<-- "icedwright/tests/compile_fail/test_retries.stderr"
```

### `icedwright`: `test_unknown_axis_value`

```rust
--8<-- "icedwright/tests/compile_fail/test_unknown_axis_value.rs"
```

```text
--8<-- "icedwright/tests/compile_fail/test_unknown_axis_value.stderr"
```

### `icedwright`: `unused_expectation`

```rust
--8<-- "icedwright/tests/compile_fail/unused_expectation.rs"
```

```text
--8<-- "icedwright/tests/compile_fail/unused_expectation.stderr"
```

### `icedwright`: `unused_must_use`

```rust
--8<-- "icedwright/tests/compile_fail/unused_must_use.rs"
```

```text
--8<-- "icedwright/tests/compile_fail/unused_must_use.stderr"
```

### `icedwright`: `unused_screenshot`

```rust
--8<-- "icedwright/tests/compile_fail/unused_screenshot.rs"
```

```text
--8<-- "icedwright/tests/compile_fail/unused_screenshot.stderr"
```

### `icedwright-audit`: `allow_unknown_rule`

```rust
--8<-- "icedwright-audit/tests/compile_fail/allow_unknown_rule.rs"
```

```text
--8<-- "icedwright-audit/tests/compile_fail/allow_unknown_rule.stderr"
```

### `icedwright-audit`: `allow_without_reason`

```rust
--8<-- "icedwright-audit/tests/compile_fail/allow_without_reason.rs"
```

```text
--8<-- "icedwright-audit/tests/compile_fail/allow_without_reason.stderr"
```

### `icedwright-audit`: `exhaustive_rule_match`

```rust
--8<-- "icedwright-audit/tests/compile_fail/exhaustive_rule_match.rs"
```

```text
--8<-- "icedwright-audit/tests/compile_fail/exhaustive_rule_match.stderr"
```

### `icedwright-audit`: `unused_report`

```rust
--8<-- "icedwright-audit/tests/compile_fail/unused_report.rs"
```

```text
--8<-- "icedwright-audit/tests/compile_fail/unused_report.stderr"
```

### `icedwright-audit`: `unused_run`

```rust
--8<-- "icedwright-audit/tests/compile_fail/unused_run.rs"
```

```text
--8<-- "icedwright-audit/tests/compile_fail/unused_run.stderr"
```

### `icedwright-check`: `driver_error_without_check_error`

```rust
--8<-- "icedwright-check/tests/compile_fail/driver_error_without_check_error.rs"
```

```text
--8<-- "icedwright-check/tests/compile_fail/driver_error_without_check_error.stderr"
```

### `icedwright-check`: `physical_gesture_point`

```rust
--8<-- "icedwright-check/tests/compile_fail/physical_gesture_point.rs"
```

```text
--8<-- "icedwright-check/tests/compile_fail/physical_gesture_point.stderr"
```

### `icedwright-check`: `policy_wrong_clock`

```rust
--8<-- "icedwright-check/tests/compile_fail/policy_wrong_clock.rs"
```

```text
--8<-- "icedwright-check/tests/compile_fail/policy_wrong_clock.stderr"
```

### `icedwright-check`: `unused_values`

```rust
--8<-- "icedwright-check/tests/compile_fail/unused_values.rs"
```

```text
--8<-- "icedwright-check/tests/compile_fail/unused_values.stderr"
```

### `icedwright-explore`: `driver_for_another_model`

```rust
--8<-- "icedwright-explore/tests/compile_fail/driver_for_another_model.rs"
```

```text
--8<-- "icedwright-explore/tests/compile_fail/driver_for_another_model.stderr"
```

### `icedwright-explore`: `explore_unused`

```rust
--8<-- "icedwright-explore/tests/compile_fail/explore_unused.rs"
```

```text
--8<-- "icedwright-explore/tests/compile_fail/explore_unused.stderr"
```

### `icedwright-explore`: `invariant_over_another_state`

```rust
--8<-- "icedwright-explore/tests/compile_fail/invariant_over_another_state.rs"
```

```text
--8<-- "icedwright-explore/tests/compile_fail/invariant_over_another_state.stderr"
```

### `icedwright-locator`: `button_not_checkable`

```rust
--8<-- "icedwright-locator/tests/compile_fail/button_not_checkable.rs"
```

```text
--8<-- "icedwright-locator/tests/compile_fail/button_not_checkable.stderr"
```

### `icedwright-locator`: `capability_constraints`

```rust
--8<-- "icedwright-locator/tests/compile_fail/capability_constraints.rs"
```

```text
--8<-- "icedwright-locator/tests/compile_fail/capability_constraints.stderr"
```

### `icedwright-locator`: `into_role_any_role`

```rust
--8<-- "icedwright-locator/tests/compile_fail/into_role_any_role.rs"
```

```text
--8<-- "icedwright-locator/tests/compile_fail/into_role_any_role.stderr"
```

### `icedwright-locator`: `into_role_on_typed`

```rust
--8<-- "icedwright-locator/tests/compile_fail/into_role_on_typed.rs"
```

```text
--8<-- "icedwright-locator/tests/compile_fail/into_role_on_typed.stderr"
```

### `icedwright-locator`: `near_within_bare_float`

```rust
--8<-- "icedwright-locator/tests/compile_fail/near_within_bare_float.rs"
```

```text
--8<-- "icedwright-locator/tests/compile_fail/near_within_bare_float.stderr"
```

### `icedwright-locator`: `or_needs_one_role`

```rust
--8<-- "icedwright-locator/tests/compile_fail/or_needs_one_role.rs"
```

```text
--8<-- "icedwright-locator/tests/compile_fail/or_needs_one_role.stderr"
```

### `icedwright-locator`: `role_enum_not_role_type`

```rust
--8<-- "icedwright-locator/tests/compile_fail/role_enum_not_role_type.rs"
```

```text
--8<-- "icedwright-locator/tests/compile_fail/role_enum_not_role_type.stderr"
```

### `icedwright-locator`: `text_is_not_a_button`

```rust
--8<-- "icedwright-locator/tests/compile_fail/text_is_not_a_button.rs"
```

```text
--8<-- "icedwright-locator/tests/compile_fail/text_is_not_a_button.stderr"
```

### `icedwright-locator`: `unused_locator`

```rust
--8<-- "icedwright-locator/tests/compile_fail/unused_locator.rs"
```

```text
--8<-- "icedwright-locator/tests/compile_fail/unused_locator.stderr"
```

### `icedwright-macros`: `chord_malformed`

```rust
--8<-- "icedwright-macros/tests/compile_fail/chord_malformed.rs"
```

```text
--8<-- "icedwright-macros/tests/compile_fail/chord_malformed.stderr"
```

### `icedwright-macros`: `chord_unknown_key`

```rust
--8<-- "icedwright-macros/tests/compile_fail/chord_unknown_key.rs"
```

```text
--8<-- "icedwright-macros/tests/compile_fail/chord_unknown_key.stderr"
```

### `icedwright-macros`: `chord_wrong_literal`

```rust
--8<-- "icedwright-macros/tests/compile_fail/chord_wrong_literal.rs"
```

```text
--8<-- "icedwright-macros/tests/compile_fail/chord_wrong_literal.stderr"
```

### `icedwright-macros`: `sel_syntax_error`

```rust
--8<-- "icedwright-macros/tests/compile_fail/sel_syntax_error.rs"
```

```text
--8<-- "icedwright-macros/tests/compile_fail/sel_syntax_error.stderr"
```

### `icedwright-macros`: `sel_unknown_role`

```rust
--8<-- "icedwright-macros/tests/compile_fail/sel_unknown_role.rs"
```

```text
--8<-- "icedwright-macros/tests/compile_fail/sel_unknown_role.stderr"
```

### `icedwright-macros`: `sel_wrong_role_type`

```rust
--8<-- "icedwright-macros/tests/compile_fail/sel_wrong_role_type.rs"
```

```text
--8<-- "icedwright-macros/tests/compile_fail/sel_wrong_role_type.stderr"
```

### `icedwright-probe`: `checked_before_role`

```rust
--8<-- "icedwright-probe/tests/compile_fail/checked_before_role.rs"
```

```text
--8<-- "icedwright-probe/tests/compile_fail/checked_before_role.stderr"
```

### `icedwright-probe`: `checked_on_button`

```rust
--8<-- "icedwright-probe/tests/compile_fail/checked_on_button.rs"
```

```text
--8<-- "icedwright-probe/tests/compile_fail/checked_on_button.stderr"
```

### `icedwright-probe`: `control/fail_not_result`

```rust
--8<-- "icedwright-probe/tests/compile_fail/control/fail_not_result.rs"
```

```text
--8<-- "icedwright-probe/tests/compile_fail/control/fail_not_result.stderr"
```

### `icedwright-probe`: `control/fail_wrong_error`

```rust
--8<-- "icedwright-probe/tests/compile_fail/control/fail_wrong_error.rs"
```

```text
--8<-- "icedwright-probe/tests/compile_fail/control/fail_wrong_error.stderr"
```

### `icedwright-probe`: `control/replace_wrong_type`

```rust
--8<-- "icedwright-probe/tests/compile_fail/control/replace_wrong_type.rs"
```

```text
--8<-- "icedwright-probe/tests/compile_fail/control/replace_wrong_type.stderr"
```

### `icedwright-probe`: `control/resolve_wrong_type`

```rust
--8<-- "icedwright-probe/tests/compile_fail/control/resolve_wrong_type.rs"
```

```text
--8<-- "icedwright-probe/tests/compile_fail/control/resolve_wrong_type.stderr"
```

### `icedwright-probe`: `remote/resolvable_not_deserialize`

```rust
--8<-- "icedwright-probe/tests/compile_fail/remote/resolvable_not_deserialize.rs"
```

```text
--8<-- "icedwright-probe/tests/compile_fail/remote/resolvable_not_deserialize.stderr"
```

### `icedwright-probe`: `role_twice`

```rust
--8<-- "icedwright-probe/tests/compile_fail/role_twice.rs"
```

```text
--8<-- "icedwright-probe/tests/compile_fail/role_twice.stderr"
```

### `icedwright-probe`: `semantic_unused`

```rust
--8<-- "icedwright-probe/tests/compile_fail/semantic_unused.rs"
```

```text
--8<-- "icedwright-probe/tests/compile_fail/semantic_unused.stderr"
```

### `icedwright-probe`: `task_wrong_output`

```rust
--8<-- "icedwright-probe/tests/compile_fail/task_wrong_output.rs"
```

```text
--8<-- "icedwright-probe/tests/compile_fail/task_wrong_output.stderr"
```

### `icedwright-probe`: `test_id_typo`

```rust
--8<-- "icedwright-probe/tests/compile_fail/test_id_typo.rs"
```

```text
--8<-- "icedwright-probe/tests/compile_fail/test_id_typo.stderr"
```

### `icedwright-probe`: `text_size_f64`

```rust
--8<-- "icedwright-probe/tests/compile_fail/text_size_f64.rs"
```

```text
--8<-- "icedwright-probe/tests/compile_fail/text_size_f64.stderr"
```

### `icedwright-probe`: `unused_named`

```rust
--8<-- "icedwright-probe/tests/compile_fail/unused_named.rs"
```

```text
--8<-- "icedwright-probe/tests/compile_fail/unused_named.stderr"
```

### `icedwright-probe`: `wrong_capability_setters`

```rust
--8<-- "icedwright-probe/tests/compile_fail/wrong_capability_setters.rs"
```

```text
--8<-- "icedwright-probe/tests/compile_fail/wrong_capability_setters.stderr"
```

### `icedwright-probe-macros`: `messages_nested_without_messages`

```rust
--8<-- "icedwright-probe-macros/tests/compile_fail/messages_nested_without_messages.rs"
```

```text
--8<-- "icedwright-probe-macros/tests/compile_fail/messages_nested_without_messages.stderr"
```

### `icedwright-probe-macros`: `messages_nested_wrong_shape`

```rust
--8<-- "icedwright-probe-macros/tests/compile_fail/messages_nested_wrong_shape.rs"
```

```text
--8<-- "icedwright-probe-macros/tests/compile_fail/messages_nested_wrong_shape.stderr"
```

### `icedwright-probe-macros`: `messages_not_enum`

```rust
--8<-- "icedwright-probe-macros/tests/compile_fail/messages_not_enum.rs"
```

```text
--8<-- "icedwright-probe-macros/tests/compile_fail/messages_not_enum.stderr"
```

### `icedwright-probe-macros`: `test_id_bad_characters`

```rust
--8<-- "icedwright-probe-macros/tests/compile_fail/test_id_bad_characters.rs"
```

```text
--8<-- "icedwright-probe-macros/tests/compile_fail/test_id_bad_characters.stderr"
```

### `icedwright-probe-macros`: `test_id_duplicate`

```rust
--8<-- "icedwright-probe-macros/tests/compile_fail/test_id_duplicate.rs"
```

```text
--8<-- "icedwright-probe-macros/tests/compile_fail/test_id_duplicate.stderr"
```

### `icedwright-probe-macros`: `test_id_fields_without_format`

```rust
--8<-- "icedwright-probe-macros/tests/compile_fail/test_id_fields_without_format.rs"
```

```text
--8<-- "icedwright-probe-macros/tests/compile_fail/test_id_fields_without_format.stderr"
```

### `icedwright-probe-macros`: `test_id_missing_field`

```rust
--8<-- "icedwright-probe-macros/tests/compile_fail/test_id_missing_field.rs"
```

```text
--8<-- "icedwright-probe-macros/tests/compile_fail/test_id_missing_field.stderr"
```

### `icedwright-probe-macros`: `test_id_not_enum`

```rust
--8<-- "icedwright-probe-macros/tests/compile_fail/test_id_not_enum.rs"
```

```text
--8<-- "icedwright-probe-macros/tests/compile_fail/test_id_not_enum.stderr"
```

### `icedwright-protocol`: `duplicate_method`

```rust
--8<-- "icedwright-protocol/tests/compile_fail/duplicate_method.rs"
```

```text
--8<-- "icedwright-protocol/tests/compile_fail/duplicate_method.stderr"
```

### `icedwright-protocol`: `request_is_sealed`

```rust
--8<-- "icedwright-protocol/tests/compile_fail/request_is_sealed.rs"
```

```text
--8<-- "icedwright-protocol/tests/compile_fail/request_is_sealed.stderr"
```

### `icedwright-protocol`: `wrong_response_type`

```rust
--8<-- "icedwright-protocol/tests/compile_fail/wrong_response_type.rs"
```

```text
--8<-- "icedwright-protocol/tests/compile_fail/wrong_response_type.stderr"
```

### `icedwright-remote`: `check_on_any_role`

```rust
--8<-- "icedwright-remote/tests/compile_fail/check_on_any_role.rs"
```

```text
--8<-- "icedwright-remote/tests/compile_fail/check_on_any_role.stderr"
```

### `icedwright-remote`: `checked_on_button`

```rust
--8<-- "icedwright-remote/tests/compile_fail/checked_on_button.rs"
```

```text
--8<-- "icedwright-remote/tests/compile_fail/checked_on_button.stderr"
```

### `icedwright-remote`: `expand_on_checkbox`

```rust
--8<-- "icedwright-remote/tests/compile_fail/expand_on_checkbox.rs"
```

```text
--8<-- "icedwright-remote/tests/compile_fail/expand_on_checkbox.stderr"
```

### `icedwright-remote`: `fail_task_types`

```rust
--8<-- "icedwright-remote/tests/compile_fail/fail_task_types.rs"
```

```text
--8<-- "icedwright-remote/tests/compile_fail/fail_task_types.stderr"
```

### `icedwright-remote`: `fill_on_button`

```rust
--8<-- "icedwright-remote/tests/compile_fail/fill_on_button.rs"
```

```text
--8<-- "icedwright-remote/tests/compile_fail/fill_on_button.stderr"
```

### `icedwright-remote`: `into_role_on_typed`

```rust
--8<-- "icedwright-remote/tests/compile_fail/into_role_on_typed.rs"
```

```text
--8<-- "icedwright-remote/tests/compile_fail/into_role_on_typed.stderr"
```

### `icedwright-remote`: `macros_check_literals`

```rust
--8<-- "icedwright-remote/tests/compile_fail/macros_check_literals.rs"
```

```text
--8<-- "icedwright-remote/tests/compile_fail/macros_check_literals.stderr"
```

### `icedwright-remote`: `resolve_not_serialize`

```rust
--8<-- "icedwright-remote/tests/compile_fail/resolve_not_serialize.rs"
```

```text
--8<-- "icedwright-remote/tests/compile_fail/resolve_not_serialize.stderr"
```

### `icedwright-remote`: `task_ids_by_name`

```rust
--8<-- "icedwright-remote/tests/compile_fail/task_ids_by_name.rs"
```

```text
--8<-- "icedwright-remote/tests/compile_fail/task_ids_by_name.stderr"
```

### `icedwright-remote`: `test_id_typo`

```rust
--8<-- "icedwright-remote/tests/compile_fail/test_id_typo.rs"
```

```text
--8<-- "icedwright-remote/tests/compile_fail/test_id_typo.stderr"
```

### `icedwright-remote`: `unused_must_use`

```rust
--8<-- "icedwright-remote/tests/compile_fail/unused_must_use.rs"
```

```text
--8<-- "icedwright-remote/tests/compile_fail/unused_must_use.stderr"
```

### `icedwright-remote`: `wrong_response_type`

```rust
--8<-- "icedwright-remote/tests/compile_fail/wrong_response_type.rs"
```

```text
--8<-- "icedwright-remote/tests/compile_fail/wrong_response_type.stderr"
```

### `icedwright-semantics`: `button_not_checkable`

```rust
--8<-- "icedwright-semantics/tests/compile_fail/button_not_checkable.rs"
```

```text
--8<-- "icedwright-semantics/tests/compile_fail/button_not_checkable.stderr"
```

### `icedwright-semantics`: `heading_has_no_value`

```rust
--8<-- "icedwright-semantics/tests/compile_fail/heading_has_no_value.rs"
```

```text
--8<-- "icedwright-semantics/tests/compile_fail/heading_has_no_value.stderr"
```

### `icedwright-semantics`: `link_has_no_level`

```rust
--8<-- "icedwright-semantics/tests/compile_fail/link_has_no_level.rs"
```

```text
--8<-- "icedwright-semantics/tests/compile_fail/link_has_no_level.stderr"
```

### `icedwright-semantics`: `unused_builder`

```rust
--8<-- "icedwright-semantics/tests/compile_fail/unused_builder.rs"
```

```text
--8<-- "icedwright-semantics/tests/compile_fail/unused_builder.stderr"
```

### `icedwright-trace`: `ordinal_kinds_differ`

```rust
--8<-- "icedwright-trace/tests/compile_fail/ordinal_kinds_differ.rs"
```

```text
--8<-- "icedwright-trace/tests/compile_fail/ordinal_kinds_differ.stderr"
```

### `icedwright-trace`: `ordinals_come_from_the_writer`

```rust
--8<-- "icedwright-trace/tests/compile_fail/ordinals_come_from_the_writer.rs"
```

```text
--8<-- "icedwright-trace/tests/compile_fail/ordinals_come_from_the_writer.stderr"
```

### `icedwright-trace`: `real_time_as_virtual`

```rust
--8<-- "icedwright-trace/tests/compile_fail/real_time_as_virtual.rs"
```

```text
--8<-- "icedwright-trace/tests/compile_fail/real_time_as_virtual.stderr"
```

### `icedwright-trace`: `record_after_end`

```rust
--8<-- "icedwright-trace/tests/compile_fail/record_after_end.rs"
```

```text
--8<-- "icedwright-trace/tests/compile_fail/record_after_end.stderr"
```

### `icedwright-trace`: `sealed_kinds`

```rust
--8<-- "icedwright-trace/tests/compile_fail/sealed_kinds.rs"
```

```text
--8<-- "icedwright-trace/tests/compile_fail/sealed_kinds.stderr"
```

### `icedwright-trace`: `selector_text_from_string`

```rust
--8<-- "icedwright-trace/tests/compile_fail/selector_text_from_string.rs"
```

```text
--8<-- "icedwright-trace/tests/compile_fail/selector_text_from_string.stderr"
```

### `icedwright-trace`: `tree_ref_read_as_frame`

```rust
--8<-- "icedwright-trace/tests/compile_fail/tree_ref_read_as_frame.rs"
```

```text
--8<-- "icedwright-trace/tests/compile_fail/tree_ref_read_as_frame.stderr"
```

### `icedwright-trace`: `unused_builders`

```rust
--8<-- "icedwright-trace/tests/compile_fail/unused_builders.rs"
```

```text
--8<-- "icedwright-trace/tests/compile_fail/unused_builders.stderr"
```

### `icedwright-types`: `any_role_not_concrete`

```rust
--8<-- "icedwright-types/tests/compile_fail/any_role_not_concrete.rs"
```

```text
--8<-- "icedwright-types/tests/compile_fail/any_role_not_concrete.stderr"
```

### `icedwright-types`: `button_not_checkable`

```rust
--8<-- "icedwright-types/tests/compile_fail/button_not_checkable.rs"
```

```text
--8<-- "icedwright-types/tests/compile_fail/button_not_checkable.stderr"
```

### `icedwright-types`: `capabilities_missing`

```rust
--8<-- "icedwright-types/tests/compile_fail/capabilities_missing.rs"
```

```text
--8<-- "icedwright-types/tests/compile_fail/capabilities_missing.stderr"
```

### `icedwright-types`: `capability_is_sealed`

```rust
--8<-- "icedwright-types/tests/compile_fail/capability_is_sealed.rs"
```

```text
--8<-- "icedwright-types/tests/compile_fail/capability_is_sealed.stderr"
```

### `icedwright-types`: `capability_on_existing_role`

```rust
--8<-- "icedwright-types/tests/compile_fail/capability_on_existing_role.rs"
```

```text
--8<-- "icedwright-types/tests/compile_fail/capability_on_existing_role.stderr"
```

### `icedwright-types`: `checkbox_not_editable`

```rust
--8<-- "icedwright-types/tests/compile_fail/checkbox_not_editable.rs"
```

```text
--8<-- "icedwright-types/tests/compile_fail/checkbox_not_editable.stderr"
```

### `icedwright-types`: `logical_physical_mix`

```rust
--8<-- "icedwright-types/tests/compile_fail/logical_physical_mix.rs"
```

```text
--8<-- "icedwright-types/tests/compile_fail/logical_physical_mix.stderr"
```

### `icedwright-types`: `messages_not_derived`

```rust
--8<-- "icedwright-types/tests/compile_fail/messages_not_derived.rs"
```

```text
--8<-- "icedwright-types/tests/compile_fail/messages_not_derived.stderr"
```

### `icedwright-types`: `no_virtual_now`

```rust
--8<-- "icedwright-types/tests/compile_fail/no_virtual_now.rs"
```

```text
--8<-- "icedwright-types/tests/compile_fail/no_virtual_now.stderr"
```

### `icedwright-types`: `real_time_as_virtual`

```rust
--8<-- "icedwright-types/tests/compile_fail/real_time_as_virtual.rs"
```

```text
--8<-- "icedwright-types/tests/compile_fail/real_time_as_virtual.stderr"
```

### `icedwright-types`: `scale_factor_const_out_of_range`

```rust
--8<-- "icedwright-types/tests/compile_fail/scale_factor_const_out_of_range.rs"
```

```text
--8<-- "icedwright-types/tests/compile_fail/scale_factor_const_out_of_range.stderr"
```

### `icedwright-types`: `scale_factor_from_f32`

```rust
--8<-- "icedwright-types/tests/compile_fail/scale_factor_from_f32.rs"
```

```text
--8<-- "icedwright-types/tests/compile_fail/scale_factor_from_f32.stderr"
```

### `icedwright-types`: `typed_role_not_untyped`

```rust
--8<-- "icedwright-types/tests/compile_fail/typed_role_not_untyped.rs"
```

```text
--8<-- "icedwright-types/tests/compile_fail/typed_role_not_untyped.stderr"
```

<!-- generated:compile-fail:end -->
