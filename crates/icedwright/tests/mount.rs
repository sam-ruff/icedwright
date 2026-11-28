//! Component tests: one view function mounted with its props, typed on its own message.

mod common;

use iced::Element;
use iced::theme::Mode;
use iced::widget::{button, column, text};
use icedwright::matrix::{Size, Theme};
use icedwright::prelude::*;
use icedwright::testing::Mount;
use icedwright_probe::semantic;

/// A tally's own message, as a component would define it.
#[derive(Debug, Clone, PartialEq)]
enum Bump {
    Up,
    By(u32),
}

#[derive(Debug, Clone)]
struct Tally {
    label: String,
    count: u32,
}

fn tally(props: &Tally) -> Element<'_, Bump> {
    column![
        text(format!("{}: {}", props.label, props.count)),
        semantic(button(text("+")).on_press(Bump::Up))
            .role(role::Button)
            .name("Up"),
    ]
    .into()
}

fn apply(props: &mut Tally, bump: &Bump) {
    match bump {
        Bump::Up => props.count += 1,
        Bump::By(by) => props.count += by,
    }
}

fn mounted() -> icedwright::Result<Mount<Tally, Bump>> {
    let props = Tally {
        label: "Apples".to_owned(),
        count: 0,
    };
    Ok(Mount::new(props, tally)?.on_message(apply))
}

#[test]
fn a_click_reaches_the_typed_log_and_the_props() -> icedwright::Result {
    let mut m = mounted()?;
    common::click(m.get_by_role(role::Button).name("Up"))?;
    let logged: Vec<Bump> = m.messages().iter().map(|r| r.message.clone()).collect();
    assert_eq!(logged, vec![Bump::Up]);
    assert_eq!(m.state().count, 1);
    assert!(common::shows(&mut m, "Apples: 1")?);
    m.dispatch(Bump::By(4))?;
    assert!(common::shows(&mut m, "Apples: 5")?);
    m.into_harness().finish()
}

#[test]
fn without_on_message_messages_are_only_logged() -> icedwright::Result {
    let props = Tally {
        label: "Pears".to_owned(),
        count: 2,
    };
    let mut m = Mount::new(props, tally)?;
    common::click(m.get_by_role(role::Button).name("Up"))?;
    assert_eq!(m.messages().len(), 1);
    assert_eq!(m.state().count, 2);
    Ok(())
}

#[test]
fn set_props_settles_and_the_next_tree_shows_it() -> icedwright::Result {
    let mut m = mounted()?;
    assert!(common::shows(&mut m, "Apples: 0")?);
    m.set_props(|props| {
        props.label = "Plums".to_owned();
        props.count = 9;
    })?;
    assert!(common::shows(&mut m, "Plums: 9")?);
    assert!(!common::shows(&mut m, "Apples: 0")?);
    Ok(())
}

/// Props that cannot be cloned are built by a function, once per boot.
struct Counted {
    count: std::cell::Cell<u32>,
}

#[test]
fn props_without_clone_come_from_a_function() -> icedwright::Result {
    let mut m = Mount::from_fn(
        || Counted {
            count: std::cell::Cell::new(3),
        },
        |props: &Counted| -> Element<'_, Bump> {
            text(format!("count {}", props.count.get())).into()
        },
    )?;
    assert!(common::shows(&mut m, "count 3")?);
    Ok(())
}

#[icedwright::test(matrix(sizes(Size::Phone, Size::Desktop), themes(Theme::Light, Theme::Dark)))]
fn mounts_in_every_combination(env: &Environment) -> icedwright::Result {
    let mut m = mounted()?.with_config(env.apply(HarnessConfig::default()))?;
    let window = m.main_window()?.id();
    let info = m.window_info(window)?;
    assert_eq!(info.theme_mode, Mode::from(env.theme));
    let (width, _) = env.size.map(Size::dimensions).unwrap_or_default();
    assert_eq!(info.logical_size.get().width, f32::from(width));
    common::click(m.get_by_role(role::Button).name("Up"))?;
    assert_eq!(m.state().count, 1);
    Ok(())
}
