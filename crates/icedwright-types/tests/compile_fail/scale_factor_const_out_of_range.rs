use icedwright_types::ScaleFactor;

const TINY: ScaleFactor = match ScaleFactor::new(0.2) {
    Ok(factor) => factor,
    Err(_) => panic!("scale 0.2 is outside 0.5 to 4.0"),
};

fn main() {
    let _ = TINY;
}
