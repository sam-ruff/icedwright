//! The `notes` app booted against its in-process fake server and a recording desktop, with a
//! fresh data directory for each test.

#![allow(
    dead_code,
    reason = "each test binary uses a different part of this module"
)]

use std::ops::{Deref, DerefMut};
use std::path::PathBuf;

use iced::futures::FutureExt;
use iced::futures::future::BoxFuture;
use icedwright::HarnessBuilder;
use icedwright::fake::Calls;
use icedwright::prelude::*;
use notes::{Desktop, Locale, Message, Notes, fake};

// --8<-- [start:fake-desktop]
/// A desktop that records every link it is asked to open. Its picker answers `None`, so a
/// test that imports through it holds `notes::desktop::PickFile` and resolves it.
#[derive(Debug, Clone)]
pub struct FakeDesktop {
    pub opened: Calls<String, Result<(), String>>,
}

impl Default for FakeDesktop {
    fn default() -> Self {
        Self {
            opened: Calls::new("desktop.open_url").reply_with(|_| Ok(())),
        }
    }
}

impl Desktop for FakeDesktop {
    fn open_url(&self, url: &str) -> Result<(), String> {
        self.opened
            .call(url.to_owned())
            .unwrap_or_else(|unanswered| Err(unanswered.to_string()))
    }

    fn pick_file(&self) -> BoxFuture<'static, Option<PathBuf>> {
        async { None }.boxed()
    }
}
// --8<-- [end:fake-desktop]

/// What the app is built from, kept by the test so it can look at the fakes afterwards.
#[derive(Debug)]
pub struct Services {
    pub server: fake::Handle,
    pub desktop: FakeDesktop,
    pub dir: TempDir,
}

impl Services {
    /// Fresh fakes and an empty data directory named after `test`.
    pub fn new(test: &str) -> icedwright::Result<Self> {
        Ok(Self {
            server: fake::Handle::new(),
            desktop: FakeDesktop::default(),
            dir: TempDir::for_test("examples-notes", test)?,
        })
    }

    // --8<-- [start:services]
    /// The app over these services.
    pub fn program(&self) -> impl TestProgram<State = Notes, Message = Message> + use<> {
        notes::program(
            Box::new(self.server.clone()),
            Box::new(self.desktop.clone()),
            self.dir.path().to_owned(),
            Locale::EN_GB,
        )
    }
    // --8<-- [end:services]

    /// Boots the app with the builder's configuration.
    pub fn boot<P: TestProgram>(self, builder: HarnessBuilder<P>) -> icedwright::Result<App<P>> {
        Ok(App {
            ui: builder.build()?,
            services: self,
        })
    }
}

/// A booted harness with the services it runs on. It derefs to the harness, so tests read
/// `ui.get_by_role(..)` as on a bare one. The harness is dropped before the data directory.
#[derive(Debug)]
pub struct App<P: TestProgram> {
    pub ui: Harness<P>,
    pub services: Services,
}

impl<P: TestProgram> App<P> {
    pub fn server(&self) -> &fake::Handle {
        &self.services.server
    }

    pub fn desktop(&self) -> &FakeDesktop {
        &self.services.desktop
    }

    pub fn data_dir(&self) -> PathBuf {
        self.services.dir.path().to_owned()
    }

    /// Ends this run and keeps its services, so the next boot sees the same data directory.
    pub fn into_services(self) -> Services {
        let App { ui, services } = self;
        drop(ui);
        services
    }
}

/// The app at its default size, against these services.
pub fn reboot(
    services: Services,
) -> icedwright::Result<App<impl TestProgram<State = Notes, Message = Message>>> {
    let builder = Harness::builder(services.program());
    services.boot(builder)
}

impl<P: TestProgram> Deref for App<P> {
    type Target = Harness<P>;

    fn deref(&self) -> &Harness<P> {
        &self.ui
    }
}

impl<P: TestProgram> DerefMut for App<P> {
    fn deref_mut(&mut self) -> &mut Harness<P> {
        &mut self.ui
    }
}

/// The name of the running test, which libtest and nextest give its thread.
pub fn test_name() -> String {
    std::thread::current()
        .name()
        .unwrap_or("main")
        .replace("::", "-")
}

/// The app at its default size, against the sample notes.
pub fn harness() -> icedwright::Result<App<impl TestProgram<State = Notes, Message = Message>>> {
    reboot(Services::new(&test_name())?)
}

/// Opens "Garden plan" from the note list, as a person would. Each row's link has the row's
/// bounds, so the two annotations merge and the row's `ListItem` role is the one reported.
pub fn open_garden_plan<P: TestProgram>(ui: &mut Harness<P>) -> icedwright::Result {
    ui.get_by_role(role::ListItem).name("Garden plan").click()?;
    expect(ui.get_by_role(role::TextBox).name("Title")).to_have_value("Garden plan")
}
