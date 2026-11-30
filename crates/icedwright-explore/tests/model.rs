//! Model-based exploration of a counter: a reference model generates the actions, a driver
//! performs them through typed handles, and the app is checked against the model after every
//! step.

use iced::widget::{button, checkbox, column, text};
use iced::{Element, Theme};
use icedwright::prelude::*;
use icedwright_explore::{Explore, ExploreError, Model, ModelDriver};
use icedwright_probe::semantic;
use proptest::prelude::*;

#[derive(Debug, Clone, PartialEq)]
enum Message {
    Increment,
    Decrement,
    Fast(bool),
}

#[derive(Debug, Default)]
struct Counter {
    count: u32,
    fast: bool,
    /// Decrement takes one too many once the count passes this, when set.
    broken_above: Option<u32>,
}

impl Counter {
    fn step(&self) -> u32 {
        if self.fast { 2 } else { 1 }
    }

    fn update(&mut self, message: Message) {
        match message {
            Message::Increment => self.count += self.step(),
            Message::Decrement => {
                let extra = match self.broken_above {
                    Some(limit) if self.count > limit => 1,
                    _ => 0,
                };
                self.count = self.count.saturating_sub(self.step() + extra);
            }
            Message::Fast(fast) => self.fast = fast,
        }
    }

    fn view(&self) -> Element<'_, Message> {
        let decrement = button(text("Decrement"))
            .on_press_maybe((self.count >= self.step()).then_some(Message::Decrement));
        column![
            semantic(text(self.count.to_string()))
                .role(role::Status)
                .name("Count"),
            semantic(button(text("Increment")).on_press(Message::Increment))
                .role(role::Button)
                .name("Increment"),
            semantic(decrement)
                .role(role::Button)
                .name("Decrement")
                .disabled(self.count < self.step()),
            semantic(checkbox(self.fast).label("Fast").on_toggle(Message::Fast))
                .role(role::CheckBox)
                .name("Fast")
                .checked(self.fast),
        ]
        .into()
    }
}

fn counter(
    broken_above: Option<u32>,
) -> icedwright::Result<Harness<impl TestProgram<State = Counter, Message = Message>>> {
    let boot = move || Counter {
        broken_above,
        ..Counter::default()
    };
    Harness::new(iced::application(boot, Counter::update, Counter::view).theme(Theme::Light))
}

/// What the counter should show.
#[derive(Debug, Clone, Default)]
struct CounterModel {
    count: u32,
    fast: bool,
}

#[derive(Debug, Clone, PartialEq)]
enum Action {
    Increment,
    Decrement,
    SetFast(bool),
}

impl CounterModel {
    fn step(&self) -> u32 {
        if self.fast { 2 } else { 1 }
    }
}

impl Model for CounterModel {
    type Action = Action;

    fn actions(&self) -> BoxedStrategy<Action> {
        prop_oneof![
            Just(Action::Increment),
            Just(Action::Decrement),
            any::<bool>().prop_map(Action::SetFast),
        ]
        .boxed()
    }

    fn precondition(&self, action: &Action) -> bool {
        match action {
            Action::Decrement => self.count >= self.step(),
            Action::Increment | Action::SetFast(_) => true,
        }
    }

    fn apply(&mut self, action: &Action) {
        match action {
            Action::Increment => self.count += self.step(),
            Action::Decrement => self.count -= self.step(),
            Action::SetFast(fast) => self.fast = *fast,
        }
    }
}

struct Driver;

impl<P: TestProgram> ModelDriver<CounterModel, P> for Driver {
    fn perform(&self, harness: &mut Harness<P>, action: &Action) -> icedwright::Result {
        match action {
            Action::Increment => harness
                .get_by_role(role::Button)
                .name("Increment")
                .click()?,
            Action::Decrement => harness
                .get_by_role(role::Button)
                .name("Decrement")
                .click()?,
            Action::SetFast(fast) => harness
                .get_by_role(role::CheckBox)
                .name("Fast")
                .set_checked(*fast)?,
        };
        Ok(())
    }

    fn agrees(&self, harness: &mut Harness<P>, model: &CounterModel) -> icedwright::Result {
        expect(harness.get_by_role(role::Status).name("Count"))
            .to_have_text(model.count.to_string())?;
        expect(harness.get_by_role(role::CheckBox).name("Fast"))
            .to_be_checked_with(Checked::from(model.fast))?;
        Ok(())
    }
}

#[test]
fn the_counter_agrees_with_its_model() {
    let report = Explore::new(|| counter(None))
        .cases(24)
        .steps(1..=12)
        .against(CounterModel::default(), Driver)
        .run()
        .unwrap();
    assert_eq!(report.cases, 24);
    assert!(report.steps > 0);
}

#[test]
fn a_counter_that_disagrees_is_shrunk_to_the_shortest_disagreement() {
    // Pinned, ignoring ICEDWRIGHT_SEED: the test needs the broken decrement to be found.
    let Err(ExploreError::Failed(failure)) = Explore::new(|| counter(Some(1)))
        .seed(Seed::for_test(
            "a_counter_that_disagrees_is_shrunk_to_the_shortest_disagreement",
        ))
        .cases(64)
        .steps(1..=12)
        .against(CounterModel::default(), Driver)
        .run()
    else {
        panic!("the broken decrement was not found");
    };
    assert_eq!(
        failure.invariant, "the app agrees with the model",
        "{failure}"
    );
    assert_eq!(
        failure.steps,
        ["Increment", "Increment", "Decrement"],
        "{failure}"
    );
}
