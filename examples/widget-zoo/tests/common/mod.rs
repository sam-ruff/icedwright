//! The harness every `widget-zoo` suite starts from, and the small helpers they share.

#![allow(dead_code, reason = "each suite uses its own subset of these helpers")]

use icedwright::prelude::*;
use icedwright::snapshot::YamlOptions;
use icedwright::{ActionError, ActionFailure};
use icedwright_semantics::yaml;
use widget_zoo::{Message, Page, Zoo};

/// The zoo opened at `page`.
pub fn harness(
    page: Page,
) -> icedwright::Result<Harness<impl TestProgram<State = Zoo, Message = Message>>> {
    Harness::new(widget_zoo::program(page))
}

/// The YAML of every window, without bounds or ids, the form the snapshots hold.
pub fn window_yaml<P: TestProgram>(h: &mut Harness<P>) -> icedwright::Result<String> {
    let tree = h.tree()?;
    Ok(tree
        .roots()
        .iter()
        .map(|root| yaml::write(&tree, *root, &YamlOptions::default()))
        .collect())
}

/// The action error inside `result`, or an error saying the action unexpectedly passed.
pub fn action_error<T: std::fmt::Debug>(
    result: icedwright::Result<T>,
) -> icedwright::Result<ActionError> {
    match result {
        Err(icedwright::Error::Action(error)) => Ok(error),
        Err(other) => Err(other),
        Ok(value) => Err(icedwright::Error::other(std::io::Error::other(format!(
            "the action was expected to fail, and gave {value:?}"
        )))),
    }
}

/// The reason inside an action error.
pub fn reason(error: &ActionError) -> &ActionFailure {
    &error.reason
}
