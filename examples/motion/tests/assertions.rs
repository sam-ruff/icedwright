//! Retrying assertions against `motion`: they move virtual time themselves, `during` holds a
//! state for a window, and a failure says how many attempts it made.

mod common;

use icedwright::prelude::*;

// --8<-- [start:retry]
// milestone: Core
#[test]
fn the_toast_comes_and_goes_without_the_test_advancing_time() -> icedwright::Result {
    let mut h = common::still()?;
    h.get_by_role(role::Button).name("Notify").click()?;
    let start = h.now();
    expect(h.get_by_role(role::Status).name("Saved")).to_be_visible()?;
    expect(h.get_by_role(role::Status).name("Saved")).to_be_hidden()?;
    // The toast's 4 s start at the first frame after the click.
    assert_eq!(
        h.now() - start,
        VirtualDuration::from(motion::TOAST_FOR) + common::frame()
    );
    expect(h.get_by_role(role::Status).name("Saved"))
        .during(VirtualDuration::from_secs(2))
        .to_be_hidden()?;
    Ok(())
}
// --8<-- [end:retry]

// --8<-- [start:attempts]
// milestone: Core
#[test]
fn a_failed_assertion_on_the_spinner_counts_its_attempts() -> icedwright::Result {
    let mut h = common::holding_load()?;
    h.get_by_role(role::Button).name("Load").click()?;
    let result = expect(h.get_by_role(role::ProgressIndicator).name("Loading"))
        .timeout(VirtualDuration::from_secs(1))
        .to_be_hidden();
    let Err(icedwright::Error::Expect(error)) = result else {
        return Err(icedwright::Error::other(std::io::Error::other(format!(
            "the spinner was expected to stay up, got {result:?}"
        ))));
    };
    let text = error.to_string();
    // One attempt at the start and one after each of the hundred 10 ms frames.
    assert!(
        text.contains("after 1.000 s of virtual time, 101 attempts"),
        "{text}"
    );
    Ok(())
}
// --8<-- [end:attempts]
