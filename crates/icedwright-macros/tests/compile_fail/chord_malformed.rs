// The wrappers as icedwright defines them, so the case needs no icedwright dependency.
#[allow(unused_imports)]
mod __private {
    pub use icedwright_macros::{chord_impl, keystroke_impl};
    pub use icedwright_types as types;
}

macro_rules! chord {
    ($($chord:tt)*) => {
        $crate::__private::chord_impl!($crate, $($chord)*)
    };
}

macro_rules! keystroke {
    ($($key:tt)*) => {
        $crate::__private::keystroke_impl!($crate, $($key)*)
    };
}

fn main() {
    let _ = chord!(Ctrl + + K);
    let _ = chord!(Ctrl + Shift);
    let _ = chord!(Ctrl + A + B);
    let _ = chord!(Ctrl Shift K);
    let _ = chord!(Ctrl + Ctrl + K);
    let _ = chord!(Ctrl + Code(KeyQQ));
    let _ = chord!();
    let _ = keystroke!(Ctrl + K);
}
