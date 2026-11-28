// A held task can only be resolved with its name's output type.

icedwright::task_name!(pub SaveNote: Result<String, String>);

fn check(tasks: &mut icedwright::Tasks<'_, impl icedwright::TestProgram>) -> icedwright::Result {
    tasks.resolve::<SaveNote>(vec![1, 2, 3])
}

fn main() {}
