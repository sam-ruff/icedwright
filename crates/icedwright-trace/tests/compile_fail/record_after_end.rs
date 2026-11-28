use std::time::Duration;

use icedwright_trace::{
    RealSpan, SourceLocation, StepKind, StepOutcome, TraceConfig, TraceMeta, TraceStart,
    TraceWriter,
};
use icedwright_types::VirtualDuration;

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
    let mut step = writer.begin_step(
        StepKind::Advance {
            by: VirtualDuration::ZERO,
        },
        location,
        VirtualDuration::ZERO,
    );
    let real = RealSpan {
        start: Duration::ZERO,
        end: Duration::ZERO,
    };
    step.end(StepOutcome::Passed, VirtualDuration::ZERO, real);
    step.tree(String::new());
}
