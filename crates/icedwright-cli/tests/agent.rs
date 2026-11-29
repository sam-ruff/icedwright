//! `cargo icedwright trace` against a trace the harness wrote from the `todo` example, run as
//! the real binary, the way an agent in a terminal would.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use icedwright::prelude::*;
use icedwright_trace::{TraceConfig, TraceMode};
use serde_json::Value;
use todo::store::MemoryStore;
use todo::{Annotations, Ids};

fn other(message: String) -> icedwright::Error {
    icedwright::Error::other(std::io::Error::other(message))
}

/// Types an item and adds it with the mouse, types another and presses Enter, ticks the first,
/// and expects a misspelt third, so the last step fails.
fn record_session(dir: &Path) -> icedwright::Result<()> {
    let program = todo::program(Box::new(MemoryStore::new(Vec::new())), Annotations::On);
    let mut ui = Harness::builder(program)
        .size((640.0, 480.0))
        .trace(TraceConfig::new().mode(TraceMode::Always).out_dir(dir))
        .build()?;
    ui.get_by_test_id(Ids::NewItem)
        .into_role::<role::TextBox>()
        .fill("Buy milk")?;
    ui.get_by_role(role::Button).name("Add").click()?;
    let mut field = ui.get_by_test_id(Ids::NewItem).into_role::<role::TextBox>();
    field.fill("Water the beans")?;
    field.press(chord!(Enter))?;
    ui.get_by_role(role::CheckBox).name("Buy milk").check()?;
    let missing = expect(ui.get_by_role(role::ListItem).name("Water the bean"))
        .timeout(VirtualDuration::from_millis(100))
        .to_be_visible();
    if missing.is_ok() {
        return Err(other("the planted failure must fail".to_owned()));
    }
    Ok(())
}

/// The trace this test's session wrote: under `dir`, unless `ICEDWRIGHT_TRACE_DIR` or
/// `ICEDWRIGHT_OUT_DIR` sent it elsewhere, named after the test's thread.
fn trace_under(dir: &Path) -> icedwright::Result<PathBuf> {
    let thread = std::thread::current();
    let test = thread.name().unwrap_or("main");
    let file = format!("{}.iwtrace", test.rsplit("::").next().unwrap_or(test));
    let env = icedwright::EnvOverrides::from_env().ok();
    let mut dirs = vec![dir.to_path_buf()];
    dirs.extend(env.and_then(|e| e.trace_dir.clone()));
    dirs.extend(env.and_then(|e| e.out_dir.clone()));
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
    match found.as_slice() {
        [path] => Ok(path.clone()),
        _ => Err(other(format!(
            "expected one {file} under {}, found {found:?}",
            dir.display()
        ))),
    }
}

fn cli(args: &[&str]) -> icedwright::Result<Output> {
    Ok(Command::new(env!("CARGO_BIN_EXE_cargo-icedwright"))
        .arg("icedwright")
        .args(args)
        .output()?)
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn json(args: &[&str]) -> icedwright::Result<Value> {
    let output = cli(args)?;
    if output.status.code() != Some(0) {
        return Err(other(format!(
            "{args:?} exited with {:?}: {}",
            output.status.code(),
            String::from_utf8_lossy(&output.stderr)
        )));
    }
    serde_json::from_slice(&output.stdout).map_err(|e| other(e.to_string()))
}

// milestone: Traces and studio
#[test]
fn an_agent_reads_a_failed_todo_trace_from_the_terminal() -> icedwright::Result {
    let work = tempfile::tempdir()?;
    record_session(work.path())?;
    let trace = trace_under(work.path())?;
    let file = trace
        .to_str()
        .ok_or_else(|| other("a path that is not UTF-8".to_owned()))?;

    let shown = json(&["trace", "show", file, "--json"])?;
    assert_eq!(shown["schema"], "icedwright/trace-show/1");
    assert_eq!(shown["outcome"], "failed");
    assert_eq!(shown["step_count"], 6);
    assert_eq!(shown["failure"]["step"], 6);
    assert_eq!(shown["failure"]["expected"], "visible");
    assert_eq!(shown["steps"][1]["verb"], "click");
    assert_eq!(shown["steps"][3]["verb"], "press");
    let text = stdout(&cli(&["trace", "show", file])?);
    assert!(text.contains("outcome     failed at step 6\n"), "{text}");
    assert!(text.contains("reason      Expected visible"), "{text}");

    let add = json(&["trace", "step", file, "2", "--json"])?;
    assert_eq!(add["schema"], "icedwright/trace-step/1");
    assert_eq!(add["marker"]["kind"], "pointer");
    let bounds = &add["target_bounds"];
    let centre = |axis: &str, size: &str| {
        bounds[axis].as_f64().unwrap_or_default() + bounds[size].as_f64().unwrap_or_default() / 2.0
    };
    let at = format!("{},{}", centre("x", "width"), centre("y", "height"));
    let pressed = json(&["trace", "step", file, "4", "--json"])?;
    assert_eq!(pressed["marker"]["kind"], "keys");
    assert_eq!(pressed["marker"]["chord"], "Enter");

    let tree = stdout(&cli(&["trace", "step", file, "2", "--tree"])?);
    assert!(tree.starts_with("# step 2, after it: "), "{tree}");
    assert!(tree.contains("button \"Add\""), "{tree}");

    let png = work.path().join("frames/add.png");
    let png_path = png
        .to_str()
        .ok_or_else(|| other("a path that is not UTF-8".to_owned()))?;
    let written = cli(&[
        "trace", "step", file, "2", "--frame", "action", "--out", png_path,
    ])?;
    assert_eq!(written.status.code(), Some(0));
    assert_eq!(stdout(&written), format!("{png_path}\n"));
    let bytes = std::fs::read(&png)?;
    assert!(bytes.starts_with(b"\x89PNG"));

    let located = json(&[
        "trace", "locate", file, "2", "--at", &at, "--before", "--json",
    ])?;
    assert_eq!(located["schema"], "icedwright/trace-locate/1");
    assert_eq!(located["recommended"], "get_by_test_id(\"add\")");
    assert_eq!(located["candidates"][0]["rule"], "test-id");
    let by_role = located["candidates"]
        .as_array()
        .and_then(|all| all.iter().find(|c| c["rule"] == "role-name"));
    assert_eq!(
        by_role.map(|c| (c["rust"].clone(), c["matches"].clone())),
        Some((
            Value::from("get_by_role(role::Button).name(\"Add\")"),
            Value::from(1)
        ))
    );

    let items = json(&["trace", "query", file, "6", "role=listitem", "--json"])?;
    assert_eq!(items["schema"], "icedwright/trace-query/1");
    assert_eq!(items["count"], 2);

    let bad = cli(&["trace", "query", file, "6", "role=nonsense"])?;
    assert_eq!(bad.status.code(), Some(4));
    let past = cli(&["trace", "step", file, "99"])?;
    assert_eq!(past.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&past.stderr).contains("the trace has no step 99"));
    let gone = cli(&["trace", "show", "no-such.iwtrace"])?;
    assert_eq!(gone.status.code(), Some(1));
    let usage = cli(&["trace", "step", file])?;
    assert_eq!(usage.status.code(), Some(2));
    let _ = std::fs::remove_file(&trace);
    Ok(())
}
