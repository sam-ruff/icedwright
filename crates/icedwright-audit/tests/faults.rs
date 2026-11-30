//! Audits run on the `faults` example through the harness: each planted fault is found with
//! the right rule, the same build without it is not, and the audit leaves focus and the
//! pointer where it found them.

use faults::{Faults, Message};
use icedwright::{Harness, TestProgram};
use icedwright_audit::{Audit, AuditError, AuditReport, Finding, Measurement, Rule, RuleRef};

fn harness(
    faults: Faults,
) -> icedwright::Result<Harness<impl TestProgram<State = faults::App, Message = Message>>> {
    Harness::new(faults::program(faults))
}

fn findings_of(report: &AuditReport, rule: Rule) -> Vec<&Finding> {
    report
        .findings
        .iter()
        .filter(|finding| finding.rule == RuleRef::Builtin(rule))
        .collect()
}

fn names(findings: &[&Finding]) -> Vec<String> {
    findings
        .iter()
        .map(|finding| finding.node.to_string())
        .collect()
}

#[test]
fn low_contrast_text_is_found_with_its_ratio() -> icedwright::Result {
    let audit = Audit::wcag22_aa().only(&[Rule::TextContrast]);
    let mut ui = harness(Faults::LOW_CONTRAST)?;
    let report = audit.run(&mut ui)?;
    let label = "window \"Faults\" / text \"Last saved a moment ago\"";
    let found: Vec<&Finding> = findings_of(&report, Rule::TextContrast)
        .into_iter()
        .filter(|finding| finding.node.to_string() == label)
        .collect();
    assert_eq!(found.len(), 1, "{report}");
    assert!(
        matches!(
            found[0].measured,
            Some(Measurement::Contrast { ratio, .. }) if (ratio - 4.48).abs() < 0.01
        ),
        "{:?}",
        found[0].measured
    );

    let mut fixed = harness(Faults::NONE)?;
    let report = audit.run(&mut fixed)?;
    assert!(
        !names(&findings_of(&report, Rule::TextContrast)).contains(&label.to_owned()),
        "{report}"
    );
    Ok(())
}

#[test]
fn an_unnamed_icon_button_is_unlabelled() -> icedwright::Result {
    let audit = Audit::wcag22_aa().only(&[Rule::UnlabelledControl]);
    let mut ui = harness(Faults::UNNAMED_ICON)?;
    let report = audit.run(&mut ui)?;
    assert_eq!(
        findings_of(&report, Rule::UnlabelledControl).len(),
        1,
        "{report}"
    );

    let mut fixed = harness(Faults::NONE)?;
    assert!(audit.run(&mut fixed)?.findings.is_empty());
    Ok(())
}

/// Two annotated buttons of `size` logical pixels, `gap` apart.
fn pair_of_buttons(
    size: f32,
    gap: f32,
) -> iced::Application<impl iced::Program<State = (f32, f32), Message = (), Theme = iced::Theme>> {
    fn update(_: &mut (f32, f32), _: ()) {}
    fn view(&(size, gap): &(f32, f32)) -> iced::Element<'_, ()> {
        let small = |name: &'static str| {
            icedwright_probe::semantic(
                iced::widget::button(iced::widget::space())
                    .padding(0)
                    .width(size)
                    .height(size)
                    .on_press(()),
            )
            .role(icedwright::role::Button)
            .name(name)
        };
        iced::widget::row![small("Bold"), small("Italic")]
            .spacing(gap)
            .padding(20)
            .into()
    }
    iced::application(move || (size, gap), update, view).title("Toolbar")
}

#[test]
fn small_targets_too_close_together_are_found_by_name() -> icedwright::Result {
    let audit = Audit::wcag22_aa().only(&[Rule::TargetSize]);
    let mut ui = Harness::new(pair_of_buttons(16.0, 2.0))?;
    let report = audit.run(&mut ui)?;
    let found = findings_of(&report, Rule::TargetSize);
    assert_eq!(
        names(&found),
        [
            "window \"Toolbar\" / button \"Bold\"",
            "window \"Toolbar\" / button \"Italic\""
        ],
        "{report}"
    );

    let mut spaced = Harness::new(pair_of_buttons(16.0, 24.0))?;
    assert!(
        audit.run(&mut spaced)?.findings.is_empty(),
        "the spacing exception"
    );
    let mut large = Harness::new(pair_of_buttons(24.0, 2.0))?;
    assert!(audit.run(&mut large)?.findings.is_empty());
    Ok(())
}

#[test]
fn tab_that_is_not_wired_is_found_by_pressing_it() -> icedwright::Result {
    let audit = Audit::wcag22_aa().only(&[Rule::TabMovesFocus]);
    let mut ui = harness(Faults::TAB_NOT_WIRED)?;
    let report = audit.run(&mut ui)?;
    assert_eq!(
        findings_of(&report, Rule::TabMovesFocus).len(),
        1,
        "{report}"
    );

    let mut wired = harness(Faults::NONE)?;
    let report = audit.run(&mut wired)?;
    assert!(report.findings.is_empty(), "{report}");
    assert!(
        wired
            .messages()
            .iter()
            .any(|record| matches!(record.message, Message::FocusNext)),
        "the Tab press is real input the app sees"
    );
    Ok(())
}

#[test]
fn every_planted_fault_fails_the_full_audit() -> icedwright::Result {
    let mut ui = harness(Faults::LOW_CONTRAST | Faults::UNNAMED_ICON | Faults::TAB_NOT_WIRED)?;
    let audit = Audit::wcag22_aa().allow(
        Rule::KeyboardReachable,
        "plain iced 0.14 buttons cannot take focus; upstream change button-focus",
    );
    let Err(AuditError::Failed(report)) = audit.assert(&mut ui) else {
        return Err(icedwright::Error::other(std::io::Error::other(
            "the audit passed an app with planted faults",
        )));
    };
    for rule in [
        Rule::TextContrast,
        Rule::UnlabelledControl,
        Rule::TabMovesFocus,
    ] {
        assert!(
            !findings_of(&report, rule).is_empty(),
            "{rule} missing from\n{report}"
        );
    }
    let Err(error) = audit.assert(&mut ui) else {
        return Err(icedwright::Error::other(std::io::Error::other(
            "a second audit of the same app passed",
        )));
    };
    let failed = icedwright::Error::from(error);
    assert!(failed.to_string().contains("text-contrast"), "{failed}");
    Ok(())
}

#[test]
fn the_audit_leaves_focus_and_the_pointer_where_they_were() -> icedwright::Result {
    let mut ui = harness(Faults::NONE)?;
    let window = ui.focused().ok_or(icedwright::HarnessError::NoWindow)?;
    let before = ui.cursor(window)?;
    let report = Audit::wcag22_aa().probe_pointer(true).run(&mut ui)?;
    assert!(
        report.skipped.is_empty(),
        "every rule had its input: {report}"
    );
    assert_eq!(ui.cursor(window)?, before);
    let focused_text_boxes = ui
        .tree()?
        .iter()
        .filter(|node| node.states.focused == Some(true))
        .count();
    assert_eq!(
        focused_text_boxes, 0,
        "nothing was focused before the audit"
    );
    Ok(())
}

#[test]
fn the_same_app_audits_the_same_twice() -> icedwright::Result {
    let audit = Audit::wcag22_aa().probe_pointer(true);
    let mut first = harness(Faults::ALL.without(Faults::UNDO_PANIC))?;
    let mut second = harness(Faults::ALL.without(Faults::UNDO_PANIC))?;
    let one = audit.run(&mut first)?.to_string();
    let two = audit.run(&mut second)?.to_string();
    assert_eq!(one, two);
    Ok(())
}

/// A pick list above a text box, so its open menu covers the box.
fn menu_over_field() -> iced::Application<
    impl iced::Program<State = Option<&'static str>, Message = Picked, Theme = iced::Theme>,
> {
    fn update(picked: &mut Option<&'static str>, message: Picked) {
        if let Picked::Option(option) = message {
            *picked = Some(option);
        }
    }
    fn view<'a>(picked: &'a Option<&'static str>) -> iced::Element<'a, Picked> {
        let options = ["One", "Two", "Three", "Four", "Five"];
        iced::widget::column![
            iced::widget::pick_list(options, *picked, Picked::Option)
                .placeholder("Pick")
                .width(iced::Fill),
            iced::widget::text_input("Name", "")
                .id(NAME)
                .on_input(|_| Picked::Typed)
                .width(iced::Fill),
        ]
        .padding(20)
        .into()
    }
    iced::application(|| None, update, view).title("Menu")
}

const NAME: &str = "name";

#[derive(Debug, Clone)]
enum Picked {
    Option(&'static str),
    Typed,
}

fn obscured_focus(open_menu: bool) -> icedwright::Result<AuditReport> {
    let mut ui = Harness::new(menu_over_field())?;
    let window = ui.focused().ok_or(icedwright::HarnessError::NoWindow)?;
    if open_menu {
        ui.mouse().click(
            icedwright::units::Logical(icedwright::units::Point::new(100.0, 30.0)),
            icedwright::MouseClick::new(),
        )?;
    }
    let _ = ui.operate(
        window,
        iced_core::widget::operation::focusable::focus::<()>(iced::widget::Id::new(NAME)),
    )?;
    ui.settle()?;
    Ok(Audit::wcag22_aa()
        .only(&[Rule::FocusNotObscured])
        .run(&mut ui)?)
}

#[test]
fn a_focused_field_under_an_open_menu_is_obscured() -> icedwright::Result {
    let report = obscured_focus(true)?;
    let found = findings_of(&report, Rule::FocusNotObscured);
    assert_eq!(found.len(), 1, "{report}");
    assert!(
        found[0]
            .message
            .starts_with("textbox has focus but is entirely covered"),
        "{report}"
    );
    let closed = obscured_focus(false)?;
    assert!(closed.findings.is_empty(), "{closed}");
    assert!(closed.skipped.is_empty(), "{closed}");
    Ok(())
}

#[derive(Debug, Clone, PartialEq)]
enum Hovered {
    Entered,
    Left,
}

/// A bare container that tells the app when the pointer enters and leaves it.
fn hover_card() -> iced::Application<
    impl iced::Program<State = Vec<Hovered>, Message = Hovered, Theme = iced::Theme>,
> {
    fn update(seen: &mut Vec<Hovered>, message: Hovered) {
        seen.push(message);
    }
    fn view(_: &Vec<Hovered>) -> iced::Element<'_, Hovered> {
        let card = iced::widget::container(iced::widget::text("Card")).padding(10);
        iced::widget::column![
            iced::widget::mouse_area(card)
                .on_enter(Hovered::Entered)
                .on_exit(Hovered::Left)
        ]
        .padding(20)
        .into()
    }
    iced::application(Vec::new, update, view).title("Card")
}

#[test]
fn the_report_lists_the_messages_the_pointer_probe_caused() -> icedwright::Result {
    let mut ui = Harness::new(hover_card())?;
    let report = Audit::wcag22_aa()
        .probe_pointer(true)
        .only(&[Rule::UnannotatedControl])
        .run(&mut ui)?;
    let texts: Vec<&str> = report
        .hover_messages
        .iter()
        .map(|hover| hover.message.as_str())
        .collect();
    assert_eq!(texts, ["Entered", "Left"], "{report}");
    assert!(report.hover_messages[0].hovered.is_some(), "{report}");
    assert_eq!(report.hover_messages[1].hovered, None, "{report}");
    assert_eq!(ui.state(), &[Hovered::Entered, Hovered::Left]);
    let text = report.to_string();
    assert!(
        text.contains("the pointer probe caused 2 messages, which the app received:"),
        "{text}"
    );
    assert!(
        text.contains(": Entered\n  putting the pointer back: Left"),
        "{text}"
    );
    Ok(())
}
