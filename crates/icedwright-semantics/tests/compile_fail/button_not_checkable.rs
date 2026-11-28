use icedwright_semantics::TreeBuilder;
use icedwright_types::role;

fn main() {
    let _ = TreeBuilder::window("Todo")
        .child(role::Button, "Delete", |b| b.checked(true))
        .build();
}
