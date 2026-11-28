use icedwright_types::role::{self, Editable};

fn fill<R: Editable>(_: R) {}

fn main() {
    fill(role::CheckBox);
}
