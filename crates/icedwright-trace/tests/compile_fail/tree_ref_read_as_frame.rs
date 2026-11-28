use icedwright_trace::TraceReader;

fn main() {
    let Ok(reader) = TraceReader::from_bytes(Vec::new()) else {
        return;
    };
    let Some(step) = reader.steps().first() else {
        return;
    };
    let _ = reader.frame(&step.tree_after);
    if let Some(frame) = &step.frame_after {
        let _ = reader.tree(frame);
    }
}
