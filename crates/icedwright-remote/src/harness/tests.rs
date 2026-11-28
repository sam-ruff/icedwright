//! `answer` against `MockHarnessTarget`: the mapping from each request to harness calls,
//! with the skipped path and each error.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

use icedwright_protocol::{
    Hello, Input, NextTask, ProtocolError, RawWindow, Request, Snapshot, WaitIdle, WireButton,
};
use icedwright_types::{ScaleFactor, Size};
use mockall::predicate::eq;
use serde_json::json;

use super::*;

fn tree() -> RawTree {
    RawTree {
        windows: vec![RawWindow {
            id: Some(WindowId(0)),
            info: Some(RawWindowInfo {
                id: WindowId(0),
                title: "Demo".to_owned(),
                size: Size::new(100.0, 50.0),
                scale_factor: ScaleFactor::default(),
            }),
            root: icedwright_protocol::RawNode::new(
                icedwright_protocol::RawCall::Group,
                icedwright_types::Rect::default(),
            ),
        }],
    }
}

fn call<R: Request>(
    target: &mut MockHarnessTarget,
    served: &mut Served,
    request: R,
) -> Result<Value> {
    let params = serde_json::to_value(&request)?;
    answer(target, served, R::METHOD, params).map(|reply| reply.result)
}

fn code(result: &Result<Value>) -> Option<ErrorCode> {
    match result {
        Err(RemoteError::Protocol(ProtocolError::Reply { code, .. })) => Some(*code),
        _ => None,
    }
}

fn hello(os_keyboard: bool) -> Hello {
    Hello {
        protocol: PROTOCOL,
        client: "test".to_owned(),
        os_keyboard,
    }
}

#[test]
fn hello_names_the_app_and_its_windows() -> Result<()> {
    let mut target = MockHarnessTarget::new();
    target.expect_raw_tree().returning(|| Ok(tree()));
    target.expect_app().returning(|| "demo".to_owned());
    let welcome = call(&mut target, &mut Served::default(), hello(false))?;
    assert_eq!(welcome["app"], "demo");
    assert_eq!(welcome["windows"][0]["title"], "Demo");
    Ok(())
}

#[test]
fn the_os_keyboard_and_another_major_are_refused() {
    let mut target = MockHarnessTarget::new();
    let refused = call(&mut target, &mut Served::default(), hello(true));
    assert_eq!(code(&refused), Some(ErrorCode::Refused));
    let newer = Hello {
        protocol: (PROTOCOL.0 + 1, 0),
        ..hello(false)
    };
    let mismatch = call(&mut target, &mut Served::default(), newer);
    assert_eq!(code(&mismatch), Some(ErrorCode::ProtocolMismatch));
}

#[test]
fn a_long_poll_advances_virtual_time_until_the_generation_rises() -> Result<()> {
    let generation = Arc::new(AtomicU64::new(3));
    let mut target = MockHarnessTarget::new();
    let read = Arc::clone(&generation);
    target
        .expect_generation()
        .returning(move || read.load(Ordering::SeqCst));
    let bump = Arc::clone(&generation);
    target.expect_advance().times(2).returning(move || {
        bump.fetch_add(1, Ordering::SeqCst);
        Ok(true)
    });
    target.expect_raw_tree().returning(|| Ok(tree()));
    let poll = Snapshot {
        after: Some(Generation(4)),
        wait: None,
    };
    let answered = call(&mut target, &mut Served::default(), poll)?;
    assert_eq!(answered["tree"]["generation"], 5);
    Ok(())
}

#[test]
fn a_long_poll_with_nothing_left_to_wake_is_unchanged() -> Result<()> {
    let mut target = MockHarnessTarget::new();
    target.expect_generation().returning(|| 3);
    target.expect_advance().times(1).returning(|| Ok(false));
    target.expect_raw_tree().times(0);
    let poll = Snapshot {
        after: Some(Generation(3)),
        wait: None,
    };
    let answered = call(&mut target, &mut Served::default(), poll)?;
    assert_eq!(answered, json!("unchanged"));
    Ok(())
}

#[test]
fn input_reports_statuses_and_a_missing_window() -> Result<()> {
    let mut target = MockHarnessTarget::new();
    target.expect_generation().returning(|| 9);
    target
        .expect_input()
        .withf(|window, events| *window == WindowOrdinal(0) && events.len() == 1)
        .returning(|_, _| Ok((vec![WireStatus::Captured], Vec::new())));
    target
        .expect_input()
        .withf(|window, _| *window == WindowOrdinal(4))
        .returning(|_, _| Err(ErrorBody::new(ErrorCode::NoSuchWindow, "no window 4")));
    let press = |window| Input {
        window: WindowOrdinal(window),
        events: vec![WireEvent::ButtonPressed {
            button: WireButton::Left,
        }],
        guard: None,
    };
    let mut served = Served::default();
    let delivered = call(&mut target, &mut served, press(0))?;
    assert_eq!(delivered["statuses"], json!(["captured"]));
    assert_eq!(delivered["generation"], 9);
    let missing = call(&mut target, &mut served, press(4));
    assert_eq!(code(&missing), Some(ErrorCode::NoSuchWindow));
    Ok(())
}

#[test]
fn next_task_waits_for_a_start_and_hands_each_task_out_once() -> Result<()> {
    let ticks = Arc::new(AtomicUsize::new(0));
    let mut target = MockHarnessTarget::new();
    let seen = Arc::clone(&ticks);
    target.expect_started().returning(move || {
        if seen.load(Ordering::SeqCst) == 0 {
            Vec::new()
        } else {
            vec![(7, "demo::Load".to_owned())]
        }
    });
    let tick = Arc::clone(&ticks);
    target.expect_advance().returning(move || {
        // One wake-up starts the task; after that nothing is left to wake.
        Ok(tick.fetch_add(1, Ordering::SeqCst) == 0)
    });
    let next = || NextTask {
        name: "demo::Load".to_owned(),
        wait: None,
    };
    let mut served = Served::default();
    assert_eq!(call(&mut target, &mut served, next())?, json!(7));
    let again = call(&mut target, &mut served, next());
    assert_eq!(code(&again), Some(ErrorCode::Refused));
    Ok(())
}

#[test]
fn release_and_resolve_pass_their_errors_on() {
    let mut target = MockHarnessTarget::new();
    target
        .expect_release()
        .with(eq("demo::Load"), eq(7))
        .returning(|_, _| Err(ErrorBody::new(ErrorCode::BadRequest, "not registered")));
    target
        .expect_resolve()
        .returning(|_, _, _| Err(ErrorBody::new(ErrorCode::BadRequest, "wrong shape")));
    let mut served = Served::default();
    let released = call(
        &mut target,
        &mut served,
        icedwright_protocol::ReleaseTask {
            name: "demo::Load".to_owned(),
            task: WireTaskId(7),
        },
    );
    assert_eq!(code(&released), Some(ErrorCode::BadRequest));
    let resolved = call(
        &mut target,
        &mut served,
        icedwright_protocol::ResolveTask {
            name: "demo::Load".to_owned(),
            task: WireTaskId(7),
            output: TaskOutput::Value("1".to_owned()),
        },
    );
    assert_eq!(code(&resolved), Some(ErrorCode::BadRequest));
}

#[test]
fn wait_idle_advances_until_no_task_is_pending() -> Result<()> {
    let pending = Arc::new(AtomicUsize::new(1));
    let mut target = MockHarnessTarget::new();
    let read = Arc::clone(&pending);
    target
        .expect_pending()
        .returning(move || read.load(Ordering::SeqCst));
    let finish = Arc::clone(&pending);
    target.expect_advance().times(1).returning(move || {
        finish.store(0, Ordering::SeqCst);
        Ok(true)
    });
    assert_eq!(
        call(&mut target, &mut Served::default(), WaitIdle::default())?,
        Value::Null
    );
    Ok(())
}

#[test]
fn wait_idle_with_a_held_task_and_nothing_to_wake_is_refused() {
    let mut target = MockHarnessTarget::new();
    target.expect_pending().returning(|| 1);
    target.expect_advance().returning(|| Ok(false));
    let refused = call(&mut target, &mut Served::default(), WaitIdle::default());
    assert_eq!(code(&refused), Some(ErrorCode::Refused));
}

#[test]
fn rules_and_pick_mode() -> Result<()> {
    let mut target = MockHarnessTarget::new();
    target.expect_hold().with(eq("demo::Load")).returning(|_| 1);
    target.expect_remove_rule().with(eq(1)).returning(|_| true);
    target.expect_remove_rule().with(eq(2)).returning(|_| false);
    let mut served = Served::default();
    let hold = icedwright_protocol::HoldTask {
        name: "demo::Load".to_owned(),
    };
    assert_eq!(call(&mut target, &mut served, hold)?, json!(1));
    let remove = |rule| icedwright_protocol::RemoveRule {
        rule: WireRuleId(rule),
    };
    assert_eq!(call(&mut target, &mut served, remove(1))?, Value::Null);
    let missing = call(&mut target, &mut served, remove(2));
    assert_eq!(code(&missing), Some(ErrorCode::BadRequest));
    let inspect = icedwright_protocol::Inspect {
        window: WindowOrdinal(0),
        on: true,
    };
    let refused = call(&mut target, &mut served, inspect);
    assert_eq!(code(&refused), Some(ErrorCode::Refused));
    Ok(())
}
