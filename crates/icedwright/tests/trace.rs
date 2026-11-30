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
    let path = &written[0];
    assert!(path.starts_with(dir.join("traces")), "{}", path.display());
    assert!(
        path.ends_with("a_failing_last_step_writes_its_trace.iwtrace"),
        "{}",
        path.display()
    );
    let reader = TraceReader::open(&written[0])?;
    let steps = reader.steps();
    assert_eq!(steps.len(), 2);
    assert!(matches!(steps[1].outcome, StepOutcome::Failed { .. }));
    assert_eq!(steps[0].messages[0].debug, "Set(2)");
    Ok(())
}

/// Sets 1, 2 and 3, then expects text that never appears.
#[test]
fn a_finish_that_reports_soft_failures_writes_the_trace() -> icedwright::Result {
    let dir = out("soft");
    let mut h = harness(TraceMode::OnFailure, &dir)?;
    expect(h.get_by_text("missing"))
        .timeout(VirtualDuration::ZERO)
        .soft()
        .to_be_visible()?;
    h.dispatch(Message::Set(1))?;
    assert!(h.finish().is_err());
    assert_eq!(traces(&dir).len(), 1);
    Ok(())
}

fn count_then_fail(mode: TraceMode, dir: &std::path::Path) -> icedwright::Result<TraceReader> {
    let mut h = harness(mode, dir)?;
    for value in 1..=3 {
        h.dispatch(Message::Set(value))?;
    }
    assert!(expect(h.get_by_text("9")).to_be_visible().is_err());
    drop(h);
    let written = traces(dir);
    let [path] = written.as_slice() else {
        return Err(icedwright::Error::other(std::io::Error::other(format!(
            "expected one trace, found {written:?}"
        ))));
    };
    Ok(TraceReader::open(path)?)
}

#[test]
fn a_failing_trace_keeps_every_steps_own_frame() -> icedwright::Result {
    let reader = count_then_fail(TraceMode::OnFailure, &out("every-frame"))?;
    let steps = reader.steps();
    assert_eq!(steps.len(), 4);
    let source = reader.source(&steps[0].location.file)?.unwrap_or_default();
    assert!(
        source.contains("fn count_then_fail"),
        "the trace carries the test's source"
    );
    let mut previous = None;
    let mut seen = Vec::new();
    for step in steps {
        let Some(after) = step.frame_after else {
            panic!("step {} has no frame after", step.index.get());
        };
        assert!(
            step.frame_before.is_some(),
            "step {} has no frame before",
            step.index.get()
        );
        if previous.is_some() {
            assert_eq!(
                step.frame_before, previous,
                "a step's frame before is the last one's after"
            );
        }
        previous = Some(after);
        seen.push(after);
    }
    seen.dedup();
    assert_eq!(
        seen.len(),
        3,
        "each set draws its own frame; the failed expect draws none"
    );
    Ok(())
}

#[test]
fn on_failure_and_always_record_the_same_trace() -> icedwright::Result {
    let failing = count_then_fail(TraceMode::OnFailure, &out("same-on-failure"))?;
    let always = count_then_fail(TraceMode::Always, &out("same-always"))?;
    assert_eq!(icedwright_trace::compare(&failing, &always)?, None);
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
