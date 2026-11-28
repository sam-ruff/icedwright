use std::path::PathBuf;

use todo::store::FileStore;

fn main() -> iced::Result {
    let dir = std::env::var_os("TODO_DIR").map_or_else(|| PathBuf::from("."), PathBuf::from);
    todo::program(Box::new(FileStore::new(dir)), todo::Annotations::On).run()
}
