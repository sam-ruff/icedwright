//! Drive a running iced app, built with `icedwright-probe`'s `remote` feature, from another
//! process with the harness's locators, actions and `expect`.
//!
//! [`RemoteApp`] launches or connects to the app and blocks on its own runtime, like the
//! harness. Locators resolve in the client, against trees the probe records; actions wait
//! until their target is actionable and send guarded input; `expect` runs
//! `icedwright-check`'s retry loop on real time, and every wait ends on a condition, with
//! [`RemoteConfig::timeout`] (30 seconds) as the bound. [`AsyncRemoteApp`] is the async core
//! and [`RemoteClient`] the mockable interface the MCP server uses.

#![deny(missing_docs)]
#![warn(clippy::must_use_candidate, clippy::return_self_not_must_use)]

#[cfg(not(unix))]
compile_error!(
    "icedwright-remote talks to the probe over Unix sockets; the Windows named-pipe transport \
     is planned for a milestone after \"Remote and MCP\" (docs/plan/remote.md)."
);

mod app;
mod client;
mod config;
mod connection;
mod convert;
mod driver;
mod error;
mod expect;
mod handle;
#[cfg(feature = "harness")]
mod harness;
mod launch;
mod macros;
pub mod prelude;
mod session;
mod transport;

pub use app::{AsyncRemoteApp, RemoteApp};
#[cfg(any(test, feature = "mock"))]
pub use client::MockRemoteClient;
pub use client::{AppId, AppInfo, LaunchSpec, RemoteClient, RemoteHub, TreeSnapshot};
pub use config::{RemoteConfig, TIMEOUT_ENV};
pub use connection::{Connection, ConnectionExt, FramedConnection, RawReply};
pub use error::{RemoteError, Result};
pub use expect::{RemoteExpect, expect};
pub use handle::{RemoteHandle, RemoteKeyboard, RemoteTasks, RuleId, TaskId};
#[cfg(all(test, feature = "harness"))]
pub use harness::MockHarnessTarget;
#[cfg(feature = "harness")]
pub use harness::{HarnessConnection, HarnessConnectionBuilder, HarnessTarget, Served, answer};
pub use session::{RemoteAction, Target};
pub use transport::{Transport, UnixTransport};

pub use icedwright_check::{ActionReport, Assertion, ValueMatch};
pub use icedwright_locator::{
    AnyRole, IntoLocator, Locator, RoleKind, RoleType, Scope, TextMatch, role,
};
pub use icedwright_protocol::{Generation, Notification, RawWindowInfo, WindowOrdinal};
pub use icedwright_semantics::SemanticTree;
pub use icedwright_types::{Chord, Frame};

#[doc(hidden)]
pub use macros::__private;
