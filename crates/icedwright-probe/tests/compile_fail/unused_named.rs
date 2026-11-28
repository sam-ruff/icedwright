#![deny(unused_must_use)]

use icedwright_probe::TaskName;

icedwright_probe::task_name!(pub PickFile: Option<std::path::PathBuf>);

fn main() {
    PickFile::task(async { None });
}
