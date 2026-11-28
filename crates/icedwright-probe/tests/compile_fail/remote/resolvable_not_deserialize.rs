use icedwright_probe::remote::{Remote, attach};

#[derive(Debug)]
pub struct Note;

icedwright_probe::task_name!(pub LoadNote: Note);

fn wrap<P: iced_program::Program>(program: P) -> Remote<P> {
    attach(program).resolvable::<LoadNote>()
}

fn main() {}
