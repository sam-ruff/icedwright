---
title: counter
description: What the app demonstrates and which guides use it.
---

# counter

`examples/counter` is iced's own counter, an Increment button, a number and a Decrement button, with the two buttons wrapped in `semantic(..).role(role::Button)` so they can be found by role. It is the smallest app the harness can run, and its suite shows the basics with nothing else in the way: booting, clicks that run the real `update`, `dispatch` to seed state, reading `state()`, and the typed message log with each message's origin.

```rust
--8<-- "counter/src/lib.rs:view"
```

Its `Message` derives `Messages`, so coverage can list every variant. The app also keeps three plain unit tests of `update` in `lib.rs`, which need no harness.

[Coming from iced_test](../guides/coming-from-iced-test.md) uses the counter suite to map `iced_test` calls to icedwright, and [Your first test](../first-test.md) shows its view as the way to give a plain button a role.
