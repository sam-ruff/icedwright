//! icedwright studio: the trace viewer, the headed view, the inspector and recorder over a
//! running app, snapshot review and coverage, as one iced app built with iced-cube.
//!
//! Everything studio does outside its window goes through [`Services`], injected through
//! [`Studio::new`], so studio is tested with icedwright itself through [`program`].

#![forbid(unsafe_code)]
#![deny(missing_docs)]

pub mod args;
pub mod coverage;
mod error;
pub mod export;
#[cfg(test)]
use icedwright_insight::fixture;
mod frame;
pub mod headed;
pub mod highlight;
pub mod inspect;
pub mod keys;
pub mod model;
pub mod recorder;
pub mod review;
pub mod runner;
mod services;
mod studio;
pub mod style;
mod view;
pub mod viewer;
mod widgets;

pub use error::StudioError;
pub use frame::FrameImage;
pub use services::{
    Contents, Desktop, Exports, FoundTrace, FsExports, FsTraces, LiveApp, LiveHandle, LiveSnapshot,
    NoHeaded, NotifyWatcher, Observed, PortalDesktop, RECENT, RemoteConnector, SaveAnswer,
    Services, SocketConnector, SourceWatcher, TraceSource, is_source, pick_socket,
};
pub use studio::{
    Appearance, CoverageView, HeadedStatus, HeadedTest, HeadedView, InspectorView, Listener,
    Message, Mode, Notice, RecorderView, ReviewView, StartMode, Studio, TestResult, TraceView,
    WorkspaceTests,
};

use iced::Font;

/// The faces studio draws with, bundled into the binary so a real window looks like the
/// harness's renders on any machine: Inter for text and JetBrains Mono for code.
pub const FONTS: &[&[u8]] = icedwright::fonts::BUNDLED;

/// Studio's text face.
pub const SANS: Font = Font::with_name("Inter");

/// Studio as an iced program, for `main` and for studio's own icedwright tests.
pub fn program(
    services: Services,
    start: StartMode,
    appearance: Appearance,
) -> iced::Application<impl iced::Program<State = Studio, Message = Message, Theme = iced::Theme>> {
    let _ = iced_cube::theme::set_font(SANS);
    let mut application = iced::application(
        move || Studio::new(services.clone(), start.clone(), appearance),
        Studio::update,
        Studio::view,
    )
    .title(Studio::title)
    .subscription(Studio::subscription)
    .theme(Studio::theme)
    .default_font(SANS);
    for font in FONTS {
        application = application.font(*font);
    }
    application
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A font's family as its name table spells it in UTF-16, as TrueType stores it.
    fn names(font: &[u8], family: &str) -> bool {
        let wide: Vec<u8> = family.encode_utf16().flat_map(u16::to_be_bytes).collect();
        font.windows(wide.len()).any(|w| w == wide.as_slice())
    }

    #[test]
    fn the_binary_carries_the_text_and_code_faces_it_names() {
        let family = |font: Font| match font.family {
            iced::font::Family::Name(name) => name,
            _ => "",
        };
        for wanted in [family(SANS), family(style::MONO)] {
            assert!(
                FONTS.iter().any(|font| names(font, wanted)),
                "no bundled font is {wanted}"
            );
        }
    }
}
