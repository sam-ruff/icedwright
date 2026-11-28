use icedwright_probe::remote::{Remote, attach};

icedwright_probe::task_name!(pub Load: String);

fn wrap<P: iced_program::Program>(program: P) -> Remote<P> {
    attach(program).resolvable::<Load>()
}

fn main() {}
