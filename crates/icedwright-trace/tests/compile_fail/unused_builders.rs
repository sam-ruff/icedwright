#![deny(unused_must_use)]

use icedwright_trace::{
    SourceLocation, StepKind, TraceConfig, TraceMeta, TraceMode, TraceStart, TraceWriter,
};
use icedwright_types::VirtualDuration;

fn main() {
    let config = TraceConfig::new();
    config.clone().mode(TraceMode::Always);
    let mut writer = TraceWriter::new(
        TraceMeta::default(),
        &config,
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
    writer.begin_step(
        StepKind::Advance {
            by: VirtualDuration::ZERO,
        },
        location,
        VirtualDuration::ZERO,
    );
}
