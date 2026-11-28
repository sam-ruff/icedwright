use icedwright_types::{Physical, ScaleFactor};

fn main() {
    let _ = ScaleFactor(2.0);
    let _: ScaleFactor = 2.0.into();
    let _ = Physical(1.0_f32);
}
