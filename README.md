# icedwright

Playwright-style tests for [iced](https://iced.rs) 0.14 applications. A test finds widgets by role and name, acts on them once they are visible and enabled, and retries its assertions, while the app's tasks run on a virtual clock so nothing waits in real time.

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

## Status

Early days. It runs on iced 0.14 only, it is tested on Linux first, and the API will change before 1.0.

## Licence

MIT or Apache-2.0, at your option.
