// A test that passes on a second attempt is flaky, so retries do not exist.

#[icedwright::test(retries = 2)]
fn flaky() {}

fn main() {}
