// A fixture's dependencies must be fixtures.

use icedwright::{Environment, Fixture, FixtureError};

struct Api;

impl Fixture for Api {
    type Deps = (String,);

    fn setup(_: (&String,), _: &Environment) -> Result<Self, FixtureError> {
        Ok(Api)
    }
}

fn main() {}
