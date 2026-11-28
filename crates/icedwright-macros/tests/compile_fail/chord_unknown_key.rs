// The wrappers as icedwright defines them, so the case needs no icedwright dependency.
#[allow(unused_imports)]
mod __private {
    pub use icedwright_macros::chord_impl;
    pub use icedwright_types as types;
}

macro_rules! chord {
    ($($chord:tt)*) => {
        $crate::__private::chord_impl!($crate, $($chord)*)
    };
}

fn main() {
    let _ = chord!(Ctrl + Shift + Entr);
}
