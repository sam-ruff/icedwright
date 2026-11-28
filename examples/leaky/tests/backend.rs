//! Built as it ships, on iced's `smol` executor, the app has no paused clock for the harness
//! to move, and the harness refuses it before booting.

#![cfg(not(feature = "tokio"))]

mod common;

use icedwright::HarnessError;

// --8<-- [start:smol]
// milestone: Core
#[test]
fn a_smol_build_is_refused_as_a_non_tokio_time_backend() -> icedwright::Result {
    let Err(error) = common::harness() else {
        return Err(common::unexpected(
            "the harness booted an app built on smol",
        ));
    };
    let icedwright::Error::Harness(HarnessError::NonTokioTimeBackend { executor, .. }) = &error
    else {
        return Err(error);
    };
    assert!(executor.contains("smol"), "{executor}");
    let message = error.to_string();
    assert!(message.contains("features = [\"tokio\"]"), "{message}");
    Ok(())
}
// --8<-- [end:smol]
