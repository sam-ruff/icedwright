//! icedwright studio: the trace viewer, the inspector and recorder over a running app,
//! snapshot review, the headed view and coverage, as one iced app built with iced-cube.
//!
//! Everything studio does outside its window goes through [`Services`], injected through
//! [`Studio::new`], so studio is tested with icedwright itself through [`program`].

#![forbid(unsafe_code)]
#![deny(missing_docs)]

pub mod args;
pub mod coverage;
mod error;
#[cfg(test)]
mod fixture;
mod frame;
pub mod headed;
pub mod inspect;
pub mod model;
pub mod recorder;
pub mod review;
mod services;
mod studio;
mod view;
mod widgets;

pub use error::StudioError;
pub use frame::FrameImage;
pub use services::{
    FsTraces, LiveApp, LiveHandle, LiveSnapshot, NoHeaded, Observed, RemoteConnector, Services,
    SocketConnector, TraceSource, pick_socket,
};
pub use studio::{
    CoverageView, DetailTab, HeadedTest, HeadedView, InspectorView, Message, Mode, RecorderView,
    ReviewView, StartMode, Studio, TraceView,
};

use iced::Font;

/// Studio as an iced program, for `main` and for studio's own icedwright tests.
pub fn program(
    services: Services,
    start: StartMode,
) -> iced::Application<impl iced::Program<State = Studio, Message = Message, Theme = iced::Theme>> {
    let _ = iced_cube::theme::set_font(Font::with_name("Inter"));
    iced::application(
        move || Studio::new(services.clone(), start.clone()),
        Studio::update,
        Studio::view,
    )
    .title(Studio::title)
    .subscription(Studio::subscription)
    .theme(iced_cube::theme::light())
    .default_font(Font::with_name("Inter"))
}
