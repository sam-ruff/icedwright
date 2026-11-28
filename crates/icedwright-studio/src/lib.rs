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
mod fixture;
mod frame;
pub mod headed;
pub mod inspect;
pub mod keys;
pub mod model;
pub mod recorder;
pub mod review;
mod services;
mod studio;
pub mod style;
mod view;
pub mod viewer;
mod widgets;

pub use error::StudioError;
pub use frame::FrameImage;
pub use services::{
    Contents, Exports, FsExports, FsTraces, LiveApp, LiveHandle, LiveSnapshot, NoHeaded, Observed,
    RemoteConnector, Services, SocketConnector, TraceSource, pick_socket,
};
pub use studio::{
    Appearance, CoverageView, HeadedStatus, HeadedTest, HeadedView, InspectorView, Message, Mode,
    Notice, RecorderView, ReviewView, StartMode, Studio, TraceView,
};

use iced::Font;

/// Studio as an iced program, for `main` and for studio's own icedwright tests.
pub fn program(
    services: Services,
    start: StartMode,
    appearance: Appearance,
) -> iced::Application<impl iced::Program<State = Studio, Message = Message, Theme = iced::Theme>> {
    let _ = iced_cube::theme::set_font(Font::with_name("Inter"));
    iced::application(
        move || Studio::new(services.clone(), start.clone(), appearance),
        Studio::update,
        Studio::view,
    )
    .title(Studio::title)
    .subscription(Studio::subscription)
    .theme(Studio::theme)
    .default_font(Font::with_name("Inter"))
}
