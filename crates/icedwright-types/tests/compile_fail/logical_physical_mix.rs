use icedwright_types::{Logical, Physical, Point, Size, Vector};

fn resize(_: Logical<Size>) {}

fn main() {
    let _ = Logical(Point::new(1.0, 2.0)) + Physical::new(Vector::new(1.0, 1.0));
    resize(Physical::new(Size::new(10.0, 10.0)));
    let _ = Physical::new(Point::new(1.0, 2.0)) * icedwright_types::ScaleFactor::TWO;
}
