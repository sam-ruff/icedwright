//! Every matcher, `not`, `during`, timeouts, soft and custom matchers, the failure report,
//! and the expectations about messages, tasks, the clipboard, windows and state.

mod zoo;

use std::borrow::Cow;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use iced::widget::{button, checkbox, column, scrollable, slider, text, text_input, toggler};
use iced::{Element, Length, Subscription, Task, window};
use icedwright::prelude::*;
use icedwright::units::Ratio;
use icedwright::{Error, ExpectError, RealClock};
use icedwright_probe::semantic;

task_name! {
    pub SaveNote: u32;
}

#[derive(Debug, Clone, PartialEq)]
enum Message {
    Draft(String),
    Add,
    Save,
    Saved(u32),
    Copy,
    HideToast,
    Done(bool),
    Power(bool),
    More,
    Volume(f64),
    OpenPreferences,
    Opened(window::Id),
}

#[derive(Debug, Default)]
struct Notes {
    draft: String,
    items: Vec<String>,
    saving: bool,
    saved: Option<u32>,
    toast: bool,
    done: bool,
    power: bool,
    more: bool,
    volume: f64,
    preferences: Option<window::Id>,
}

impl Notes {
    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Draft(draft) => self.draft = draft,
            Message::Add => self.items.push(std::mem::take(&mut self.draft)),
            Message::Save => {
                self.saving = true;
                return Task::perform(SaveNote::task(async { 7 }), Message::Saved);
            }
            Message::Saved(id) => {
                self.saving = false;
                self.saved = Some(id);
                self.toast = true;
            }
            Message::Copy => return iced::clipboard::write(self.items.join(", ")),
            Message::HideToast => self.toast = false,
            Message::Done(done) => self.done = done,
            Message::Power(on) => self.power = on,
            Message::More => self.more = !self.more,
            Message::Volume(volume) => self.volume = volume,
            Message::OpenPreferences => {
                let (id, open) = window::open(window::Settings::default());
                self.preferences = Some(id);
                return open.map(Message::Opened);
            }
            Message::Opened(_) => {}
        }
        Task::none()
    }

    fn status(&self) -> &'static str {
        match (self.saving, self.saved) {
            (true, _) => "Saving",
            (false, Some(_)) => "Saved",
            (false, None) => "Draft",
        }
    }

    fn title(&self, id: window::Id) -> String {
        if Some(id) == self.preferences {
            return "Preferences".to_owned();
        }
        "Notes".to_owned()
    }

    fn view(&self, id: window::Id) -> Element<'_, Message> {
        if Some(id) == self.preferences {
            return text("Preferences").into();
        }
        let items = column(self.items.iter().map(|item| {
            semantic(text(item.as_str()))
                .role(role::ListItem)
                .name(item.as_str())
                .into()
        }));
        let far = scrollable(column![
            iced::widget::Space::new().height(400),
            semantic(text("Far away"))
                .role(role::Paragraph)
                .name("Far away"),
        ])
        .height(100);
        let mut page = column![
            semantic(text("Notes"))
                .role(role::Heading)
                .name("Notes")
                .level(2),
            semantic(
                text_input("New item", &self.draft)
                    .on_input(Message::Draft)
                    .on_submit(Message::Add)
            )
            .role(role::TextBox)
            .name("New item")
            .value(self.draft.as_str())
            .disabled(false)
            .readonly(false),
            semantic(items).role(role::List).name("Items"),
            semantic(button(text("Save")).on_press(Message::Save))
                .role(role::Button)
                .name("Save")
                .disabled(false),
            semantic(button(text("Copy")).on_press(Message::Copy))
                .role(role::Button)
                .name("Copy")
                .description("Copies every item"),
            semantic(button(text("Archive")))
                .role(role::Button)
                .name("Archive")
                .disabled(true),
            semantic(button(text("Plain")))
                .role(role::Button)
                .name("Plain"),
            semantic(checkbox(self.done).label("Done").on_toggle(Message::Done))
                .role(role::CheckBox)
                .name("Done")
                .checked(self.done),
            semantic(toggler(self.power).on_toggle(Message::Power))
                .role(role::ToggleButton)
                .name("Power")
                .pressed(self.power),
            semantic(button(text("More")).on_press(Message::More))
                .role(role::Button)
                .name("More")
                .expanded(self.more),
            semantic(text("Pinned"))
                .role(role::ListOption)
                .name("Pinned")
                .selected(true),
            semantic(slider(0.0..=100.0, self.volume, Message::Volume))
                .role(role::Slider)
                .name("Volume")
                .range(self.volume, 0.0..=100.0),
            semantic(text(self.status())).role(role::Status),
            semantic(button(text("Preferences")).on_press(Message::OpenPreferences))
                .role(role::Button)
                .name("Preferences"),
            far,
        ]
        .spacing(2)
        .width(Length::Fill);
        if self.toast {
            page = page.push(text("Toast shown"));
        }
        page.into()
    }

    fn subscription(&self) -> Subscription<Message> {
        if !self.toast {
            return Subscription::none();
        }
        iced::time::every(Duration::from_secs(3)).map(|_| Message::HideToast)
    }
}

fn program() -> impl TestProgram<State = Notes, Message = Message> {
    iced::application(Notes::default, Notes::update, Notes::view_main)
        .title(Notes::title_main)
        .subscription(Notes::subscription)
}

impl Notes {
    fn view_main(&self) -> Element<'_, Message> {
        self.view(window::Id::unique())
    }

    fn title_main(&self) -> String {
        "Notes".to_owned()
    }
}

fn daemon() -> impl TestProgram<State = Notes, Message = Message> {
    iced::daemon(
        || {
            let (_, open) = window::open(window::Settings::default());
            (Notes::default(), open.map(Message::Opened))
        },
        Notes::update,
        Notes::view,
    )
    .title(Notes::title)
    .subscription(Notes::subscription)
}

fn harness() -> icedwright::Result<Harness<impl TestProgram<State = Notes, Message = Message>>> {
    Harness::new(program())
}

fn held() -> icedwright::Result<Harness<impl TestProgram<State = Notes, Message = Message>>> {
    Harness::builder(program())
        .tasks(|rules| {
            rules.hold::<SaveNote>();
        })
        .build()
}

#[cfg(test)]
fn expect_error(result: icedwright::Result) -> ExpectError {
    match result {
        Err(Error::Expect(error)) => error,
        other => panic!("expected an expectation failure, got {other:?}"),
    }
}

fn add(
    ui: &mut Harness<impl TestProgram<State = Notes, Message = Message>>,
    item: &str,
) -> icedwright::Result {
    ui.get_by_role(role::TextBox).name("New item").fill(item)?;
    ui.get_by_role(role::TextBox)
        .name("New item")
        .press(chord!(Enter))?;
    Ok(())
}

#[test]
fn visibility_attachment_and_absence() -> icedwright::Result {
    let mut ui = harness()?;
    expect(ui.get_by_role(role::Heading).name("Notes")).to_be_visible()?;
    expect(ui.get_by_role(role::Heading).name("Notes")).to_be_attached()?;
    expect(ui.get_by_text("Nowhere")).to_be_hidden()?;
    expect(ui.get_by_text("Nowhere")).not().to_be_attached()?;
    expect(ui.get_by_text("Nowhere")).not().to_be_visible()?;
    Ok(())
}

#[test]
fn enabled_disabled_and_an_unknown_state() -> icedwright::Result {
    let mut ui = harness()?;
    expect(ui.get_by_role(role::Button).name("Save")).to_be_enabled()?;
    expect(ui.get_by_role(role::Button).name("Archive")).to_be_disabled()?;
    let before = ui.now();
    let result = expect(ui.get_by_role(role::Button).name("Plain")).to_be_enabled();
    let error = expect_error(result);
    assert!(
        matches!(
            error.check(),
            Some(icedwright_check::CheckError::StateUnknown { .. })
        ),
        "{error}"
    );
    assert_eq!(
        ui.now() - before,
        ui.default_timeout(),
        "an idle app jumps to the deadline"
    );
    let negated = expect(ui.get_by_role(role::Button).name("Plain"))
        .not()
        .to_be_disabled();
    assert!(negated.is_err(), "unknown is not false, even under not()");
    Ok(())
}

#[test]
fn focus_and_editability() -> icedwright::Result {
    let mut ui = harness()?;
    expect(ui.get_by_role(role::TextBox).name("New item"))
        .not()
        .to_be_focused()?;
    ui.get_by_role(role::TextBox).name("New item").focus()?;
    expect(ui.get_by_role(role::TextBox).name("New item")).to_be_focused()?;
    expect(ui.get_by_role(role::TextBox).name("New item")).to_be_editable()?;
    Ok(())
}

#[test]
fn texts_counts_roles_and_names() -> icedwright::Result {
    let mut ui = harness()?;
    for item in ["Peas", "Beans", "Leeks"] {
        add(&mut ui, item)?;
    }
    expect(ui.get_by_role(role::ListItem)).to_have_count(3)?;
    expect(ui.get_by_role(role::ListItem)).to_have_texts(["Peas", "Beans", "Leeks"])?;
    expect(ui.get_by_role(role::List).name("Items")).to_contain_text("Beans")?;
    expect(ui.get_by_role(role::ListItem).first()).to_have_text("Peas")?;
    expect(ui.get_by_role(role::ListItem).last()).to_have_text(TextMatch::regex("^Lee"))?;
    expect(ui.get_by_role(role::Heading)).to_have_role(Role::Heading)?;
    expect(ui.get_by_role(role::Heading)).to_have_accessible_name("Notes")?;
    expect(ui.get_by_role(role::Heading)).to_have_level(2)?;
    expect(ui.get_by_role(role::Button).name("Copy"))
        .to_have_accessible_description("Copies every item")?;
    Ok(())
}

#[test]
fn strictness_is_refused_on_the_first_attempt() -> icedwright::Result {
    let mut ui = harness()?;
    add(&mut ui, "Peas")?;
    add(&mut ui, "Beans")?;
    let before = ui.now();
    let error = expect(ui.get_by_role(role::ListItem))
        .to_have_text("Peas")
        .unwrap_err();
    assert!(error.to_string().contains("Beans"), "{error}");
    assert_eq!(ui.now(), before);
    Ok(())
}

#[test]
fn checked_pressed_expanded_selected_and_value() -> icedwright::Result {
    let mut ui = harness()?;
    expect(ui.get_by_role(role::CheckBox).name("Done"))
        .not()
        .to_be_checked()?;
    ui.get_by_role(role::CheckBox).name("Done").click()?;
    expect(ui.get_by_role(role::CheckBox).name("Done")).to_be_checked()?;
    expect(ui.get_by_role(role::CheckBox).name("Done")).to_be_checked_with(Checked::True)?;
    ui.get_by_role(role::ToggleButton)
        .name("Power")
        .press_toggle(true)?;
    expect(ui.get_by_role(role::ToggleButton).name("Power")).to_be_pressed()?;
    ui.get_by_role(role::Button).name("More").click()?;
    expect(ui.get_by_role(role::Button).name("More")).to_be_expanded()?;
    expect(ui.get_by_role(role::ListOption).name("Pinned")).to_be_selected()?;
    ui.get_by_role(role::Slider)
        .name("Volume")
        .set_value(42.0)?;
    expect(ui.get_by_role(role::Slider).name("Volume")).to_have_value(42.0)?;
    ui.get_by_role(role::TextBox)
        .name("New item")
        .fill("Kale")?;
    expect(ui.get_by_role(role::TextBox).name("New item")).to_have_value("Kale")?;
    Ok(())
}

#[test]
fn in_viewport_before_and_after_scrolling_into_view() -> icedwright::Result {
    let mut ui = harness()?;
    expect(ui.get_by_role(role::Paragraph).name("Far away"))
        .not()
        .to_be_in_viewport()?;
    ui.get_by_role(role::Paragraph)
        .name("Far away")
        .scroll_into_view()?;
    expect(ui.get_by_role(role::Paragraph).name("Far away")).to_be_in_viewport()?;
    expect(ui.get_by_role(role::Paragraph).name("Far away"))
        .to_be_in_viewport_ratio(Ratio::new(0.9)?)?;
    Ok(())
}

#[test]
fn an_assertion_waits_through_a_timer_in_virtual_time() -> icedwright::Result {
    let mut ui = harness()?;
    ui.get_by_role(role::Button).name("Save").click()?;
    expect(ui.get_by_text("Toast shown")).to_be_visible()?;
    let shown = ui.now();
    expect(ui.get_by_text("Toast shown")).to_be_hidden()?;
    assert_eq!(ui.now() - shown, VirtualDuration::from_secs(3));
    expect(ui.get_by_text("Toast shown"))
        .during(Duration::from_secs(2))
        .to_be_hidden()?;
    Ok(())
}

#[test]
fn during_fails_when_the_state_breaks_inside_the_window() -> icedwright::Result {
    let mut ui = harness()?;
    ui.get_by_role(role::Button).name("Save").click()?;
    let error = expect_error(
        expect(ui.get_by_text("Toast shown"))
            .during(Duration::from_secs(5))
            .to_be_visible(),
    );
    assert!(error.to_string().contains("stopped holding"), "{error}");
    Ok(())
}

#[test]
fn a_zero_timeout_evaluates_once() -> icedwright::Result {
    let mut ui = harness()?;
    ui.get_by_role(role::Button).name("Save").click()?;
    let before = ui.now();
    let error = expect_error(
        expect(ui.get_by_text("Draft"))
            .timeout(VirtualDuration::ZERO)
            .to_be_visible(),
    );
    assert!(error.to_string().contains("1 attempts"), "{error}");
    assert_eq!(ui.now(), before);
    Ok(())
}

#[test]
fn the_failure_report_has_every_section() -> icedwright::Result {
    let mut ui = harness()?;
    let error = expect_error(
        expect(ui.get_by_role(role::Button).name("Save"))
            .message("the save button should be off while nothing changed")
            .to_be_disabled(),
    );
    let report = error.to_string();
    for section in [
        "expect(get_by_role(role::Button).name(\"Save\")).to_be_disabled() failed",
        "after 5.000 s of virtual time",
        "at crates/icedwright/tests/expect.rs:",
        "the save button should be off while nothing changed",
        "Expected: disabled",
        "Received: enabled (annotation from app)",
        "Resolved to:",
        "Around it:",
        "<- here",
        "Call log:",
        "+5.000s  timeout",
        "The app was idle from",
        "Trace:",
    ] {
        assert!(report.contains(section), "missing {section:?} in\n{report}");
    }
    let screenshot = report
        .lines()
        .find_map(|line| line.trim().strip_prefix("Screenshot: "))
        .map(std::path::PathBuf::from);
    let screenshot = screenshot.unwrap_or_else(|| panic!("no screenshot in\n{report}"));
    assert!(screenshot.exists(), "{}", screenshot.display());
    assert!(screenshot.to_string_lossy().ends_with(".expect-1.png"));
    Ok(())
}

#[test]
fn a_missing_node_reports_the_nearest_match() -> icedwright::Result {
    let mut ui = harness()?;
    let error = expect_error(
        expect(ui.get_by_role(role::Button).name("Sav"))
            .timeout(VirtualDuration::from_millis(100))
            .to_be_visible(),
    );
    let report = error.to_string();
    assert!(report.contains("Resolved to nothing"), "{report}");
    assert!(report.contains("button \"Save\""), "{report}");
    Ok(())
}

struct ItemCount(usize);

impl NodeMatcher for ItemCount {
    fn name(&self) -> Cow<'static, str> {
        "to_have_items".into()
    }

    fn check(&self, view: &NodeView<'_>) -> Outcome {
        let items = view
            .descendants()
            .filter(|node| node.role == Role::ListItem)
            .count();
        Outcome::compare(self.0, items)
    }
}

#[test]
fn a_custom_matcher_retries_and_negates_like_the_rest() -> icedwright::Result {
    let mut ui = harness()?;
    add(&mut ui, "Peas")?;
    add(&mut ui, "Beans")?;
    expect(ui.get_by_role(role::List)).to_satisfy(ItemCount(2))?;
    expect(ui.get_by_role(role::List))
        .not()
        .to_satisfy(ItemCount(3))?;
    let error = expect_error(
        expect(ui.get_by_role(role::List))
            .timeout(VirtualDuration::from_millis(50))
            .to_satisfy(ItemCount(4)),
    );
    assert!(
        error.to_string().contains("to_have_items() failed"),
        "{error}"
    );
    Ok(())
}

#[test]
fn soft_failures_are_collected_and_reported_by_finish() -> icedwright::Result {
    let mut ui = harness()?;
    expect(ui.get_by_text("One"))
        .timeout(VirtualDuration::ZERO)
        .soft()
        .to_be_visible()?;
    expect(ui.get_by_text("Two"))
        .timeout(VirtualDuration::ZERO)
        .soft()
        .to_be_visible()?;
    expect(ui.get_by_role(role::Heading))
        .soft()
        .to_be_visible()?;
    match ui.finish() {
        Err(Error::Expect(ExpectError::Soft(all))) => assert_eq!(all.len(), 2),
        other => panic!("expected two soft failures, got {other:?}"),
    }
    Ok(())
}

#[test]
fn a_hard_failure_lists_the_soft_ones_before_it() -> icedwright::Result {
    let mut ui = harness()?;
    expect(ui.get_by_text("One"))
        .timeout(VirtualDuration::ZERO)
        .soft()
        .to_be_visible()?;
    let error = expect_error(
        expect(ui.get_by_text("Two"))
            .timeout(VirtualDuration::ZERO)
            .to_be_visible(),
    );
    assert_eq!(error.soft_failures().len(), 1);
    assert!(
        error.to_string().contains("Soft failures before it"),
        "{error}"
    );
    ui.finish()
}

#[test]
fn a_harness_dropped_with_soft_failures_fails_the_test() {
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let mut ui = harness().unwrap();
        expect(ui.get_by_text("One"))
            .timeout(VirtualDuration::ZERO)
            .soft()
            .to_be_visible()
            .unwrap();
    }));
    assert!(outcome.is_err());
}

#[test]
fn message_expectations_with_marks_patterns_and_order() -> icedwright::Result {
    let mut ui = harness()?;
    let mark = ui.mark();
    ui.get_by_role(role::Button).name("Save").click()?;
    ui.expect_messages().since(mark).to_contain(Message::Save)?;
    ui.expect_messages().to_match(message!(Message::Saved(_)))?;
    let wanted = 7;
    ui.expect_messages()
        .to_match(message!(Message::Saved(id) if *id == wanted))?;
    ui.expect_messages()
        .to_match_count(message!(Message::Save | Message::Saved(_)), 2)?;
    ui.expect_messages()
        .to_match_in_order([message!(Message::Save), message!(Message::Saved(_))])?;
    let error = expect_error(
        ui.expect_messages()
            .timeout(VirtualDuration::ZERO)
            .to_match_in_order([message!(Message::Saved(_)), message!(Message::Save)]),
    );
    assert!(error.to_string().contains("Message::Save"), "{error}");
    let after = ui.mark();
    ui.expect_messages().since(after).to_be_empty()?;
    ui.expect_messages()
        .not()
        .to_match(message!(Message::Copy))?;
    ui.expect_messages()
        .timeout(VirtualDuration::ZERO)
        .soft()
        .to_contain(Message::Copy)?;
    assert!(ui.finish().is_err());
    Ok(())
}

#[test]
fn task_expectations_see_a_held_save() -> icedwright::Result {
    let mut ui = held()?;
    ui.expect_tasks().to_be_idle()?;
    ui.get_by_role(role::Button).name("Save").click()?;
    ui.expect_tasks().to_have_held::<SaveNote>()?;
    ui.expect_tasks().to_have_pending::<SaveNote>()?;
    ui.expect_tasks().to_have_pending_count(1)?;
    ui.expect_tasks().to_be_idle()?;
    expect(ui.get_by_role(role::Status)).to_have_text("Saving")?;
    let error = expect_error(
        ui.expect_tasks()
            .timeout(VirtualDuration::ZERO)
            .not()
            .to_have_held::<SaveNote>(),
    );
    assert!(error.to_string().contains("Held tasks"), "{error}");
    ui.tasks().release::<SaveNote>()?;
    expect(ui.get_by_role(role::Status)).to_have_text("Saved")?;
    ui.expect_tasks().not().to_have_pending::<SaveNote>()?;
    ui.finish()
}

#[test]
fn clipboard_expectations() -> icedwright::Result {
    let mut ui = harness()?;
    ui.expect_clipboard().to_be_empty()?;
    add(&mut ui, "Peas")?;
    ui.get_by_role(role::Button).name("Copy").click()?;
    ui.expect_clipboard().to_have_text("Peas")?;
    ui.expect_clipboard().not().to_be_empty()?;
    ui.expect_clipboard().not().to_have_primary_text("Peas")?;
    Ok(())
}

#[test]
fn window_expectations_count_title_and_theme() -> icedwright::Result {
    let mut ui = Harness::new(daemon())?;
    ui.expect_windows().to_have_count(1)?;
    ui.expect_windows().to_have_title("Notes")?;
    ui.get_by_role(role::Button).name("Preferences").click()?;
    ui.expect_windows().to_have_count(2)?;
    let preferences = ui.state().preferences.unwrap();
    ui.expect_windows()
        .window(preferences)
        .to_have_title("Preferences")?;
    ui.set_system_theme(iced::theme::Mode::Dark)?;
    ui.expect_windows()
        .window(preferences)
        .to_have_theme_mode(iced::theme::Mode::Dark)?;
    Ok(())
}

#[test]
fn state_expectations_print_the_projection() -> icedwright::Result {
    let mut ui = harness()?;
    add(&mut ui, "Peas")?;
    add(&mut ui, "Beans")?;
    ui.expect_state(|notes| notes.items.len()).to_equal(2)?;
    ui.expect_state(|notes| notes.items.len())
        .to_satisfy(|n| *n > 1)?;
    ui.expect_state(|notes| notes.items.len())
        .not()
        .to_equal(3)?;
    let error = expect_error(
        ui.expect_state(|notes| notes.items.len())
            .timeout(VirtualDuration::ZERO)
            .to_equal(1),
    );
    let report = error.to_string();
    assert!(
        report.contains("Expected: 1") && report.contains("Received: 2"),
        "{report}"
    );
    Ok(())
}

/// A real clock that moves a minute on every read, so the ceiling is reached without waiting.
struct Racing {
    start: Instant,
    reads: AtomicU64,
}

impl RealClock for Racing {
    fn now(&self) -> Instant {
        let reads = u32::try_from(self.reads.fetch_add(1, Ordering::SeqCst)).unwrap_or(u32::MAX);
        self.start + Duration::from_secs(60) * reads
    }
}

#[test]
fn a_wait_on_a_silent_external_source_stops_at_the_ceiling() -> icedwright::Result {
    let key = 41;
    let _sender = zoo::fed(key);
    let start = icedwright::SystemClock.now();
    let mut ui = Harness::builder(zoo::program(zoo::Page::External, Some(key)))
        .external_source(ExternalSource::Subscriptions)
        .real_clock(Arc::new(Racing {
            start,
            reads: AtomicU64::new(0),
        }))
        .build()?;
    let deadline = ui.now() + ui.default_timeout();
    let error = expect_error(expect(ui.get_by_text("never")).to_be_visible());
    let report = error.to_string();
    assert!(report.contains("subscriptions"), "{report}");
    assert!(report.contains("fixed real-time ceiling"), "{report}");
    assert_eq!(
        ui.now(),
        deadline,
        "virtual time stands still at the deadline while it waits"
    );
    Ok(())
}

#[test]
fn a_delivery_from_a_declared_source_lands_at_the_deadline() -> icedwright::Result {
    let key = 42;
    let sender = zoo::fed(key);
    let mut ui = Harness::builder(zoo::program(zoo::Page::External, Some(key)))
        .external_source(ExternalSource::Subscriptions)
        .build()?;
    let deadline = ui.now() + ui.default_timeout();
    let thread = std::thread::spawn(move || sender.unbounded_send(9).is_ok());
    expect(ui.get_by_text("fed [9]")).to_be_visible()?;
    assert!(thread.join().unwrap_or(false));
    assert_eq!(ui.now(), deadline);
    Ok(())
}

#[test]
fn during_completes_on_virtual_time_while_a_declared_source_is_live() -> icedwright::Result {
    let key = 43;
    let _sender = zoo::fed(key);
    let start = icedwright::SystemClock.now();
    let mut ui = Harness::builder(zoo::program(zoo::Page::External, Some(key)))
        .external_source(ExternalSource::Subscriptions)
        .real_clock(Arc::new(Racing {
            start,
            reads: AtomicU64::new(0),
        }))
        .build()?;
    let opened = ui.now();
    expect(ui.get_by_text("fed []"))
        .during(Duration::from_secs(2))
        .to_be_visible()?;
    assert_eq!(ui.now(), opened + VirtualDuration::from_secs(2));
    Ok(())
}
