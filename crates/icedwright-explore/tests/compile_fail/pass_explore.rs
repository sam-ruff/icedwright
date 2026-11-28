// An exploration and a model-based exploration that are built and run compile.

use icedwright::prelude::*;
use icedwright_explore::{Explore, Model, ModelDriver};
use proptest::prelude::*;

#[derive(Debug, Clone)]
enum Message {
    Done(bool),
}

#[derive(Debug, Default)]
struct App {
    done: bool,
}

fn update(app: &mut App, message: Message) {
    let Message::Done(done) = message;
    app.done = done;
}

fn view(app: &App) -> iced::Element<'_, Message> {
    icedwright_probe::semantic(iced::widget::checkbox(app.done).on_toggle(Message::Done))
        .role(role::CheckBox)
        .name("Done")
        .checked(app.done)
        .into()
}

fn launch() -> icedwright::Result<Harness<impl TestProgram<State = App, Message = Message>>> {
    Harness::new(iced::application(App::default, update, view).theme(iced::Theme::Light))
}

#[derive(Debug, Clone, Default)]
struct Checks(bool);

impl Model for Checks {
    type Action = bool;

    fn actions(&self) -> BoxedStrategy<bool> {
        any::<bool>().boxed()
    }

    fn apply(&mut self, action: &bool) {
        self.0 = *action;
    }
}

struct Driver;

impl<P: TestProgram> ModelDriver<Checks, P> for Driver {
    fn perform(&self, harness: &mut Harness<P>, action: &bool) -> icedwright::Result {
        harness.get_by_role(role::CheckBox).set_checked(*action)?;
        Ok(())
    }

    fn agrees(&self, harness: &mut Harness<P>, model: &Checks) -> icedwright::Result {
        expect(harness.get_by_role(role::CheckBox)).to_be_checked_with(Checked::from(model.0))
    }
}

fn main() -> Result<(), icedwright_explore::ExploreError> {
    let _report = Explore::new(launch)
        .name("pass_explore::tree")
        .cases(2)
        .invariant("never panics in view", |app, _| match app.done {
            true | false => Ok(()),
        })
        .run()?;
    let _report = Explore::new(launch)
        .name("pass_explore::model")
        .cases(2)
        .against(Checks::default(), Driver)
        .run()?;
    Ok(())
}
