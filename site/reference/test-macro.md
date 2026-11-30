---
title: Test macro
description: "#[icedwright::test], fixtures, config, and the matrix and its axes."
---

# Test macro

`#[icedwright::test]` turns one function into one `#[test]`, or into a module holding one `#[test]` per combination of its run matrix, and builds each parameter from a registered fixture. The attributes come from `icedwright-macros` and are re-exported from `icedwright`, so a test crate needs one dependency; the run-time half is `icedwright::testing`, re-exported at the crate root. The [Sizes, scale factors and themes](../guides/sizes-scale-factors-and-themes.md) guide covers the matrix; this page lists what the attribute takes. Every form below compiles, and the file is a compile test in the `icedwright` crate:

```rust
--8<-- "icedwright/tests/compile_fail/pass_test_macro.rs"
```

## Keys

| Key | Takes | Notes |
|---|---|---|
| `app = path` | a function returning `impl TestProgram<..>` (or an `iced::Application`) | its parameters are `&T` for fixtures `T`; its return type needs `+ use<>`, because a returned `impl Trait` captures every reference parameter in edition 2024 |
| `config = path` | `fn<P: TestProgram>(HarnessConfig<P>) -> HarnessConfig<P>` | runs after the combination is applied and before boot, so task rules and fakes are in place for boot tasks; needs an `app` |
| `matrix(..)` | `sizes`, `themes`, `scales`, `locales`, `exclude(..)`, `pairwise` | one test per combination |
| `matrix = name` | a matrix from `icedwright::matrix!` | |
| `crate = path` | the path `icedwright` is renamed to | the expansion names `::icedwright` otherwise |

`#[icedwright::suite(..)]` takes the same keys on an inline module, and every `#[icedwright::test]` inside inherits them. `icedwright::matrix! { pub name = sizes(..), themes(..) }` names a matrix, checked where it is defined; a `pub` one is reachable from other modules by path, and it takes an optional `crate = path;` prefix. A test without a matrix expands to a plain `#[test]`, and `#[ignore]` and `#[should_panic]` are copied to every generated test.

The body is a plain synchronous function returning `()` or `icedwright::Result`. An `async fn` is a compile error, because the harness blocks on its own runtime, and so is `retries`:

```rust
--8<-- "icedwright/tests/compile_fail/test_retries.rs"
```

```text
--8<-- "icedwright/tests/compile_fail/test_retries.stderr"
```

Retries in nextest are a profile setting rather than an attribute, and this workspace's profiles set them to zero; a test that fails when nextest retries it anyway is not caught yet.

## Fixtures

Each parameter is `&T` or `T` for a fixture `T`; by value it is cloned, so `T: Clone` is checked at the parameter. `&mut T` is refused, because the program and the test share fixtures. The one special case is `&mut Harness<impl TestProgram<..>>`, recognised by its shape and booted from `app`. A parameter that is not a fixture fails at its type:

```rust
--8<-- "icedwright/tests/compile_fail/test_not_a_fixture.rs"
```

```text
--8<-- "icedwright/tests/compile_fail/test_not_a_fixture.stderr"
```

| Fixture | What it is |
|---|---|
| `&mut Harness<impl TestProgram<..>>` | the program from `app`, booted with the config the combination and `config` built |
| `TempDir` | a fresh directory under `target/icedwright/tmp/` named after the test, kept and printed when the test fails |
| `Environment` | the current combination: `size` (an `Option`, `None` keeping the program's own), `theme`, `scale_factor`, `locale`, and `varies`, a `Varies` saying which axes the matrix changes |
| `Locale` | the combination's locale, for a launch function that reads it |
| `Seed` | the FNV-1a hash of the test path, or what `ICEDWRIGHT_SEED` says |
| `fake::Calls<Req, Resp>` | a recorder for an app's own trait, shared by the program and the test |

Your own fixtures implement `Fixture`. `type Deps` is a tuple of the fixtures it is built from, which `setup` receives as references, so it cannot reach one it did not declare; `FixtureSet` is the sealed trait for those tuples, up to eight long. `setup(deps, &Environment)` runs before the program exists. `started(&mut RuntimeRef)` runs once the harness does, and `RuntimeRef::block_on` runs a future on the harness's own paused-clock runtime, so a fake server's task sees the same virtual time as the app. `teardown(self, &TestOutcome, &mut RuntimeRef)` runs after the body in reverse order of setup, and `TestOutcome` is `Passed` or `Failed` with the report. A fixture is read once per test, and two parameters of the same type are a compile error.

`FixtureError` is `Cycle` (two fixtures naming each other in their `Deps`), `Failed` (a fixture's own error, with its type and the `Stage` it failed in: setup, started or teardown), `NotBuilt`, `BadSeed`, `Io`, `Harness` and `Other`, built with `FixtureError::other`. It converts to and from `icedwright::Error`. A setup error fails the test and tears down what was built; a teardown error after a passing body fails the test too.

`TempDir::for_test(package, test)` and `TempDir::at(path)` make one outside the macro, `path()` reads it and `keep()` stops it being deleted. `Seed::for_test(path)` is the hash, `Seed::from_env_or(path)` reads `ICEDWRIGHT_SEED` (`0x..` or `random`, which draws one seed per path for the whole process, so the fixture and the test's own call agree), and a malformed seed string is `InvalidSeed`. `Environment::new(test)` with `with_size`, `with_theme`, `with_scale_factor` and `with_locale` builds a combination by hand, `variant()` gives its snapshot `Variant` and `apply(config)` writes it into a `HarnessConfig`.

`resolve_out_dir(dir)` gives the directory the harness actually writes to for `dir`: a relative path under `target/`, such as the default `target/icedwright`, moves into the target directory the running test binary was built into, so it follows `CARGO_TARGET_DIR` whichever directory the test runs from. Any other path comes back unchanged.

## What it expands to

The body becomes a private function, and a module of the test's name holds one `#[test]` per combination, so the test path reads `the_reader_looks_right::dark_x2`. Each test checks its parameters in a `const` item, builds the fixtures, boots the harness with `Environment::apply` and `config`, runs the body, then tears down and calls `Harness::finish`. A panic in the body still runs teardown, and the panic resumes afterwards.

A test with an `app` also writes a coverage file when `ICEDWRIGHT_COVERAGE` is on. `CoverageFile` is that file: a `version`, the test path, a `MessageCoverageFile` of every variant and how often it was seen (present when the message derives `Messages`), and one `NodeCoverage` per node of the final tree. `Mount` and `MountProgram` run one view on its own, as [Component tests](../guides/component-tests.md) describes.

## Selector and key macros

`sel!`, `chord!` and `keystroke!` are declarative macros in `icedwright` that hand their `$crate` to the procedural `sel_impl`, `chord_impl` and `keystroke_impl` in `icedwright-macros`, which run the same parsers run-time strings go through. They are not called directly; [Selectors](selectors.md) and [Clicking and typing](../guides/clicking-and-typing.md) cover what they accept.
