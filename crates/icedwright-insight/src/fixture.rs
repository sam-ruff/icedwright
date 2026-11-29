//! A small trace written with `TraceWriter`, for the unit tests of the tools that read
//! traces.

use std::io::Write as _;
use std::time::Duration;

use icedwright_trace::{
    Attempt, CanonicalSelector, Png, RawTaskId, RealSpan, SelectorText, SourceLocation, StepKind,
    StepOutcome, TraceConfig, TraceMessage, TraceMeta, TraceOrigin, TraceStart, TraceTask,
    TraceTaskChange, TraceWriter,
};
use icedwright_types::units::{Physical, ScaleFactor};
use icedwright_types::{Frame, Size, VirtualDuration};

use crate::error::InsightError;

/// The test file the fixture's steps point at.
pub const FILE: &str = "tests/ui.rs";

/// The tree at boot.
pub const BOOT: &str = "- textbox \"New todo\" @ 10,10 200x24\n- button \"Add\" @ 10,40 60x24\n";

/// The tree once Add was clicked.
pub const ADDED: &str = "- textbox \"New todo\" @ 10,10 200x24\n- button \"Add\" @ 10,40 60x24\n- checkbox \"Buy milk\" [checked=false] @ 10,70 120x20\n";

struct Selector(&'static str);

impl CanonicalSelector for Selector {
    fn canonical(&self) -> String {
        self.0.to_owned()
    }
}

fn frame(shade: u8) -> Result<Png, InsightError> {
    let scale = ScaleFactor::new(1.0).map_err(|e| InsightError::Trace(e.to_string()))?;
    let frame = Frame::new(
        vec![shade; 4 * 220 * 100],
        Physical::new(Size::new(220, 100)),
        scale,
    )
    .map_err(|e| InsightError::Trace(e.to_string()))?;
    Ok(Png::encode(&frame)?)
}

fn at(file_line: u32) -> SourceLocation {
    SourceLocation {
        file: FILE.to_owned(),
        line: file_line,
        column: 5,
    }
}

fn real() -> RealSpan {
    RealSpan {
        start: Duration::ZERO,
        end: Duration::ZERO,
    }
}

/// Three steps: fill the input, click Add (which adds a row and starts a task), and a failing
/// `expect`.
pub fn trace_bytes() -> Result<Vec<u8>, InsightError> {
    let meta = TraceMeta {
        test: "fixture::adds_an_item".to_owned(),
        crate_name: "fixture".to_owned(),
        ..TraceMeta::default()
    };
    let start = TraceStart {
        boot: None,
        tree: BOOT.to_owned(),
        frame: Some(frame(240)?),
    };
    let mut writer = TraceWriter::new(meta, &TraceConfig::new(), start);

    let mut fill = writer.begin_step(
        StepKind::Action {
            action: "fill".to_owned(),
            locator: Some(SelectorText::of(&Selector(
                "role=textbox[name=\"New todo\"]",
            ))),
            resolved: None,
            point: None,
            input: Some("Buy milk".to_owned()),
        },
        at(1),
        VirtualDuration::ZERO,
    );
    fill.message(TraceMessage {
        at: VirtualDuration::ZERO,
        debug: "DraftChanged(\"Buy milk\")".to_owned(),
        full_len: None,
        variant: None,
        origin: TraceOrigin::Widget { event: 0 },
    });
    fill.frame(frame(230)?);
    let _ = fill.end(
        StepOutcome::Passed,
        VirtualDuration::from_millis(16),
        real(),
    );

    let mut add = writer.begin_step(
        StepKind::Action {
            action: "click".to_owned(),
            locator: Some(SelectorText::of(&Selector("role=button[name=\"Add\"]"))),
            resolved: None,
            point: None,
            input: None,
        },
        at(2),
        VirtualDuration::from_millis(16),
    );
    let task = add.ordinal(RawTaskId(7));
    add.message(TraceMessage {
        at: VirtualDuration::from_millis(16),
        debug: "Add".to_owned(),
        full_len: None,
        variant: None,
        origin: TraceOrigin::Widget { event: 0 },
    });
    add.message(TraceMessage {
        at: VirtualDuration::from_millis(20),
        debug: "Saved(Ok(()))".to_owned(),
        full_len: None,
        variant: None,
        origin: TraceOrigin::Task(task),
    });
    add.task(TraceTask {
        id: task,
        name: Some("SaveTodos".to_owned()),
        at: VirtualDuration::from_millis(16),
        change: TraceTaskChange::Spawned {
            by_message: Some(0),
        },
    });
    add.task(TraceTask {
        id: task,
        name: Some("SaveTodos".to_owned()),
        at: VirtualDuration::from_millis(20),
        change: TraceTaskChange::Finished,
    });
    add.state("items: []\n", "items: [\"Buy milk\"]\n");
    add.tree(ADDED.to_owned());
    add.frame(frame(200)?);
    let _ = add.end(
        StepOutcome::Passed,
        VirtualDuration::from_millis(32),
        real(),
    );

    let mut check = writer.begin_step(
        StepKind::Expect {
            subject: SelectorText::of(&Selector("role=checkbox[name=\"Buy milk\"]")),
            assertion: "to_be_checked".to_owned(),
            negated: false,
        },
        at(3),
        VirtualDuration::from_millis(32),
    );
    check.attempt(Attempt {
        at: VirtualDuration::from_millis(32),
        matched: 1,
        detail: "checkbox \"Buy milk\" is not checked".to_owned(),
    });
    let _ = check.end(
        StepOutcome::Failed {
            message: "expect timed out".to_owned(),
        },
        VirtualDuration::from_secs(5),
        real(),
    );

    writer.add_source(
        FILE,
        "ui.get_by_role(role::TextBox).name(\"New todo\").fill(\"Buy milk\")?;\nui.get_by_role(role::Button).name(\"Add\").click()?;\nexpect(ui.get_by_role(role::CheckBox).name(\"Buy milk\")).to_be_checked()?;\n"
            .to_owned(),
    )?;
    let mut bytes = Vec::new();
    writer.write(&mut bytes)?;
    Ok(bytes)
}

/// A trace whose `meta.json` says a newer format, written by icedwright 9.0.0.
pub fn newer_trace_bytes() -> Result<Vec<u8>, InsightError> {
    let fail = |e: zip::result::ZipError| InsightError::Trace(e.to_string());
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    zip.start_file("meta.json", zip::write::SimpleFileOptions::default())
        .map_err(fail)?;
    zip.write_all(b"{\"format\": 2, \"written_by\": \"9.0.0\"}")
        .map_err(|e| InsightError::Trace(e.to_string()))?;
    zip.start_file("steps.jsonl", zip::write::SimpleFileOptions::default())
        .map_err(fail)?;
    Ok(zip.finish().map_err(fail)?.into_inner())
}
