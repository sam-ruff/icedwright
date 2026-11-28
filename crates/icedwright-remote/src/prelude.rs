//! What most remote tests need: `use icedwright_remote::prelude::*;`.

pub use crate::app::RemoteApp;
pub use crate::config::RemoteConfig;
pub use crate::error::{RemoteError, Result};
pub use crate::expect::expect;
pub use crate::handle::RemoteHandle;
pub use crate::{chord, keystroke, sel};
pub use icedwright_locator::{AnyRole, Locator, Scope, TextMatch, role};
pub use icedwright_probe::{Fallible, TaskName};
pub use std::ops::Not as _;
