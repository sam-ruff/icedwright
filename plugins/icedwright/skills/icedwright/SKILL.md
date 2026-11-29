---
name: icedwright
description: Write, run and debug Playwright-style tests for iced 0.14 desktop apps with icedwright, read their traces from the terminal with cargo icedwright, and open them in icedwright studio. Use when adding UI or end-to-end tests to an iced app, when an icedwright test fails and needs debugging, when reading an .iwtrace file, when someone asks how to watch, step through or replay a test, or when setting up icedwright in a project or in CI.
---

# icedwright

icedwright tests an iced 0.14 app the way Playwright tests a web page. What you get:

- Tests that find widgets by role and name, act on them once they are visible and enabled, and retry assertions until they hold, so there are no sleeps and no flaky timing.
- A virtual clock: the app's tasks, timers and animations run in test time, so a five-second timeout takes no real time and every run gives the same result.
- Control over the app's async work: hold, answer, fail or change a named task's result from the test.
- Failure reports that say what was expected, what was found, the closest match and why waiting longer would not help, with a screenshot and a trace file.
- icedwright studio, a desktop app like Playwright's trace viewer and UI mode: open a failed test's trace and step through every action with its before and after frames, or watch a test live, pause it and step it action by action.
- Compile-time checks: filling a button or checking a text box does not build, and `sel!` and `chord!` literals are checked while compiling.

Docs: https://sam-ruff.github.io/icedwright/

## Run and open tests in studio

```sh
cargo install icedwright-cli icedwright-studio
```

- **Open a failed test.** A failing test writes `target/icedwright/traces/<crate>/<test>.iwtrace` and prints the command to open it: `cargo icedwright trace open <file>` (or `icedwright-studio trace <file>`). To keep traces of passing tests too, run with `ICEDWRIGHT_TRACE=always`. Without a display, read it with `cargo icedwright trace show <file>` (see "When a test fails").
- **Run tests and find their traces.** `cargo icedwright tests run [filter]` runs them headless through `cargo nextest` and prints each result and the traces written; `cargo icedwright tests list` lists them.
- **Watch a test live.** Start `icedwright-studio headed`, then run tests with `ICEDWRIGHT_HEADED=1 cargo test`. `ICEDWRIGHT_HEADED=step` pauses before every action (Resume F8, Step over F10, Run to end Shift+F8), and `ICEDWRIGHT_SLOW_MO=250ms` holds each frame. The test still runs on virtual time, so a headed run writes the same trace as a headless one.
- **Run tests from studio.** In Headed mode studio lists the workspace's tests through `cargo nextest list` (install `cargo-nextest`), and runs one or all of them headed, showing the command it runs.
- **Review visual snapshots.** `cargo icedwright review` in the terminal, or `cargo icedwright review --studio` for studio's Review mode.

With `CI` set, or nothing listening on studio's socket, tests run headless and say so.

## Set up an app

Expose the application from a library so `main` and the tests share it:

```rust
pub fn program() -> iced::Application<impl iced::Program<State = App, Message = Message, Theme = iced::Theme>> {
    iced::application(App::default, App::update, App::view).title("My app")
}
```

`main.rs` calls `my_app::program().run()`. Add the crates:

```toml
[dependencies]
icedwright-probe = "0.1"

[dev-dependencies]
icedwright = "0.0"
icedwright-probe = { version = "0.1", features = ["semantics"] }
```

The probe compiles to nothing without `semantics`, so release builds pay nothing. iced 0.14 reports text inputs well enough to find as they are; wrap buttons, checkboxes and other controls you want to find by role:

```rust
use icedwright_probe::{role, semantic};

semantic(button("Save").on_press(Message::Save)).role(role::Button).name("Save")
```

`#[derive(TestId)]` on an enum gives typed test ids for `get_by_test_id`. iced-cube apps get roles from iced-cube's `icedwright` feature instead of wrappers.

## Write a test

```rust
use icedwright::prelude::*;

#[test]
fn adds_an_item() -> icedwright::Result {
    let mut h = Harness::new(my_app::program())?;
    h.get_by_role(role::TextBox).fill("Buy milk")?;
    h.get_by_role(role::Button).name("Add").click()?;
    expect(h.get_by_role(role::ListItem).name("Buy milk")).to_be_visible()?;
    Ok(())
}
```

- Locators: `get_by_role`, `get_by_text`, `get_by_label`, `get_by_placeholder`, `get_by_tooltip`, `get_by_test_id`, `get_by_widget_id`, narrowed with `.name(..)`, `.filter(..)`, `has_text`, `has` and chaining.
- Actions such as `click`, `fill` and `press(chord!(Enter))` wait until the widget is visible, enabled and still. Which actions exist depends on the role type, checked at compile time.
- Assertions: `expect(locator)` with `to_be_visible`, `to_be_hidden`, `to_be_attached`, `to_be_checked`, `to_contain_text`, `to_have_value`, `to_have_count`, `to_have_texts`, `to_match_image`, `to_match_semantic`, `to_satisfy`, and `.not()`. They retry in virtual time. Always end them with `?`; an unused expectation is a warning.
- `h.state()` reads the app state and `h.messages()` the typed message log.

## Named tasks

Name async work in the app so tests can control it:

```rust
icedwright_probe::task_name!(pub SaveNote: Result<Note, ApiError>);
// in update:
Task::perform(SaveNote::task(api.save(note)), Message::Saved)
```

In a test, `ui.tasks().rules().hold::<SaveNote>()` holds it, then `release::<SaveNote>()`, `resolve::<SaveNote>(value)`, `fail::<SaveNote>(error)` or `replace::<SaveNote>(|out| ..)`. The types are checked: `resolve` only takes the task's output type.

## Rules that keep tests reliable

- Never sleep or add fixed delays. Wait for a condition with `expect` or an action; time passes on the virtual clock.
- Do not add retries for a flaky test. Find the race; the trace shows every step and frame.
- Visual snapshots render with tiny-skia and bundled fonts. Run them under `cargo nextest run` (one test per process); under plain `cargo test` they fail with a fixed error.
- New or changed snapshot baselines are written only with `ICEDWRIGHT_UPDATE=always`, which is refused when `CI` is set. Review them with `cargo icedwright review`.
- In CI, upload `target/icedwright/` (or `ICEDWRIGHT_OUT_DIR`) when a job fails: it holds the traces, failed snapshots and coverage.

## When a test fails

Read the report first: it names the locator step that matched nothing, the closest node, the call log and whether the app was idle. A person then opens the trace in studio. An agent, or anyone without a display, gets the same facts from `cargo icedwright`, which reads traces with studio's own model:

```sh
cargo icedwright tests run <filter> --json              # run headless; failing tests, their output and trace paths
cargo icedwright trace show <trace> --json              # outcome, failure reason, closest node, every step
cargo icedwright trace step <trace> <n> --json          # one step: call, log, attempts, tasks, messages, source
cargo icedwright trace step <trace> <n> --tree          # the semantic tree after the step, as YAML
cargo icedwright trace step <trace> <n> --frame action --out /tmp/step.png   # the frame it acted on, outlined, with the press marked
cargo icedwright trace locate <trace> <n> --at x,y --json   # locators for the node at a point
cargo icedwright trace query <trace> <n> '<selector>' --json  # what a selector matches, with bounds
```

In the icedwright repository, `cargo test -p examples-todo --test studio_demo` writes a trace with every kind of step to try these on, `target/icedwright/traces/examples-todo/the_studio_demo.iwtrace`.

Steps are numbered from 1, as `trace show` lists them; every `--json` report has a versioned `schema` field. Start with `trace show`, read the failing step with `trace step`, look at its `--frame action` PNG and its `--tree`, then use `trace query` to test a fixed locator against the tree before changing the test, and `trace locate` to get the recommended locator for what is on screen. `tests run` exits 3 when a test failed and `trace query` exits 4 when a selector does not parse. `cargo icedwright review list --json` lists pending visual snapshots with the paths of their actual, expected and diff images, and `coverage show --json` reads a coverage report. The [Command line](https://sam-ruff.github.io/icedwright/reference/command-line/) reference has every field.

In studio, select the failing step (it opens there), compare its Before and After frames, use the Tree tab to see what was on screen, and use Pick locator to get a locator that matches what you meant.

More: [Your first test](https://sam-ruff.github.io/icedwright/first-test/), [Adopting icedwright in an existing app](https://sam-ruff.github.io/icedwright/guides/adopting-icedwright-in-an-existing-app/), [Debugging a failure](https://sam-ruff.github.io/icedwright/guides/debugging-a-failure/), [Running in CI](https://sam-ruff.github.io/icedwright/guides/running-in-ci/).
