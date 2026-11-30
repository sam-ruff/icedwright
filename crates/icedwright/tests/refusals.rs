//! What icedwright refuses because iced would time it with the real clock, and what it does
//! instead: separate presses, multi-clicks on widgets that count with the app's clock, and
//! the delayed-tooltip rule.

mod zoo;

use icedwright::actions::ClickRefused;
use icedwright::prelude::*;
use icedwright::{ActionError, ActionFailure, Error};
use icedwright_check::clicks::{MergeReason, RealCounter};
use zoo::Page;

#[cfg(test)]
fn action_error(result: icedwright::Result<icedwright::Done>) -> ActionError {
    match result {
        Err(Error::Action(error)) => error,
        other => panic!("expected an action error, got {other:?}"),
    }
}

#[test]
fn five_clicks_on_one_button_are_five_single_clicks() -> icedwright::Result {
    let mut ui = zoo::harness(Page::Clicks)?;
    let mut points = Vec::new();
    for _ in 0..5 {
        let done = ui.get_by_role(role::Button).name("Count").click()?;
        points.push(done.report.point);
    }
    assert_eq!(ui.state().presses, vec!["count"; 5]);
    for (i, a) in points.iter().enumerate() {
        for b in points.iter().skip(i + 1) {
            let (Some(Logical(a)), Some(Logical(b))) = (a, b) else {
                panic!("every click reports its point");
            };
            assert!(a.distance(*b) >= 6.0, "{a:?} and {b:?} are too close");
        }
    }
    Ok(())
}

#[test]
fn a_raised_max_widget_scale_keeps_presses_further_apart() -> icedwright::Result {
    let mut ui = Harness::builder(zoo::program(Page::Clicks, None))
        .max_widget_scale(ScaleFactor::TWO)
        .build()?;
    let mut count = ui.get_by_role(role::Button).name("Count");
    let first = count.click()?.report;
    let second = count.click()?.report;
    let (Some(Logical(a)), Some(Logical(b))) = (first.point, second.point) else {
        panic!("every click reports its point");
    };
    assert!(second.nudged_from.is_some());
    assert!(
        a.distance(b) >= 12.0,
        "{a:?} and {b:?} are under 12 px apart"
    );
    assert_eq!(ui.state().presses, vec!["count"; 2]);
    Ok(())
}

/// Every press of a test still counts, so a 24 px icon button takes a fixed number of
/// clicks, the same on every run, and the next is refused with the budget and a way on.
#[test]
fn a_24_px_button_takes_a_fixed_number_of_clicks_then_names_its_budget() -> icedwright::Result {
    let run = || -> icedwright::Result<(usize, ActionError)> {
        let mut ui = zoo::harness(Page::Clicks)?;
        let mut sent = 0;
        loop {
            match ui.get_by_role(role::Button).name("Add").click() {
                Ok(_) => sent += 1,
                Err(Error::Action(error)) => {
                    assert_eq!(ui.state().presses, vec!["add"; sent]);
                    return Ok((sent, error));
                }
                Err(other) => return Err(other),
            }
        }
    };
    let (sent, error) = run()?;
    assert_eq!(run()?.0, sent);
    assert_eq!(sent, 12, "clicks that fitted");
    let ActionFailure::Refused(ClickRefused::WouldMerge { reason, .. }) = &error.reason else {
        panic!("{error}");
    };
    assert_eq!(
        *reason,
        MergeReason::NoFreePoint {
            presses: sent,
            width: 24,
            height: 24,
        }
    );
    let message = error.to_string();
    assert!(message.contains("24x24 px"), "{message}");
    assert!(
        message.contains("split these clicks across tests"),
        "{message}"
    );
    Ok(())
}

#[test]
fn a_second_press_at_the_same_point_in_a_text_box_is_refused() -> icedwright::Result {
    let mut ui = zoo::harness(Page::Clicks)?;
    ui.get_by_role(role::TextBox).click()?;
    let before = ui.now();
    let error = action_error(ui.get_by_role(role::TextBox).click());
    let ActionFailure::Refused(ClickRefused::WouldMerge { reason, .. }) = &error.reason else {
        panic!("{error}");
    };
    assert_eq!(*reason, MergeReason::PositionMatters);
    assert!(error.to_string().contains("use focus()"), "{error}");
    assert_eq!(ui.now(), before, "a refusal is returned at once");
    Ok(())
}

#[test]
fn a_press_at_a_fixed_position_is_never_moved() -> icedwright::Result {
    let mut ui = zoo::harness(Page::Clicks)?;
    let at = Click::new().position(Logical(icedwright::units::Point::new(10.0, 10.0)));
    ui.get_by_role(role::Button)
        .name("Count")
        .click_with(at.clone())?;
    let error = action_error(ui.get_by_role(role::Button).name("Count").click_with(at));
    assert!(
        matches!(
            error.reason,
            ActionFailure::Refused(ClickRefused::WouldMerge {
                reason: MergeReason::FixedPosition,
                ..
            })
        ),
        "{error}"
    );
    Ok(())
}

#[test]
fn a_double_click_on_an_iced_text_input_is_refused_at_once() -> icedwright::Result {
    let mut ui = zoo::harness(Page::Clicks)?;
    let before = ui.now();
    let error = action_error(ui.get_by_role(role::TextBox).dblclick());
    assert!(
        matches!(
            &error.reason,
            ActionFailure::Refused(ClickRefused::RealClockClickCount {
                counter: RealCounter::TextInput,
                ..
            })
        ),
        "{error}"
    );
    let message = error.to_string();
    assert!(
        message.starts_with("dblclick on get_by_role(role::TextBox) is not supported yet"),
        "{message}"
    );
    assert!(message.contains("select_text_range"), "{message}");
    assert_eq!(ui.now(), before);
    assert!(ui.state().name.is_empty());
    Ok(())
}

#[test]
fn a_triple_click_on_an_undeclared_button_is_refused() -> icedwright::Result {
    let mut ui = zoo::harness(Page::Clicks)?;
    let error = action_error(
        ui.get_by_role(role::Button)
            .name("Plain double")
            .triple_click(),
    );
    assert!(
        matches!(
            &error.reason,
            ActionFailure::Refused(ClickRefused::RealClockClickCount {
                counter: RealCounter::Undeclared(_),
                ..
            })
        ),
        "{error}"
    );
    assert!(ui.state().presses.is_empty());
    Ok(())
}

#[test]
fn a_double_click_on_a_probe_clock_widget_is_sent_fifty_ms_apart() -> icedwright::Result {
    let mut ui = zoo::harness(Page::Clicks)?;
    let before = ui.now();
    ui.get_by_role(role::Button)
        .name("Probe double")
        .dblclick()?;
    assert_eq!(ui.state().presses, vec!["probe double"; 2]);
    let presses: Vec<_> = ui.messages().iter().map(|record| record.at).collect();
    assert_eq!(presses.len(), 2);
    assert_eq!(presses[1] - presses[0], VirtualDuration::from_millis(50));
    assert!(ui.now() - before >= VirtualDuration::from_millis(50));
    Ok(())
}

#[test]
fn a_hover_over_a_delayed_tooltip_is_refused() -> icedwright::Result {
    let mut ui = zoo::harness(Page::Tooltips)?;
    let error = action_error(ui.get_by_role(role::Button).name("Delayed").hover());
    assert!(
        matches!(error.reason, ActionFailure::RealClockTooltip { .. }),
        "{error}"
    );
    assert!(error.to_string().contains("upstream.md"), "{error}");
    assert_eq!(
        ui.mouse().position(),
        None,
        "the pointer was moved off the trigger"
    );
    Ok(())
}

#[test]
fn a_click_on_a_delayed_tooltip_trigger_lands_and_then_leaves() -> icedwright::Result {
    let mut ui = zoo::harness(Page::Tooltips)?;
    let done = ui.get_by_role(role::Button).name("Delayed").click()?;
    assert_eq!(ui.state().presses, vec!["delayed"]);
    assert!(done.report.cursor_left, "{:?}", done.report);
    assert_eq!(ui.mouse().position(), None);
    Ok(())
}

/// iced's own tooltip overlay reports nothing through `operate`, so even with a zero delay
/// its open overlay cannot be seen, and an annotated trigger counts as delayed.
#[test]
fn an_iced_tooltip_trigger_counts_as_delayed_since_its_overlay_reports_nothing()
-> icedwright::Result {
    let mut ui = zoo::harness(Page::Tooltips)?;
    let error = action_error(ui.get_by_role(role::Button).name("Quick").hover());
    assert!(
        matches!(error.reason, ActionFailure::RealClockTooltip { .. }),
        "{error}"
    );
    let done = ui.get_by_role(role::Button).name("Quick").click()?;
    assert_eq!(ui.state().presses, vec!["quick"]);
    assert!(done.report.cursor_left);
    Ok(())
}
