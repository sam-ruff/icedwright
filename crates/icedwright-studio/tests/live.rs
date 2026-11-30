//! The inspector, the recorder and the headed view, driven through icedwright. The app they
//! attach to is the `todo` example in its own harness, served through a fake connection,
//! because `icedwright-remote`'s in-process `HarnessConnection` is not built yet.

mod common;

use std::sync::Arc;

use icedwright::prelude::*;
use icedwright::units::{Logical, Point};
use icedwright_locator::resolve;
use icedwright_protocol::{
    WireButton, WireEvent, WireKey, WireLocation, WireModifiers, WirePhysicalKey,
};
use icedwright_semantics::SemanticTree;
use icedwright_studio::headed::{ConnectionId, HeadedEvent, HeadedReply, PausedAt};
use icedwright_studio::model::TraceModel;
use icedwright_studio::{Observed, StartMode};
use icedwright_types::input::NamedKey;
use todo::Ids;

fn centre(tree: &SemanticTree, locator: &Locator) -> icedwright::Result<Point> {
    let id = resolve(tree, locator).map_err(icedwright::Error::other)?;
    let bounds = tree
        .get(id)
        .map(|n| n.bounds)
        .unwrap_or(icedwright::units::Rect::new(
            Point::new(0.0, 0.0),
            icedwright::units::Size::new(0.0, 0.0),
        ));
    Ok(Point::new(
        bounds.x + bounds.width / 2.0,
        bounds.y + bounds.height / 2.0,
    ))
}

fn attached(
    app: common::FakeApp,
) -> icedwright::Result<
    Harness<
        impl TestProgram<State = icedwright_studio::Studio, Message = icedwright_studio::Message>,
    >,
> {
    common::studio(
        common::services(Vec::new(), app, None),
        StartMode::Attach { socket: None },
        common::DESKTOP,
    )
}

/// Where a point of the app's frame is drawn inside studio's "Live frame" image, relative
/// to the image's corner.
fn on_frame(
    studio: &SemanticTree,
    frame: icedwright::units::Size,
    point: Point,
) -> icedwright::Result<Logical<Point>> {
    let image = get_by_role(role::Image).name("Live frame");
    let id = resolve(studio, &image).map_err(icedwright::Error::other)?;
    let bounds = studio.get(id).map(|n| n.bounds).unwrap_or_default();
    Ok(common::on_image(bounds, frame, point))
}

// milestone: Traces and studio
#[test]
fn hovering_the_add_button_suggests_its_test_id_then_its_role_and_name() -> icedwright::Result {
    let mut todo = common::todo()?;
    let tree = todo.tree()?;
    let window = todo.main_window()?.id();
    let frame = todo.render(window)?;
    let size = frame.logical_size().get();
    let add = centre(&tree, &get_by_role(role::Button).name("Add").any_role())?;
    let mut ui = attached(common::FakeApp {
        tree: (*tree).clone(),
        frame: Some(frame),
        session: Vec::new(),
    })?;
    expect(ui.get_by_role(role::Image).name("Live frame")).to_be_visible()?;
    let studio_tree = ui.tree()?;
    let at = on_frame(&studio_tree, size, add)?;
    ui.get_by_role(role::Image)
        .name("Live frame")
        .hover_with(Hover::new().position(at))?;
    let locators = get_by_role(role::List).name("Locators");
    expect(ui.locate(locators.clone().get_by_text("get_by_test_id(\"add\")"))).to_be_visible()?;
    expect(ui.locate(locators.get_by_text("get_by_role(role::Button).name(\"Add\")")))
        .to_be_visible()?;
    let recommended = ui
        .state()
        .inspector()
        .hovered
        .as_ref()
        .and_then(|p| p.candidates.first().map(|c| c.suggestion.locator.clone()));
    let recommended = recommended
        .ok_or_else(|| icedwright::Error::other(std::io::Error::other("nothing hovered")))?;
    assert_eq!(
        recommended.count(&tree),
        1,
        "the suggestion finds exactly the button"
    );
    Ok(())
}

// milestone: Traces and studio
#[test]
fn a_typed_locator_reports_how_many_nodes_it_matches() -> icedwright::Result {
    let mut todo = common::todo()?;
    let tree = todo.tree()?;
    let mut ui = attached(common::FakeApp {
        tree: (*tree).clone(),
        frame: None,
        session: Vec::new(),
    })?;
    ui.get_by_role(role::TextBox)
        .name("Locator")
        .fill("role=togglebutton")?;
    expect(ui.get_by_role(role::Status).name("3 matches")).to_be_visible()?;
    Ok(())
}

fn key(text: Option<&str>, key: WireKey) -> WireEvent {
    WireEvent::KeyPressed {
        key: key.clone(),
        modified_key: key,
        physical_key: WirePhysicalKey::Unidentified,
        location: WireLocation::Standard,
        modifiers: WireModifiers::default(),
        text: text.map(str::to_owned),
        repeat: false,
    }
}

fn click_at(point: Point, tree: &Arc<SemanticTree>, out: &mut Vec<Observed>) {
    for event in [
        WireEvent::CursorMoved { position: point },
        WireEvent::ButtonPressed {
            button: WireButton::Left,
        },
        WireEvent::ButtonReleased {
            button: WireButton::Left,
        },
    ] {
        out.push(Observed {
            generation: 0,
            event,
            tree: Arc::clone(tree),
        });
    }
}

/// The input clicked, "Buy milk" typed, Enter pressed and the new row's checkbox ticked, as
/// the probe would report them, each against the tree it arrived at.
fn todo_session() -> icedwright::Result<Vec<Observed>> {
    let mut todo = common::todo()?;
    let empty = todo.tree()?;
    let input = centre(&empty, &get_by_test_id(Ids::NewItem))?;
    todo.get_by_test_id(Ids::NewItem)
        .into_role::<role::TextBox>()
        .fill("Buy milk")?;
    let typed = todo.tree()?;
    todo.keyboard().press(chord!(Enter))?;
    let added = todo.tree()?;
    let checkbox = centre(
        &added,
        &get_by_role(role::CheckBox).name("Buy milk").any_role(),
    )?;

    let mut session = Vec::new();
    click_at(input, &empty, &mut session);
    for c in "Buy milk".chars() {
        let text = c.to_string();
        session.push(Observed {
            generation: 1,
            event: key(Some(&text), WireKey::Character(text.clone())),
            tree: Arc::clone(&empty),
        });
    }
    session.push(Observed {
        generation: 2,
        event: key(Some("\r"), WireKey::Named(NamedKey::Enter)),
        tree: Arc::clone(&typed),
    });
    click_at(checkbox, &added, &mut session);
    Ok(session)
}

// milestone: Traces and studio
#[test]
fn recording_a_todo_session_writes_a_test() -> icedwright::Result {
    let mut todo = common::todo()?;
    let tree = todo.tree()?;
    let mut ui = attached(common::FakeApp {
        tree: (*tree).clone(),
        frame: None,
        session: todo_session()?,
    })?;
    ui.locate(common::mode("Recorder")).click()?;
    ui.get_by_role(role::Button)
        .name("Start recording")
        .click()?;
    expect(ui.get_by_role(role::Button).name("Start recording")).to_be_enabled()?;
    expect_code_line(&mut ui, "check()")?;
    insta::assert_snapshot!(ui.state().recorder().code.clone());

    ui.get_by_role(role::Button).name("Copy test").click()?;
    let code = ui.state().recorder().code.clone();
    ui.expect_clipboard().to_have_text(code.as_str())?;
    Ok(())
}

// milestone: Traces and studio
#[test]
fn selector_style_is_a_toggle_away() -> icedwright::Result {
    let mut todo = common::todo()?;
    let tree = todo.tree()?;
    let mut ui = attached(common::FakeApp {
        tree: (*tree).clone(),
        frame: None,
        session: todo_session()?,
    })?;
    ui.locate(common::mode("Recorder")).click()?;
    ui.get_by_role(role::Button)
        .name("Start recording")
        .click()?;
    ui.get_by_role(role::Tab).name("sel! literals").click()?;
    expect_code_line(
        &mut ui,
        "ui.locate(&sel!(\"role=checkbox[name=\\\"Buy milk\\\"]\")).check()?;",
    )?;
    Ok(())
}

/// The emitted test shows a line containing `wanted`, numbered and highlighted.
fn expect_code_line(
    ui: &mut Harness<impl TestProgram<State = icedwright_studio::Studio>>,
    wanted: &str,
) -> icedwright::Result {
    let code = ui.state().recorder().code.clone();
    let line = code
        .lines()
        .find(|line| line.contains(wanted))
        .ok_or_else(|| {
            icedwright::Error::other(std::io::Error::other(format!("no line has {wanted}")))
        })?;
    let shown = get_by_role(role::Region)
        .name("Emitted test")
        .get_by_role(role::Text)
        .name(line);
    expect(ui.locate(shown)).to_be_visible()
}

// milestone: Traces and studio
#[test]
fn a_headed_test_streams_its_frame_and_waits_for_step_over() -> icedwright::Result {
    let bytes = common::todo_trace("headed")?;
    let model = TraceModel::load(bytes).map_err(icedwright::Error::other)?;
    let first = model
        .steps
        .first()
        .cloned()
        .ok_or_else(|| icedwright::Error::other(std::io::Error::other("no steps")))?;
    let connection = ConnectionId(0);
    let headed = common::FakeHeaded {
        events: vec![
            HeadedEvent::Connected {
                connection,
                test: "todo::adds".to_owned(),
                step_mode: true,
                slow_mo: None,
                frame: first.frame_before.clone(),
                tree: Arc::clone(&first.tree_before),
            },
            HeadedEvent::Step {
                connection,
                step: Box::new(first),
            },
            HeadedEvent::Paused {
                connection,
                at: PausedAt {
                    next: Some("tests/ui.rs:9".to_owned()),
                    label: Some("click Add".to_owned()),
                    locator: None,
                    target: None,
                    depth: 0,
                },
            },
        ],
        ..common::FakeHeaded::default()
    };
    let mut ui = common::studio(
        common::services(Vec::new(), common::no_app(), Some(headed.clone())),
        StartMode::Headed,
        common::DESKTOP,
    )?;
    expect(ui.get_by_role(role::Heading).name("adds")).to_be_visible()?;
    expect(ui.get_by_role(role::Status).name("Paused").nth(0)).to_be_visible()?;
    expect(ui.get_by_role(role::Image).name("Snapshot")).to_be_visible()?;
    let rows = get_by_role(role::List)
        .name("Steps")
        .get_by_role(role::ListItem);
    expect(ui.locate(rows.clone())).to_have_count(2)?;
    let next = rows.name("Next: click Add");
    expect(ui.locate(next.clone())).to_be_selected()?;
    expect(ui.locate(next)).to_have_accessible_description("paused before this step")?;
    expect(ui.get_by_role(role::Text).name("Next: click Add")).to_be_visible()?;
    expect(
        ui.get_by_role(role::Status)
            .name("Paused before click Add at tests/ui.rs:9"),
    )
    .to_be_visible()?;
    assert_eq!(headed.replies(), [(connection, HeadedReply::Ack)]);

    ui.get_by_role(role::Button).name("Step over").click()?;
    expect(ui.get_by_role(role::Status).name("Running").nth(0)).to_be_visible()?;
    assert_eq!(
        headed.replies(),
        [
            (connection, HeadedReply::Ack),
            (connection, HeadedReply::Continue)
        ]
    );
    expect(ui.get_by_role(role::Button).name("Pause")).to_be_enabled()?;
    Ok(())
}

// milestone: Traces and studio
#[test]
fn each_headed_test_holds_its_frame_for_its_own_slow_motion() -> icedwright::Result {
    let bytes = common::todo_trace("slow-motion")?;
    let model = TraceModel::load(bytes).map_err(icedwright::Error::other)?;
    let first = model
        .steps
        .first()
        .cloned()
        .ok_or_else(|| icedwright::Error::other(std::io::Error::other("no steps")))?;
    let (quick, slow) = (ConnectionId(0), ConnectionId(1));
    let test = |connection, millis| {
        [
            HeadedEvent::Connected {
                connection,
                test: format!("todo::held_{millis}"),
                step_mode: false,
                slow_mo: Some(std::time::Duration::from_millis(millis)),
                frame: first.frame_before.clone(),
                tree: Arc::clone(&first.tree_before),
            },
            HeadedEvent::Step {
                connection,
                step: Box::new(first.clone()),
            },
        ]
    };
    let headed = common::FakeHeaded {
        events: test(quick, 250)
            .into_iter()
            .chain(test(slow, 1000))
            .collect(),
        ..common::FakeHeaded::default()
    };
    let mut ui = common::studio(
        common::services(Vec::new(), common::no_app(), Some(headed.clone())),
        StartMode::Headed,
        common::DESKTOP,
    )?;
    expect(ui.get_by_role(role::Heading).name("held_250")).to_be_visible()?;
    assert_eq!(headed.replies(), []);
    ui.advance(VirtualDuration::from_millis(300))?;
    assert_eq!(
        headed.replies(),
        [(quick, HeadedReply::Ack)],
        "the quick test's hold passed and the slow one's did not"
    );
    ui.advance(VirtualDuration::from_millis(600))?;
    assert_eq!(headed.replies(), [(quick, HeadedReply::Ack)]);
    ui.advance(VirtualDuration::from_millis(200))?;
    assert_eq!(
        headed.replies(),
        [(quick, HeadedReply::Ack), (slow, HeadedReply::Ack)]
    );
    Ok(())
}
