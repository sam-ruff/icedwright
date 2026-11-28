// A real `std::time::Instant` cannot stand in for a virtual one.

fn check(
    harness: &mut icedwright::Harness<impl icedwright::TestProgram>,
    real: std::time::Instant,
) -> icedwright::Result {
    harness.advance_to(real)
}

fn main() {}
