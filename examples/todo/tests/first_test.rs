//! The test "Your first test" walks through, on the plain build of the todo app.

// --8<-- [start:add]
use icedwright::{Harness, chord, expect, role};
use todo::store::MemoryStore;
use todo::{Annotations, program};

// milestone: Core
#[test]
fn adds_an_item() -> icedwright::Result {
    let mut h = Harness::new(program(Box::new(MemoryStore::default()), Annotations::Off))?;
    let mut field = h.get_by_role(role::TextBox);
    field.fill("Buy milk")?;
    field.press(chord!(Enter))?;
    expect(h.get_by_text("Buy milk")).to_be_visible()?;
    Ok(())
}
// --8<-- [end:add]

// --8<-- [start:fail]
// milestone: Core
#[test]
fn a_failing_expect_says_what_it_found() -> icedwright::Result {
    let mut h = Harness::new(program(Box::new(MemoryStore::default()), Annotations::Off))?;
    let mut field = h.get_by_role(role::TextBox);
    field.fill("Buy milk")?;
    field.press(chord!(Enter))?;
    let Err(error) = expect(h.get_by_text("Buy bread")).to_be_visible() else {
        return Err(icedwright::Error::other(std::io::Error::other(
            "Buy bread was never added",
        )));
    };
    insta::with_settings!({ filters => vec![(r"\S*[/\\]traces[/\\](\S+)[/\\]", "[traces]/$1/")] }, {
        insta::assert_snapshot!(error.to_string());
    });
    Ok(())
}
// --8<-- [end:fail]
