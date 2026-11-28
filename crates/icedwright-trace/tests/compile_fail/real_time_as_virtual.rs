use std::time::Duration;

use icedwright_trace::{
    SourceLocation, StepKind, TraceConfig, TraceMeta, TraceStart, TraceWriter,
};

fn main() {
    let mut writer = TraceWriter::new(
        TraceMeta::default(),
        &TraceConfig::new(),
        TraceStart {
            boot: None,
            tree: String::new(),
            frame: None,
        },
    );
    let location = SourceLocation {
        file: "tests/ui.rs".to_owned(),
        line: 1,
        column: 1,
    };
    let _step = writer.begin_step(
        StepKind::Advance {
            by: Duration::from_millis(5),
        },
        location,
        Duration::ZERO,
    );
}
