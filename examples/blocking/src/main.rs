use std::path::PathBuf;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let dir = std::env::args_os()
        .nth(1)
        .map_or_else(std::env::temp_dir, PathBuf::from);
    blocking::seed(&dir)?;
    blocking::program(dir).run()?;
    Ok(())
}
