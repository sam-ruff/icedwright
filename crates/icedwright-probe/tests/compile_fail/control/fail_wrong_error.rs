use icedwright_probe::control::Payload;

#[derive(Debug)]
pub struct Note;
#[derive(Debug)]
pub enum ApiError {
    Offline,
}

icedwright_probe::task_name!(pub SaveNote: Result<Note, ApiError>);

fn main() {
    let _ = Payload::fail::<SaveNote>("offline");
    let _ = ApiError::Offline;
}
