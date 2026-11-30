//! Exploration over a small app with a planted panic after A, then B, then C, and over one
//! with no fault and a user invariant.

use iced::widget::{button, checkbox, column, slider, text, text_input};
use iced::{Element, Theme};
use icedwright::prelude::*;
use icedwright_explore::{ActionKind, Explore, ExploreError, RegressionFile};
use icedwright_probe::semantic;

#[derive(Debug, Clone, PartialEq)]
enum Message {
    Pressed(&'static str),
    Loud(bool),
}

/// How far through A, B, C the presses have got. Other presses in between do not reset it.
#[derive(Debug, Default)]
struct Planted {
    stage: u8,
    loud: bool,
    undo: Vec<u8>,
}

impl Planted {
    fn update(&mut self, message: Message) {
        match message {
            Message::Pressed("A") if self.stage == 0 => self.stage = 1,
            Message::Pressed("B") if self.stage == 1 => self.stage = 2,
            // The planted fault: C after A and B removes from an undo list that is empty.
            Message::Pressed("C") if self.stage == 2 => self.stage = self.undo.remove(0),
            Message::Pressed(_) => {}
            Message::Loud(loud) => self.loud = loud,
        }
    }

    fn view(&self) -> Element<'_, Message> {
        let press = |name: &'static str| {
            semantic(button(text(name)).on_press(Message::Pressed(name)))
                .role(role::Button)
                .name(name)
        };
        column![
            press("A"),
            press("B"),
            press("C"),
            semantic(checkbox(self.loud).label("Loud").on_toggle(Message::Loud))
                .role(role::CheckBox)
                .name("Loud")
                .checked(self.loud),
        ]
        .into()
    }
}

/// The seed hashed from `name`, which `Explore::seed` uses whatever `ICEDWRIGHT_SEED` says,
/// for tests whose point is that exploration finds a known fault.
fn pinned(name: &str) -> Seed {
    Seed::for_test(name)
}

fn planted() -> icedwright::Result<Harness<impl TestProgram<State = Planted, Message = Message>>> {
    Harness::new(
        iced::application(Planted::default, Planted::update, Planted::view).theme(Theme::Light),
    )
}

#[test]
fn exploration_finds_the_planted_panic_and_shrinks_it_to_three_steps() {
    let Err(ExploreError::Failed(failure)) = Explore::new(planted)
        .seed(pinned(
            "exploration_finds_the_planted_panic_and_shrinks_it_to_three_steps",
        ))
        .run()
    else {
        panic!("the planted panic was not found");
    };
    assert_eq!(failure.invariant, "the program does not panic");
    assert!(
        failure
            .message
            .contains("removal index (is 0) should be < len (is 0)"),
        "{failure}"
    );
    assert_eq!(
        failure.steps,
        [
            "click role=button[name=\"A\"]",
            "click role=button[name=\"B\"]",
            "click role=button[name=\"C\"]",
        ],
        "{failure}"
    );
    assert_eq!(failure.step, 3);
    let report = failure.to_string();
    assert!(
        report.starts_with("exploration broke \"the program does not panic\" at step 3 of 3"),
        "{report}"
    );
    let replay = format!("replay with ICEDWRIGHT_SEED={}", failure.seed);
    assert!(report.contains(&replay), "{report}");
    let Some(case) = &failure.saved_case else {
        panic!("no saved case");
    };
    assert!(
        case.choices.iter().all(|c| c.kind == ActionKind::Click),
        "{case:?}"
    );
    let Some(Ok(path)) = &failure.saved else {
        panic!("the case was not saved: {:?}", failure.saved);
    };
    let saved = RegressionFile::read(path).unwrap();
    assert_eq!(saved.cases, std::slice::from_ref(case));
}

#[test]
fn a_saved_failure_replays_from_a_regressions_file_before_any_new_case() {
    let Err(ExploreError::Failed(found)) = Explore::new(planted)
        .name("planted::replayed")
        .seed(pinned("planted::replayed"))
        .run()
    else {
        panic!("the planted panic was not found");
    };
    let Some(Ok(path)) = &found.saved else {
        panic!("the case was not saved");
    };
    let Err(ExploreError::Failed(replayed)) = Explore::new(planted)
        .name("planted::replayed")
        .cases(0)
        .regressions(path)
        .run()
    else {
        panic!("the regression did not fail again");
    };
    assert_eq!(replayed.regression.as_deref(), Some(path.as_path()));
    assert_eq!(replayed.steps, found.steps);
    assert_eq!(replayed.invariant, found.invariant);
}

#[test]
fn avoiding_the_last_button_keeps_the_fault_out_of_reach() {
    let report = Explore::new(planted)
        .cases(16)
        .avoid(&sel!("role=button[name=\"C\"]"))
        .run()
        .unwrap();
    assert_eq!(report.cases, 16);
    assert_eq!(report.ended_early, 0);
}

#[derive(Debug, Clone, PartialEq)]
enum FormMessage {
    Title(String),
    Done(bool),
    Volume(f64),
}

#[derive(Debug, Default)]
struct Form {
    title: String,
    done: bool,
    volume: f64,
    changes: u32,
}

impl Form {
    fn update(&mut self, message: FormMessage) {
        self.changes += 1;
        match message {
            FormMessage::Title(title) => self.title = title,
            FormMessage::Done(done) => self.done = done,
            FormMessage::Volume(volume) => self.volume = volume,
        }
    }

    fn view(&self) -> Element<'_, FormMessage> {
        column![
            semantic(text_input("Title", &self.title).on_input(FormMessage::Title))
                .role(role::TextBox)
                .name("Title")
                .value(self.title.as_str()),
            semantic(
                checkbox(self.done)
                    .label("Done")
                    .on_toggle(FormMessage::Done)
            )
            .role(role::CheckBox)
            .name("Done")
            .checked(self.done),
            semantic(slider(0.0..=10.0, self.volume, FormMessage::Volume).step(1.0))
                .role(role::Slider)
                .name("Volume")
                .range(self.volume, 0.0..=10.0),
        ]
        .into()
    }
}

fn form() -> icedwright::Result<Harness<impl TestProgram<State = Form, Message = FormMessage>>> {
    Harness::new(iced::application(Form::default, Form::update, Form::view).theme(Theme::Light))
}

#[test]
fn a_form_without_faults_keeps_its_invariants() {
    let report = Explore::new(form)
        .cases(12)
        .steps(1..=8)
        .invariant("the volume stays in range", |state, _| {
            match (0.0..=10.0).contains(&state.volume) {
                true => Ok(()),
                false => Err(format!("volume {}", state.volume)),
            }
        })
        .invariant(
            "the tree shows the checkbox as the state says",
            |state, tree| {
                let checked = tree
                    .iter()
                    .find(|node| node.name.as_deref() == Some("Done"))
                    .and_then(|node| node.states.checked);
                match checked == Some(Checked::from(state.done)) {
                    true => Ok(()),
                    false => Err(format!("tree says {checked:?}, state says {}", state.done)),
                }
            },
        )
        .run()
        .unwrap();
    assert_eq!(report.cases, 12);
    assert!(report.steps > 0);
    // The only skips are presses the harness refuses to put too near an earlier one.
    assert!(report.skipped < report.steps, "{report}");
    assert!(
        report
            .skips
            .iter()
            .all(|skip| skip.contains("less than 6 px away")),
        "{:#?}",
        report.skips
    );
}

#[test]
fn a_panicking_invariant_is_reported_as_that_invariant() {
    let Err(ExploreError::Failed(failure)) = Explore::new(form)
        .seed(pinned(
            "a_panicking_invariant_is_reported_as_that_invariant",
        ))
        .cases(4)
        .steps(1..=3)
        .invariant("nothing ever changes", |state, _| {
            assert_eq!(state.changes, 0, "a change was made");
            Ok(())
        })
        .run()
    else {
        panic!("the invariant held");
    };
    assert_eq!(failure.invariant, "nothing ever changes");
    assert!(failure.message.contains("a change was made"), "{failure}");
    assert_eq!(failure.steps.len(), 1, "{failure}");
}
