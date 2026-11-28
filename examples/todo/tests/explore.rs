//! Model-based exploration of the annotated build: a list of titles with their done states and
//! a filter, against which the app is checked after every step.

mod common;

use icedwright::prelude::*;
use icedwright_explore::{Explore, Model, ModelDriver};
use proptest::prelude::*;
use todo::{Annotations, Filter, Ids};

/// Titles the model adds, each at most once, so a title names one row.
const TITLES: [&str; 4] = [
    "Buy milk",
    "Water the beans",
    "Sow the leeks",
    "Mend the fence",
];

#[derive(Debug, Clone, Default)]
struct TodoModel {
    items: Vec<(&'static str, bool)>,
    filter: TodoFilter,
}

/// The app's filter, kept apart so the model owns its own copy of what each one admits.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
enum TodoFilter {
    #[default]
    All,
    Active,
    Completed,
}

impl TodoFilter {
    fn admits(self, done: bool) -> bool {
        match self {
            TodoFilter::All => true,
            TodoFilter::Active => !done,
            TodoFilter::Completed => done,
        }
    }

    fn app(self) -> Filter {
        match self {
            TodoFilter::All => Filter::All,
            TodoFilter::Active => Filter::Active,
            TodoFilter::Completed => Filter::Completed,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Action {
    Add(&'static str),
    Toggle(&'static str),
    Delete(&'static str),
    Filter(TodoFilter),
}

impl TodoModel {
    fn shown(&self, title: &str) -> bool {
        self.items
            .iter()
            .any(|(t, done)| *t == title && self.filter.admits(*done))
    }
}

impl Model for TodoModel {
    type Action = Action;

    fn actions(&self) -> BoxedStrategy<Action> {
        let filter = prop_oneof![
            Just(TodoFilter::All),
            Just(TodoFilter::Active),
            Just(TodoFilter::Completed),
        ]
        .prop_map(Action::Filter);
        let add = proptest::sample::select(TITLES.to_vec()).prop_map(Action::Add);
        if self.items.is_empty() {
            return prop_oneof![add, filter].boxed();
        }
        let titles: Vec<&'static str> = self.items.iter().map(|(title, _)| *title).collect();
        prop_oneof![
            add,
            proptest::sample::select(titles.clone()).prop_map(Action::Toggle),
            proptest::sample::select(titles).prop_map(Action::Delete),
            filter,
        ]
        .boxed()
    }

    fn precondition(&self, action: &Action) -> bool {
        match action {
            Action::Add(title) => self.items.iter().all(|(t, _)| t != title),
            Action::Toggle(title) | Action::Delete(title) => self.shown(title),
            Action::Filter(_) => true,
        }
    }

    fn apply(&mut self, action: &Action) {
        match action {
            Action::Add(title) => self.items.push((title, false)),
            Action::Toggle(title) => self
                .items
                .iter_mut()
                .filter(|(t, _)| t == title)
                .for_each(|(_, done)| *done = !*done),
            Action::Delete(title) => self.items.retain(|(t, _)| t != title),
            Action::Filter(filter) => self.filter = *filter,
        }
    }
}

fn row(title: &str) -> Locator<role::ListItem> {
    get_by_test_id(Ids::TodoList)
        .get_by_role(role::ListItem)
        .name(title)
}

struct Driver;

impl<P: TestProgram> ModelDriver<TodoModel, P> for Driver {
    fn perform(&self, h: &mut Harness<P>, action: &Action) -> icedwright::Result {
        match action {
            Action::Add(title) => {
                h.get_by_test_id(Ids::NewItem)
                    .into_role::<role::TextBox>()
                    .fill(title)?;
                h.get_by_test_id(Ids::Add).click()?;
            }
            Action::Toggle(title) => {
                h.locate(row(title).get_by_role(role::CheckBox)).click()?;
            }
            Action::Delete(title) => {
                h.locate(row(title).get_by_role(role::Button).name("Delete"))
                    .click()?;
                h.get_by_role(role::Dialog)
                    .get_by_role(role::Button)
                    .name("Delete")
                    .click()?;
            }
            Action::Filter(filter) => {
                h.get_by_role(role::ToggleButton)
                    .name(filter.app().label())
                    .click()?;
            }
        }
        Ok(())
    }

    fn agrees(&self, h: &mut Harness<P>, model: &TodoModel) -> icedwright::Result {
        let shown: Vec<_> = model
            .items
            .iter()
            .filter(|(_, done)| model.filter.admits(*done))
            .collect();
        expect(h.locate(get_by_test_id(Ids::TodoList).get_by_role(role::ListItem)))
            .to_have_count(shown.len())?;
        for (title, done) in &model.items {
            match model.filter.admits(*done) {
                true => expect(h.locate(row(title).get_by_role(role::CheckBox)))
                    .to_be_checked_with(Checked::from(*done))?,
                false => expect(h.locate(row(title))).to_have_count(0)?,
            }
        }
        expect(
            h.get_by_role(role::ToggleButton)
                .name(model.filter.app().label()),
        )
        .to_be_pressed()?;
        Ok(())
    }
}

// milestone: Audits and exploration
#[test]
fn the_annotated_list_agrees_with_its_model_for_64_cases() {
    let report = Explore::new(|| common::harness(Annotations::On))
        .cases(64)
        .steps(1..=8)
        .against(TodoModel::default(), Driver)
        .run();
    let report = match report {
        Ok(report) => report,
        Err(error) => panic!("{error}"),
    };
    assert_eq!(report.cases, 64);
    assert!(report.steps >= 64, "{report}");
}
