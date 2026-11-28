use icedwright_probe::control::Payload;

#[derive(Debug)]
pub struct Note;
#[derive(Debug)]
pub struct Summary;
#[derive(Debug)]
pub struct ApiError;

icedwright_probe::task_name!(pub SaveNote: Result<Note, ApiError>);

fn main() {
    let _ = Payload::new::<SaveNote>(Ok(vec![Summary]));
}
