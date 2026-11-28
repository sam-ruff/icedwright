use icedwright_trace::{
    RawTaskId, TaskOrdinal, TraceConfig, TraceMeta, TraceStart, TraceWriter, WindowOrdinal,
};

fn resize(_: WindowOrdinal) {}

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
    let task: TaskOrdinal = writer.ordinal(RawTaskId(3));
    resize(task);
    let _: WindowOrdinal = writer.ordinal(RawTaskId(4));
}
