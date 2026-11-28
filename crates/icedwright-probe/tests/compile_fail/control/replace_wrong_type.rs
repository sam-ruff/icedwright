use icedwright_probe::control::Replace;

#[derive(Debug)]
pub struct Note;
#[derive(Debug)]
pub struct ApiError;

icedwright_probe::task_name!(pub SaveNote: Result<Note, ApiError>);

fn main() {
    let _ = Replace::new::<SaveNote>(|count: u32| count + 1);
}
