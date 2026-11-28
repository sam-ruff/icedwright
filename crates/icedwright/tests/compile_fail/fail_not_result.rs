// Only a task whose output is a `Result` can be failed.

icedwright::task_name!(pub PickFile: Option<std::path::PathBuf>);

fn check(tasks: &mut icedwright::Tasks<'_, impl icedwright::TestProgram>) -> icedwright::Result {
    tasks.fail::<PickFile>("cancelled".to_owned())
}

fn main() {}
