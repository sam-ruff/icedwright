use icedwright_semantics::TreeBuilder;
use icedwright_types::role;

fn main() {
    let _ = TreeBuilder::window("Todo")
        .child(role::Link, "Home", |l| l.level(2))
        .child(role::Button, "Save", |b| b.placeholder("x"))
        .child(role::CheckBox, "Done", |c| c.pressed(true))
        .build();
}
