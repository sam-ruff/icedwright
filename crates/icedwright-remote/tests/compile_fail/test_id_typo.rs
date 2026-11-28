use icedwright_remote::prelude::*;

#[derive(Debug, Clone, Copy, icedwright_probe::TestId)]
enum Ids {
    Save,
}

fn uses(app: &mut RemoteApp) -> Result {
    let _ = app.get_by_test_id(Ids::Save).click()?;
    let _ = app.get_by_test_id(Ids::Sav).click()?;
    Ok(())
}

fn main() {}
