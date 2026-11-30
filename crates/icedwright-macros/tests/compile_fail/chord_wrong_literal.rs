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
    let _ = chord!(Ctrl + 'é');
    let _ = chord!(Ctrl + r"é");
    let _ = chord!(Ctrl + r#"é"#);
    let _ = chord!(Ctrl + b"a");
    let _ = keystroke!('a');
}
