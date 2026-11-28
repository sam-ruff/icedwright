// Every test parameter must be a fixture; the error points at its type.

#[icedwright::test]
fn takes_a_string(name: &String) {
    let _ = name;
}

fn main() {}
