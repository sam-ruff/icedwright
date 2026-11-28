// A harness parameter, or `config`, needs an `app` to boot; a misspelt named matrix is an
// ordinary missing macro.

use icedwright::{Harness, HarnessConfig, TestProgram};

#[icedwright::test]
fn no_app(ui: &mut Harness<impl TestProgram>) {
    let _ = ui;
}

fn configure<P: TestProgram>(config: HarnessConfig<P>) -> HarnessConfig<P> {
    config
}

#[icedwright::test(config = configure)]
fn config_without_app() {}

#[icedwright::test(matrix = phones_and_tablts)]
fn misspelt_matrix() {}

fn main() {}
