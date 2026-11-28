//! Traces: written for a failing test, or for every test in `always` mode, under
//! `<out>/traces/`, and read back with `TraceReader`.

use iced::widget::text;
use iced::{Element, Theme};
use icedwright::prelude::*;
use icedwright_trace::{StepOutcome, TraceConfig, TraceMode, TraceReader};

#[derive(Debug, Clone)]
enum Message {
    Set(u32),
}

fn update(value: &mut u32, Message::Set(new): Message) {
    *value = new;
}

fn view(value: &u32) -> Element<'_, Message> {
    text(value.to_string()).into()
}

fn out(test: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("icedwright-trace-{}-{test}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

fn traces(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    fn walk(dir: &std::path::Path, found: &mut Vec<std::path::PathBuf>) {
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, found);
            } else if path.extension().is_some_and(|e| e == "iwtrace") {
                found.push(path);
            }
        }
    }
    let mut found = Vec::new();
    walk(dir, &mut found);
    found
}

fn harness(
    mode: TraceMode,
    dir: &std::path::Path,
) -> icedwright::Result<Harness<impl TestProgram<State = u32, Message = Message>>> {
    let program = iced::application(u32::default, update, view).theme(Theme::Light);
    Harness::builder(program)
        .trace(TraceConfig::new().mode(mode).out_dir(dir))
        .build()
}

#[test]
fn a_passing_test_writes_no_trace_on_failure_mode() -> icedwright::Result {
    let dir = out("passing");
    let mut h = harness(TraceMode::OnFailure, &dir)?;
    h.dispatch(Message::Set(1))?;
    drop(h);
    assert!(traces(&dir).is_empty());
    Ok(())
}

#[test]
fn a_failing_last_step_writes_its_trace() -> icedwright::Result {
    let dir = out("failing");
    let mut h = harness(TraceMode::OnFailure, &dir)?;
    h.dispatch(Message::Set(2))?;
    h.main_window()?.request_close()?;
    assert!(h.dispatch(Message::Set(3)).is_err());
    drop(h);
    let written = traces(&dir);
    assert_eq!(written.len(), 1, "{written:?}");
    let path = written[0].to_string_lossy().into_owned();
    assert!(path.contains("/traces/"), "{path}");
    assert!(
        path.ends_with("a_failing_last_step_writes_its_trace.iwtrace"),
        "{path}"
    );
    let reader = TraceReader::open(&written[0])?;
    let steps = reader.steps();
    assert_eq!(steps.len(), 2);
    assert!(matches!(steps[1].outcome, StepOutcome::Failed { .. }));
    assert_eq!(steps[0].messages[0].debug, "Set(2)");
    Ok(())
}

#[test]
fn always_mode_writes_a_passing_test() -> icedwright::Result {
    let dir = out("always");
    let mut h = harness(TraceMode::Always, &dir)?;
    h.dispatch(Message::Set(4))?;
    h.advance(VirtualDuration::from_millis(250))?;
    drop(h);
    let written = traces(&dir);
    assert_eq!(written.len(), 1);
    let reader = TraceReader::open(&written[0])?;
    assert_eq!(reader.steps().len(), 2);
    Ok(())
}
