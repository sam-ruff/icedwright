//! What a trace keeps of a session on the todo app, for studio's views: the point each action
//! used and its call log, the tasks that ran, each attempt of an `expect`, and the files the
//! test attached.

mod common;

use icedwright::prelude::*;
use icedwright_trace::{StepKind, TraceConfig, TraceMode, TraceReader, TraceTaskChange};
use todo::store::{MemoryStore, SaveTodos};
use todo::{Annotations, Ids};

fn out(test: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("todo-trace-{}-{test}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

/// This test's trace: under `dir`, unless `ICEDWRIGHT_TRACE_DIR` or `ICEDWRIGHT_OUT_DIR` sent
/// it elsewhere, named after the test's thread.
fn trace_under(dir: &std::path::Path) -> icedwright::Result<TraceReader> {
    let thread = std::thread::current();
    let test = thread.name().unwrap_or("main");
    let file = format!("{}.iwtrace", test.rsplit("::").next().unwrap_or(test));
    let env = icedwright::EnvOverrides::from_env().ok();
    let mut dirs = vec![dir.to_path_buf()];
    dirs.extend(env.as_ref().and_then(|e| e.trace_dir.clone()));
    dirs.extend(env.as_ref().and_then(|e| e.out_dir.clone()));
    let mut found = Vec::new();
    while let Some(dir) = dirs.pop() {
        for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                dirs.push(path);
            } else if path.file_name().is_some_and(|n| n == file.as_str()) {
                found.push(path);
            }
        }
    }
    found.sort();
    found.dedup();
    let [path] = found.as_slice() else {
        return Err(icedwright::Error::other(std::io::Error::other(format!(
            "expected one {file} under {}, found {found:?}",
            dir.display()
        ))));
    };
    Ok(TraceReader::open(path)?)
}

// milestone: Traces and studio
#[test]
fn a_trace_keeps_points_call_logs_tasks_attempts_and_attachments() -> icedwright::Result {
    let dir = out("records");
    let mut h = common::builder(MemoryStore::default(), Annotations::On)
        .trace(TraceConfig::new().mode(TraceMode::Always).out_dir(&dir))
        .tasks(|rules| {
            rules.hold::<SaveTodos>();
        })
        .build()?;
    let mut field = h.get_by_test_id(Ids::NewItem).into_role::<role::TextBox>();
    field.fill("Buy milk")?;
    h.get_by_role(role::Button).name("Add").click()?;
    h.tasks().resolve::<SaveTodos>(Ok(()))?;
    expect(h.get_by_text("Buy milk")).to_be_visible()?;
    // --8<-- [start:attach]
    h.attach("notes.txt", "the list had one item")?;
    // --8<-- [end:attach]
    assert!(h.attach("../escape.txt", "no").is_err());
    drop(h);

    let reader = trace_under(&dir)?;
    let steps = reader.steps();
    let click = steps
        .iter()
        .find(|s| matches!(&s.kind, StepKind::Action { action, .. } if action == "click"))
        .ok_or_else(|| icedwright::Error::other(std::io::Error::other("no click step")))?;
    assert!(
        matches!(&click.kind, StepKind::Action { point: Some(_), .. }),
        "the click keeps the point it used"
    );
    assert!(
        click
            .log
            .iter()
            .any(|line| line.text.starts_with("click at ")),
        "{:?}",
        click.log
    );

    let tasks: Vec<_> = steps.iter().flat_map(|s| &s.tasks).collect();
    let save = |change: TraceTaskChange| {
        tasks.iter().any(|task| {
            task.name
                .as_deref()
                .is_some_and(|n| n.ends_with("SaveTodos"))
                && task.change == change
        })
    };
    assert!(
        save(TraceTaskChange::Held),
        "the held save is in the trace: {tasks:?}"
    );
    assert!(save(TraceTaskChange::Resolved), "and so is its resolution");
    let finished_twice = tasks
        .windows(2)
        .any(|pair| pair[0].id == pair[1].id && pair[0].change == pair[1].change);
    assert!(!finished_twice, "no change is noted twice: {tasks:?}");

    let check = steps
        .iter()
        .find(|s| matches!(s.kind, StepKind::Expect { .. }))
        .ok_or_else(|| icedwright::Error::other(std::io::Error::other("no expect step")))?;
    assert_eq!(check.attempts.len(), 1, "{:?}", check.attempts);
    assert!(check.attempts[0].detail.starts_with("held after 1 attempt"));
    assert_eq!(check.attempts[0].matched, 1);

    assert_eq!(reader.attachments(), ["notes.txt"]);
    assert_eq!(
        reader.attachment("notes.txt")?,
        Some(b"the list had one item".to_vec())
    );
    Ok(())
}

// milestone: Traces and studio
#[test]
fn a_failed_expect_keeps_its_attempts_and_screenshot() -> icedwright::Result {
    let dir = out("failed");
    let mut h = common::builder(MemoryStore::default(), Annotations::On)
        .trace(TraceConfig::new().mode(TraceMode::OnFailure).out_dir(&dir))
        .build()?;
    common::add(&mut h, "Buy milk")?;
    let missing = expect(h.get_by_text("Buy bread"))
        .timeout(VirtualDuration::from_millis(200))
        .to_be_visible();
    assert!(missing.is_err());
    drop(h);

    let reader = trace_under(&dir)?;
    let last = reader
        .steps()
        .last()
        .ok_or_else(|| icedwright::Error::other(std::io::Error::other("no steps")))?;
    assert!(last.outcome.is_failure());
    assert!(!last.attempts.is_empty());
    assert!(last.attempts.iter().all(|attempt| attempt.matched == 0));
    let screenshots: Vec<String> = reader
        .attachments()
        .into_iter()
        .filter(|name| name.ends_with(".png"))
        .collect();
    assert_eq!(screenshots.len(), 1, "{screenshots:?}");
    Ok(())
}
