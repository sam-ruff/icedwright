//! `icedwright-check`'s `Driver` over a session, so remote `expect` runs the harness's retry
//! loop on real time.

use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use icedwright_check::{Assertion, Driver, RetryPolicy, Waited, retry};
use icedwright_locator::Locator;
use icedwright_semantics::SemanticTree;
use tokio::runtime::{Handle, Runtime, RuntimeFlavor};
use tokio::time::Instant;

use crate::error::{RemoteError, Result};
use crate::session::Session;

/// How a synchronous caller waits on the session's futures.
#[derive(Debug, Clone)]
pub(crate) enum Block {
    /// `RemoteApp`'s own current-thread runtime, driven by `Runtime::block_on`.
    Runtime(Arc<Runtime>),
    /// A multi-thread runtime's handle, from inside `block_in_place`.
    Handle(Handle),
}

impl Block {
    pub fn block_on<F: Future>(&self, future: F) -> F::Output {
        match self {
            Block::Runtime(runtime) => runtime.block_on(future),
            Block::Handle(handle) => handle.block_on(future),
        }
    }

    /// The runtime's clock, which tests pause.
    pub fn now(&self) -> Instant {
        let _entered = match self {
            Block::Runtime(runtime) => runtime.enter(),
            Block::Handle(handle) => handle.enter(),
        };
        Instant::now()
    }
}

/// The driver an assertion runs over. `settle` takes a fresh tree, `wait` long-polls for the
/// generation to rise, and the clock is real.
pub(crate) struct RemoteDriver<'a> {
    pub block: &'a Block,
    pub session: &'a mut Session,
}

impl Driver for RemoteDriver<'_> {
    type Error = RemoteError;
    type Instant = Instant;
    type Duration = Duration;
    type RealInstant = Instant;

    fn settle(&mut self) -> Result<()> {
        self.block.block_on(self.session.refresh())
    }

    fn tree(&mut self) -> Result<&SemanticTree> {
        self.session
            .view
            .tree
            .as_ref()
            .ok_or_else(|| RemoteError::NotReady {
                reason: "no tree has been taken yet".to_owned(),
            })
    }

    fn now(&self) -> Instant {
        self.block.now()
    }

    fn deadline(&self, after: Duration) -> Instant {
        self.block.now() + after
    }

    fn real_now(&self) -> Instant {
        self.block.now()
    }

    fn wait(&mut self, deadline: Instant, _began: Instant) -> Result<Waited<Instant>> {
        self.block.block_on(self.session.wait_change(deadline))?;
        Ok(Waited {
            at: self.block.now(),
            idle_since: None,
            external: Vec::new(),
            ceiling_reached: false,
        })
    }
}

/// What one `expect` asks for.
#[derive(Debug, Clone)]
pub(crate) struct Expectation<'a> {
    pub locator: &'a Locator,
    pub assertion: &'a Assertion,
    pub negated: bool,
    pub timeout: Option<Duration>,
}

/// Runs an assertion until it holds or its timeout passes.
pub(crate) fn run_expect(
    block: &Block,
    session: &mut Session,
    expectation: &Expectation<'_>,
) -> Result<()> {
    let timeout = expectation.timeout.unwrap_or(session.config.timeout);
    let mut driver = RemoteDriver { block, session };
    let mut policy = RetryPolicy::new(timeout);
    policy.negated = expectation.negated;
    let assertion = expectation.assertion;
    let locator = expectation.locator;
    retry(
        &mut driver,
        assertion.name(),
        &|tree| assertion.evaluate(tree, locator),
        &policy,
    )
    .map(|_| ())
}

/// The current runtime's handle, if it can block a worker with `block_in_place`.
pub(crate) fn multi_thread_handle() -> Result<Handle> {
    let handle = Handle::try_current().map_err(|_| {
        RemoteError::Refused("AsyncRemoteApp must be used inside a tokio runtime".to_owned())
    })?;
    if handle.runtime_flavor() != RuntimeFlavor::MultiThread {
        return Err(RemoteError::Refused(
            "AsyncRemoteApp::expect runs the blocking retry loop with block_in_place, which \
             needs a multi-thread tokio runtime"
                .to_owned(),
        ));
    }
    Ok(handle)
}
