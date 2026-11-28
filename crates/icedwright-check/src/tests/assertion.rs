use std::borrow::Cow;

use icedwright_locator::{AnyRole, Locator, Scope, TextMatch, get_by_role, get_by_text, role};
use icedwright_protocol::RawValue;
use icedwright_semantics::SemanticTree;
use icedwright_types::{Checked, Ratio, Role, Size, StateName, StateValue, Vector};

use super::{annotated, annotated_with, rect, scrollable, state, text, tree};
use crate::assertion::{
    Assertion, Blocked, NodeMatcher, NodeView, Outcome, ValueMatch, evaluate_matcher,
};
use crate::error::CheckError;

fn button(name: &str) -> Locator<AnyRole> {
    get_by_role(role::Button).name(name).any_role()
}

fn eval(
    tree: &SemanticTree,
    assertion: Assertion,
    locator: &Locator<AnyRole>,
) -> crate::assertion::Evaluation {
    assertion.evaluate(tree, locator).unwrap()
}

fn passes(tree: &SemanticTree, assertion: Assertion, locator: &Locator<AnyRole>) -> bool {
    eval(tree, assertion, locator).wanted(false)
}

fn forms() -> SemanticTree {
    tree(vec![
        annotated(Role::Button, "Plain", rect(10.0, 10.0, 80.0, 30.0)),
        annotated_with(Role::Button, "Off", rect(10.0, 50.0, 80.0, 30.0), |a| {
            state(a, StateName::Disabled, true);
        }),
        annotated_with(Role::Button, "On", rect(10.0, 90.0, 80.0, 30.0), |a| {
            state(a, StateName::Disabled, false);
            state(a, StateName::Focused, true);
        }),
        annotated_with(Role::CheckBox, "Done", rect(10.0, 130.0, 80.0, 30.0), |a| {
            a.states.push((StateName::Checked, StateValue::Mixed));
        }),
        annotated_with(
            Role::ToggleButton,
            "Bold",
            rect(10.0, 170.0, 80.0, 30.0),
            |a| {
                state(a, StateName::Pressed, true);
            },
        ),
        annotated_with(
            Role::TreeItem,
            "Garden",
            rect(10.0, 210.0, 200.0, 30.0),
            |a| {
                state(a, StateName::Expanded, true);
                state(a, StateName::Selected, false);
                a.level = Some(2);
            },
        ),
        annotated_with(
            Role::Slider,
            "Volume",
            rect(10.0, 250.0, 200.0, 30.0),
            |a| {
                a.value = Some(RawValue::Number {
                    now: 42.0,
                    min: Some(0.0),
                    max: Some(100.0),
                    step: Some(1.0),
                });
            },
        ),
        annotated_with(
            Role::TextBox,
            "Title",
            rect(10.0, 290.0, 300.0, 30.0),
            |a| {
                a.value = Some(RawValue::Text("Vegetable plan".to_owned()));
                a.description = Some("The note's title".to_owned());
                state(a, StateName::Disabled, false);
                state(a, StateName::Readonly, false);
            },
        ),
        annotated_with(
            Role::TextBox,
            "Locked",
            rect(10.0, 330.0, 300.0, 30.0),
            |a| {
                state(a, StateName::Disabled, false);
                state(a, StateName::Readonly, true);
            },
        ),
        text("Dig the beds.", rect(10.0, 370.0, 300.0, 20.0)),
        annotated(Role::Button, "Zero", rect(10.0, 400.0, 0.0, 0.0)),
    ])
}

#[test]
fn attached_visible_and_hidden() {
    let t = forms();
    assert!(passes(&t, Assertion::Attached, &button("Plain")));
    assert!(passes(&t, Assertion::Visible, &button("Plain")));
    assert!(!passes(&t, Assertion::Hidden, &button("Plain")));
    assert!(!passes(&t, Assertion::Attached, &button("Missing")));
    assert!(passes(&t, Assertion::Hidden, &button("Missing")));
    // Absence is an answer under not(), so `not().to_be_visible()` passes on it.
    assert!(eval(&t, Assertion::Visible, &button("Missing")).wanted(true));
}

#[test]
fn zero_size_is_hidden() {
    let t = forms();
    let zero = get_by_role(role::Button)
        .name("Zero")
        .include_hidden(true)
        .any_role();
    assert!(!passes(&t, Assertion::Visible, &zero));
    assert!(passes(&t, Assertion::Hidden, &zero));
}

#[test]
fn hidden_through_clipping() {
    let t = tree(vec![scrollable(
        rect(0.0, 0.0, 400.0, 100.0),
        Size::new(400.0, 1000.0),
        Vector::ZERO,
        0,
        vec![annotated(
            Role::ListItem,
            "Far",
            rect(0.0, 800.0, 400.0, 40.0),
        )],
    )]);
    let far = get_by_role(role::ListItem)
        .name("Far")
        .include_hidden(true)
        .any_role();
    let evaluation = eval(&t, Assertion::Visible, &far);
    assert!(!evaluation.wanted(false));
    assert_eq!(evaluation.outcome.received, "no visible part");
    assert!(passes(&t, Assertion::Hidden, &far));
}

#[test]
fn hidden_never_fails_on_strictness() {
    let t = tree(vec![
        annotated(Role::Button, "Twin", rect(10.0, 10.0, 80.0, 30.0)),
        annotated(Role::Button, "Twin", rect(10.0, 50.0, 80.0, 30.0)),
    ]);
    let twins = button("Twin");
    let evaluation = eval(&t, Assertion::Hidden, &twins);
    assert_eq!(evaluation.outcome.received, "2 visible nodes");
    assert!(matches!(
        Assertion::Visible.evaluate(&t, &twins),
        Err(CheckError::Resolve(
            icedwright_locator::Error::Ambiguous { .. }
        ))
    ));
}

#[test]
fn enabled_and_disabled_need_a_known_state() {
    let t = forms();
    assert!(passes(&t, Assertion::Enabled, &button("On")));
    assert!(passes(&t, Assertion::Disabled, &button("Off")));
    assert!(!passes(&t, Assertion::Enabled, &button("Off")));
    let received = eval(&t, Assertion::Enabled, &button("Off"))
        .outcome
        .received;
    assert_eq!(received, "disabled (annotation from app)");
    // A plain button reports nothing, and unknown is not false, under not() too.
    let plain = eval(&t, Assertion::Enabled, &button("Plain"));
    assert!(matches!(
        plain.blocked,
        Some(Blocked::Unknown {
            state: StateName::Disabled,
            ..
        })
    ));
    assert!(!plain.wanted(false));
    assert!(!plain.wanted(true));
}

#[test]
fn state_matchers() {
    let t = forms();
    let checkbox = get_by_role(role::CheckBox).name("Done").any_role();
    assert!(passes(&t, Assertion::Checked(Checked::Mixed), &checkbox));
    assert!(!passes(&t, Assertion::Checked(Checked::True), &checkbox));
    assert!(passes(&t, Assertion::Focused, &button("On")));
    assert!(passes(
        &t,
        Assertion::Pressed,
        &get_by_role(role::ToggleButton).name("Bold").any_role()
    ));
    let garden = get_by_role(role::TreeItem).name("Garden").any_role();
    assert!(passes(&t, Assertion::Expanded, &garden));
    assert!(!passes(&t, Assertion::Selected, &garden));
    assert!(passes(&t, Assertion::Level(2), &garden));
    assert!(!passes(&t, Assertion::Level(1), &garden));
    // No source reports these on a plain button.
    for unknown in [
        Assertion::Focused,
        Assertion::Pressed,
        Assertion::Checked(Checked::True),
    ] {
        assert!(eval(&t, unknown, &button("Plain")).blocked.is_some());
    }
}

#[test]
fn editable_needs_both_states_known_and_false() {
    let t = forms();
    assert!(passes(
        &t,
        Assertion::Editable,
        &get_by_role(role::TextBox).name("Title").any_role()
    ));
    let locked = eval(
        &t,
        Assertion::Editable,
        &get_by_role(role::TextBox).name("Locked").any_role(),
    );
    assert_eq!(locked.outcome.received, "read-only");
    assert!(!locked.wanted(false));
    assert!(
        eval(&t, Assertion::Editable, &button("Plain"))
            .blocked
            .is_some()
    );
}

#[test]
fn three_text_readings_and_a_regex() {
    let t = forms();
    let paragraph = get_by_text(TextMatch::contains("beds")).any_role();
    assert!(passes(
        &t,
        Assertion::Text("Dig the beds.".into()),
        &paragraph
    ));
    assert!(!passes(&t, Assertion::Text("beds".into()), &paragraph));
    assert!(passes(
        &t,
        Assertion::ContainText("beds".into()),
        &paragraph
    ));
    assert!(passes(
        &t,
        Assertion::ContainText(TextMatch::exact("BEDS").ignore_case()),
        &paragraph
    ));
    assert!(passes(
        &t,
        Assertion::Text(TextMatch::contains("the")),
        &paragraph
    ));
    assert!(passes(
        &t,
        Assertion::Text(TextMatch::regex(r"^Dig \w+ beds\.$")),
        &paragraph
    ));
    assert!(!passes(
        &t,
        Assertion::Text(TextMatch::regex(r"^beds")),
        &paragraph
    ));
}

#[test]
fn an_invalid_regex_is_refused() {
    let t = forms();
    let bad = get_by_role(role::Button)
        .name(TextMatch::regex("("))
        .any_role();
    assert!(matches!(
        Assertion::Visible.evaluate(&t, &bad),
        Err(CheckError::Resolve(
            icedwright_locator::Error::BadPattern { .. }
        ))
    ));
    assert!(Assertion::Count(0).evaluate(&t, &bad).is_err());
}

#[test]
fn values_as_text_and_as_numbers() {
    let t = forms();
    let slider = get_by_role(role::Slider).name("Volume").any_role();
    let title = get_by_role(role::TextBox).name("Title").any_role();
    assert!(passes(&t, Assertion::Value(42.0.into()), &slider));
    assert!(passes(
        &t,
        Assertion::Value(ValueMatch::within(42.05, 0.1)),
        &slider
    ));
    assert!(!passes(
        &t,
        Assertion::Value(ValueMatch::within(42.5, 0.1)),
        &slider
    ));
    assert!(passes(&t, Assertion::Value("42".into()), &slider));
    assert!(passes(
        &t,
        Assertion::Value("Vegetable plan".into()),
        &title
    ));
    assert!(passes(
        &t,
        Assertion::Value(TextMatch::contains("plan").into()),
        &title
    ));
    let none = eval(&t, Assertion::Value("x".into()), &button("Plain"));
    assert_eq!(none.outcome.received, "no value");
}

#[test]
fn counts_texts_roles_names_and_descriptions() {
    let t = forms();
    let buttons = get_by_role(role::Button).any_role();
    assert!(passes(&t, Assertion::Count(3), &buttons));
    assert!(passes(&t, Assertion::Count(0), &button("Missing")));
    let evaluation = eval(&t, Assertion::Count(1), &button("Missing"));
    assert_eq!(evaluation.matches, 0);
    assert_eq!(evaluation.outcome.received, "0 matching nodes");
    let list = tree(vec![
        annotated(Role::ListItem, "", rect(0.0, 0.0, 400.0, 30.0))
            .with_children(vec![text("Beans", rect(5.0, 5.0, 100.0, 20.0))]),
        annotated(Role::ListItem, "", rect(0.0, 40.0, 400.0, 30.0))
            .with_children(vec![text("Peas", rect(5.0, 45.0, 100.0, 20.0))]),
    ]);
    let items = get_by_role(role::ListItem).any_role();
    assert!(passes(
        &list,
        Assertion::Texts(vec!["Beans".into(), "Peas".into()]),
        &items
    ));
    assert!(!passes(
        &list,
        Assertion::Texts(vec!["Peas".into(), "Beans".into()]),
        &items
    ));
    assert!(!passes(
        &list,
        Assertion::Texts(vec!["Beans".into()]),
        &items
    ));
    assert!(passes(&t, Assertion::Role(Role::Button), &button("Plain")));
    assert!(passes(
        &t,
        Assertion::AccessibleName("Plain".into()),
        &button("Plain")
    ));
    let title = get_by_role(role::TextBox).name("Title").any_role();
    assert!(passes(
        &t,
        Assertion::AccessibleDescription("The note's title".into()),
        &title
    ));
}

#[test]
fn viewport_ratio_at_its_boundaries() {
    let t = tree(vec![scrollable(
        rect(0.0, 0.0, 400.0, 100.0),
        Size::new(400.0, 1000.0),
        Vector::ZERO,
        0,
        vec![
            annotated(Role::ListItem, "Half", rect(0.0, 80.0, 400.0, 40.0)),
            annotated(Role::ListItem, "Whole", rect(0.0, 0.0, 400.0, 40.0)),
        ],
    )]);
    let half = get_by_role(role::ListItem).name("Half").any_role();
    let whole = get_by_role(role::ListItem).name("Whole").any_role();
    let ratio = |r: f32| Assertion::InViewport(Some(Ratio::new(r).unwrap()));
    assert!(passes(&t, Assertion::InViewport(None), &half));
    assert!(passes(&t, ratio(0.5), &half));
    assert!(!passes(&t, ratio(0.51), &half));
    assert!(passes(&t, ratio(1.0), &whole));
    assert!(passes(&t, ratio(0.0), &whole));
}

#[test]
fn a_missing_node_carries_its_diagnosis() {
    let t = forms();
    let evaluation = eval(&t, Assertion::Enabled, &button("Plan"));
    assert_eq!(evaluation.blocked, Some(Blocked::NotAttached));
    assert!(evaluation.diagnosis.is_some());
    assert_eq!(
        evaluation.nearest.as_deref(),
        Some("role=button[name=\"Plain\"]")
    );
    // Under not() a missing node is still not an answer for a state matcher.
    assert!(!evaluation.wanted(true));
}

struct RowCount(usize);

impl NodeMatcher for RowCount {
    fn name(&self) -> Cow<'static, str> {
        "to_have_rows".into()
    }

    fn check(&self, view: &NodeView<'_>) -> Outcome {
        let rows = view.descendants().filter(|n| n.role == Role::Row).count();
        Outcome::compare(self.0, rows)
    }
}

#[test]
fn a_custom_matcher_sees_the_resolved_node() {
    let t = tree(vec![
        annotated(Role::Table, "Plants", rect(0.0, 0.0, 400.0, 200.0)).with_children(vec![
            annotated(Role::Row, "Beans", rect(0.0, 0.0, 400.0, 30.0)),
            annotated(Role::Row, "Peas", rect(0.0, 30.0, 400.0, 30.0)),
        ]),
    ]);
    let table = get_by_role(role::Table).any_role();
    assert!(
        evaluate_matcher(&t, &table, &RowCount(2))
            .unwrap()
            .wanted(false)
    );
    let wrong = evaluate_matcher(&t, &table, &RowCount(3)).unwrap();
    assert_eq!(wrong.outcome.expected, "3");
    assert_eq!(wrong.outcome.received, "2");
}

#[test]
fn every_matcher_has_its_name() {
    assert_eq!(Assertion::Checked(Checked::True).name(), "to_be_checked");
    assert_eq!(
        Assertion::Checked(Checked::Mixed).name(),
        "to_be_checked_with"
    );
    assert_eq!(Assertion::InViewport(None).name(), "to_be_in_viewport");
    assert_eq!(Assertion::Value(1.0.into()).expected(), "value 1");
    assert_eq!(
        Assertion::Value(ValueMatch::within(1.0, 0.5)).expected(),
        "value 1 ± 0.5"
    );
}
