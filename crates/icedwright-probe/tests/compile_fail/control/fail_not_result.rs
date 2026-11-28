use icedwright_probe::control::Payload;

icedwright_probe::task_name!(pub PickFile: Option<std::path::PathBuf>);

fn main() {
    let _ = Payload::fail::<PickFile>(());
}
