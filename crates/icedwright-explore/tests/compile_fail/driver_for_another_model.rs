// A driver written for one model cannot drive another.

use icedwright::prelude::*;
use icedwright_explore::{Explore, Model, ModelDriver};
use proptest::prelude::*;

#[derive(Debug, Clone)]
enum Message {}

fn view(_: &()) -> iced::Element<'_, Message> {
    iced::widget::text("idle").into()
}

fn launch() -> icedwright::Result<Harness<impl TestProgram<State = (), Message = Message>>> {
    Harness::new(iced::application(|| (), |_: &mut (), _: Message| {}, view))
}

#[derive(Debug, Clone, Default)]
struct Lights(bool);

impl Model for Lights {
    type Action = bool;

    fn actions(&self) -> BoxedStrategy<bool> {
        any::<bool>().boxed()
    }

    fn apply(&mut self, action: &bool) {
        self.0 = *action;
    }
}

#[derive(Debug, Clone, Default)]
struct Volume(u8);

impl Model for Volume {
    type Action = u8;

    fn actions(&self) -> BoxedStrategy<u8> {
        any::<u8>().boxed()
    }

    fn apply(&mut self, action: &u8) {
        self.0 = *action;
    }
}

struct LightsDriver;

impl<P: TestProgram> ModelDriver<Lights, P> for LightsDriver {
    fn perform(&self, _: &mut Harness<P>, _: &bool) -> icedwright::Result {
        Ok(())
    }

    fn agrees(&self, _: &mut Harness<P>, _: &Lights) -> icedwright::Result {
        Ok(())
    }
}

fn main() {
    let _ = Explore::new(launch).against(Volume::default(), LightsDriver).run();
}
