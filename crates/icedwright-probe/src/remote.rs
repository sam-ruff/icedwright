//! The endpoint that lets another process drive a running app over a Unix socket
//! (`docs/plan/remote.md`).
//!
//! [`run`] or [`attach`] wraps the app's program in [`Remote`], which puts a [`Root`] around
//! every window's view, answers requests from the socket in `update`, collects trees with
//! [`RawRecorder`](crate::RawRecorder) through `task::widget` and pixels through
//! `window::screenshot`. The endpoint opens only when `ICEDWRIGHT_REMOTE` is set, and refuses
//! in a release profile unless the `remote-in-release` feature is on.

#[cfg(not(unix))]
compile_error!(
    "icedwright-probe's `remote` feature needs Unix sockets. The Windows named-pipe transport \
     is planned for a milestone after \"Remote and MCP\" (docs/plan/remote.md); build the probe \
     without `remote` on Windows."
);

#[cfg(unix)]
mod collect;
#[cfg(unix)]
mod dispatch;
#[cfg(unix)]
mod endpoint;
#[cfg(unix)]
mod keys;
#[cfg(unix)]
mod oskeys;
#[cfg(unix)]
mod policy;
#[cfg(unix)]
mod program;
#[cfg(unix)]
mod root;
#[cfg(unix)]
mod tasks;
#[cfg(unix)]
mod transport;

#[cfg(unix)]
pub use crate::wire::{from_iced, to_iced};
#[cfg(unix)]
pub use dispatch::{ClientId, Effect, FeedView, ProbeState, dispatch};
#[cfg(unix)]
pub use endpoint::{Inbound, Outbox, serve};
#[cfg(unix)]
pub use keys::{KeyHub, synthetic_keys};
#[cfg(unix)]
pub use oskeys::{Backend, KeyInjector, OsKey, choose_backend, inject, os_keys};
#[cfg(unix)]
pub use policy::{Decision, DirFacts, Refusal, SocketPlan, Startup, check_dir, decide};
#[cfg(unix)]
pub use program::{Probe, ProbeMessage, Remote, RemoteState, Wrapped, attach, run};
#[cfg(unix)]
pub use root::Root;
#[cfg(unix)]
pub use tasks::{RemoteExecutor, Resolver, TaskEvent, TaskHub};
#[cfg(unix)]
pub use transport::{Listener, Socket, UnixEndpoint, UnixSocket};
