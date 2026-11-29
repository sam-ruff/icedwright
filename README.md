# icedwright

Playwright-style tests for [iced](https://iced.rs) 0.14 applications. A test finds widgets by role and name, acts on them once they are visible and enabled, and retries its assertions, while the app's tasks run on a virtual clock so nothing waits in real time.

What you get:

- Tests with no sleeps that give the same result on every run, because timers, tasks and animations run in test time.
- Control of the app's async work from the test: hold a named task, answer it, fail it or change its result.
- Failure reports that name what was expected, what was found and the closest match, with a screenshot and a trace.
- icedwright studio, which opens that trace and steps through every action with its frames, or runs a test live so you can pause and step it, like Playwright's trace viewer and UI mode.
- Mistakes caught while compiling, such as filling a button or a misspelt key name.

![icedwright studio showing a failed test: the actions list, the frame at the failing step with the closest match outlined, and the failure report](https://raw.githubusercontent.com/sam-ruff/icedwright/main/site/assets/studio-trace.png)

Docs: https://sam-ruff.github.io/icedwright/

```sh
cargo add --dev icedwright
```

```rust
use icedwright::{Harness, chord, expect, role};
use todo::store::MemoryStore;
use todo::{Annotations, program};

#[test]
fn adds_an_item() -> icedwright::Result {
    let mut h = Harness::new(program(Box::new(MemoryStore::default()), Annotations::Off))?;
    let mut field = h.get_by_role(role::TextBox);
    field.fill("Buy milk")?;
    field.press(chord!(Enter))?;
    expect(h.get_by_text("Buy milk")).to_be_visible()?;
    Ok(())
}
```

Tests are plain `#[test]` functions. A widget's role decides at compile time what a test can do with it, so filling a button or checking a text box does not build. iced reports little about its own widgets, so a plain button needs a one-line annotation from `icedwright-probe` before a test can find it as a button.

## Using it in your app

Move the app into a library function that builds the iced application without running it, so `main` and the tests share it:

```rust
pub fn program() -> iced::Application<impl iced::Program<State = App, Message = Message, Theme = iced::Theme>> {
    iced::application(App::default, App::update, App::view).title("My app")
}
```

`main.rs` becomes `my_app::program().run()`. Then add the crates. The probe is a normal dependency so its annotations compile in, but it does nothing without the `semantics` feature, which only tests turn on:

```toml
[dependencies]
icedwright-probe = "0.1"

[dev-dependencies]
icedwright = "0.0"
icedwright-probe = { version = "0.1", features = ["semantics"] }
```

Text inputs are found as they are. Wrap buttons, checkboxes and anything else you want to find by role:

```rust
use icedwright_probe::{role, semantic};

semantic(button("Save").on_press(Message::Save)).role(role::Button).name("Save")
```

Write tests in `tests/` and run them with `cargo test` (or `cargo nextest run`).

## Running and opening tests in studio

```sh
cargo install icedwright-cli icedwright-studio
```

- A failing test writes `target/icedwright/traces/<crate>/<test>.iwtrace` and prints the command that opens it: `cargo icedwright trace open <file>`. `ICEDWRIGHT_TRACE=always` keeps traces of passing tests too.
- Without a display, `cargo icedwright trace show <file>` prints the failure and every step, and `trace step`, `trace locate` and `trace query` give what studio's panels and locator picker show, as text or with `--json` for an agent.
- To watch tests live, start `icedwright-studio headed` and run `ICEDWRIGHT_HEADED=1 cargo test`. `ICEDWRIGHT_HEADED=step` pauses before every action, and `ICEDWRIGHT_SLOW_MO=250ms` slows the frames down. Studio's Headed view can also list the workspace's tests and run them itself, with `cargo-nextest` installed.

## A skill for coding agents

The repository is a Claude Code plugin marketplace with an `icedwright` skill that teaches an agent to set up, write, run and debug these tests:

```text
/plugin marketplace add sam-ruff/icedwright
/plugin install icedwright@icedwright
```

[Adopting icedwright in an existing app](https://sam-ruff.github.io/icedwright/guides/adopting-icedwright-in-an-existing-app/) lists every change a real app needs, and [Your first test](https://sam-ruff.github.io/icedwright/first-test/) walks through one from start to finish.

## Status

Early days. It runs on iced 0.14 only, it is tested on Linux first, and the API will change before 1.0.

## Licence

MIT or Apache-2.0, at your option.
